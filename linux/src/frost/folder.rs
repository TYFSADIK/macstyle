// Folder icons of the places context: the folder body gets the glass, the symbol on it stays.
use super::color::*;
use super::geometry::*;
use super::util::*;
use crate::re;
use std::collections::HashSet;

const ELEMENT: &str = r"<(?:path|rect|circle|ellipse|polygon|polyline)\b[^>]*?/?>";

pub fn is_folder_icon(name: &str) -> bool {
    let l = name.to_lowercase();
    ["folder", "user-home", "user-desktop"].iter().any(|h| l.contains(h))
}

fn parse_viewbox(text: &str) -> FR<(f64, f64, f64, f64)> {
    if let Some(m) = search(re!(r#"viewBox="([^"]+)""#), text) {
        let parts: Vec<&str> = regex::Regex::new(r"[\s,]+").unwrap().split(m.g(1).trim()).collect();
        if parts.len() == 4 {
            let v: Result<Vec<f64>, _> = parts.iter().map(|p| pf(p)).collect();
            if let Ok(v) = v {
                return Ok((v[0], v[1], v[2], v[3]));
            }
        }
    }
    let w = match search(re!(r#"\bwidth="([\d.]+)""#), text) {
        Some(m) => pf(m.g(1))?,
        None => 64.0,
    };
    let h = match search(re!(r#"\bheight="([\d.]+)""#), text) {
        Some(m) => pf(m.g(1))?,
        None => w,
    };
    Ok((0.0, 0.0, w, h))
}

fn stop_info(tag: &str) -> FR<(Option<String>, f64)> {
    let Some(c) = search(re!(r#"stop-color\s*[:=]\s*["']?(#[0-9a-fA-F]{3,6})"#), tag) else { return Ok((None, 1.0)) };
    let o = match search(re!(r#"stop-opacity\s*[:=]\s*["']?([\d.]+)"#), tag) {
        Some(m) => pf(m.g(1))?,
        None => 1.0,
    };
    Ok((Some(c.g(1).to_string()), o))
}

fn esc(s: &str) -> String {
    fancy_regex::escape(s).into_owned()
}

fn gradient_is_accent(defs: &str, id: &str, seen: &mut HashSet<String>) -> FR<bool> {
    if !seen.insert(id.to_string()) {
        return Ok(false);
    }
    let pat = format!(r#"(?s)<(?:linear|radial)Gradient\b[^>]*\bid="{}"[^>]*>(.*?)</(?:linear|radial)Gradient>"#, esc(id));
    let Some(m) = search(&dyn_re(&pat), defs) else {
        let pat = format!(r#"<(?:linear|radial)Gradient\b[^>]*\bid="{}"[^>]*/>"#, esc(id));
        if let Some(sc) = search(&dyn_re(&pat), defs)
            && let Some(h) = search(re!(r##"(?:xlink:)?href="#([^"]+)""##), sc.text)
        {
            return gradient_is_accent(defs, h.g(1), seen);
        }
        return Ok(false);
    };
    let body = m.g(1).to_string();
    if let Some(h) = search(re!(r##"(?:xlink:)?href="#([^"]+)""##), m.text)
        && search(re!(r"<stop\b"), &body).is_none()
    {
        return gradient_is_accent(defs, h.g(1), seen);
    }
    for stop in findall(re!(r"<stop\b[^>]*?/?>"), &body) {
        let (c, o) = stop_info(&stop)?;
        if let Some(c) = c
            && o >= 0.8
            && is_hex_vivid(&c, 0.12)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn accent_gradient_ids(defs: &str) -> FR<HashSet<String>> {
    let ids: HashSet<String> = findall_groups(re!(r#"<(?:linear|radial)Gradient\b[^>]*\bid="([^"]+)""#), defs, 1).into_iter().map(|g| g[0].clone()).collect();
    let mut out = HashSet::new();
    for id in ids {
        if gradient_is_accent(defs, &id, &mut HashSet::new())? {
            out.insert(id);
        }
    }
    Ok(out)
}

/// re.sub outside <defs ...> blocks (any attributes), with DOTALL like the original.
fn sub_outside_defs<F: FnMut(&M) -> FR<String>>(pattern: &Re, text: &str, mut repl: F) -> FR<String> {
    let defs: Vec<(usize, usize)> = finditer(re!(r"(?s)<defs\b[^>]*>.*?</defs>"), text).iter().map(|m| (m.start, m.end)).collect();
    let mut out = String::new();
    let mut last = 0;
    for m in finditer(pattern, text) {
        if defs.iter().any(|(s, e)| *s <= m.start && m.start < *e) {
            continue;
        }
        out.push_str(&text[last..m.start]);
        out.push_str(&repl(&m)?);
        last = m.end;
    }
    out.push_str(&text[last..]);
    Ok(out)
}

fn fill_value(tag: &str) -> String {
    if let Some(m) = search(re!(r#"\bfill\s*:\s*([^;"]+)"#), tag) {
        return m.g(1).trim().to_string();
    }
    search(re!(r#"\bfill="([^"]+)""#), tag).map(|m| m.g(1).to_string()).unwrap_or_default()
}

fn is_white_fill(tag: &str) -> bool {
    matches!(fill_value(tag).to_lowercase().as_str(), "#fff" | "#ffffff" | "white")
}

fn is_low_contrast_fill(tag: &str) -> bool {
    let f = fill_value(tag).to_lowercase();
    if matches!(f.as_str(), "" | "currentcolor" | "none" | "#000" | "#000000" | "black" | "#fff" | "#ffffff" | "white") {
        return true;
    }
    let Some(rgb) = (if f.starts_with('#') { hex_to_rgb(&f) } else { None }) else { return false };
    let (r, g, b) = (rgb.0 as f64 / 255.0, rgb.1 as f64 / 255.0, rgb.2 as f64 / 255.0);
    r.max(g).max(b) - r.min(g).min(b) <= 0.06
}

fn is_symbol_element(tag: &str, b: BBox, vw: f64, vh: f64, gref: &str) -> FR<bool> {
    let fill = fill_value(tag).to_lowercase();
    if fill == "none" || fill == gref.to_lowercase() {
        return Ok(false);
    }
    let (w, h) = (b.2 - b.0, b.3 - b.1);
    if w >= 0.55 * vw && h >= 0.35 * vh {
        return Ok(false);
    }
    if w >= 0.55 * vw && h <= 0.2 * vh {
        return Ok(false);
    }
    if h <= 0.18 * vh && w >= 0.5 * vw && is_low_contrast_fill(tag) {
        let op = match search(re!(r#"\bopacity="([\d.]+)""#), tag) {
            Some(m) => pf(m.g(1))?,
            None => 1.0,
        };
        if op <= 0.3 {
            return Ok(false);
        }
    }
    Ok(true)
}

fn ensure_opacity(tag: &str, target: f64) -> FR<String> {
    let t = format!("{target}");
    if let Some(m) = search(re!(r#"\bopacity="([\d.]+)""#), tag) {
        if pf(m.g(1))? >= target {
            return Ok(tag.to_string());
        }
        return Ok(format!("{}{t}{}", &tag[..m.gstart(1)], &tag[m.gend(1)..]));
    }
    Ok(if let Some(s) = tag.strip_suffix("/>") { format!("{s} opacity=\"{t}\"/>") } else { format!("{} opacity=\"{t}\">", &tag[..tag.len() - 1]) })
}

fn replace_fill(tag: &str, r: &str) -> String {
    let mut tag = tag.to_string();
    let mut replaced = false;
    if search(re!(r#"\bfill="[^"]*""#), &tag).is_some() {
        tag = sub(re!(r#"\bfill="[^"]*""#), &tag, &format!("fill=\"{r}\""), 0);
        replaced = true;
    }
    if search(re!(r#"\bfill\s*:\s*[^;"]+"#), &tag).is_some() {
        tag = sub(re!(r#"\bfill\s*:\s*[^;"]+"#), &tag, &format!("fill:{r}"), 0);
        replaced = true;
    }
    if replaced {
        return tag;
    }
    if let Some(s) = tag.strip_suffix("/>") { format!("{s} fill=\"{r}\"/>") } else { format!("{} fill=\"{r}\">", &tag[..tag.len() - 1]) }
}

fn recolor_symbol(tag: &str, mode: &str) -> FR<String> {
    let fill = fill_value(tag);
    if mode == "dark" {
        if fill.to_lowercase().starts_with("url(") || (fill.starts_with('#') && is_hex_vivid(&fill, 0.12)) {
            return ensure_opacity(tag, 0.75);
        }
        return ensure_opacity(&replace_fill(tag, "#ffffff"), 0.75);
    }
    if mode == "frosted-dark" || mode == "dark-frosted" {
        return ensure_opacity(&replace_fill(tag, "#ffffff"), 0.75);
    }
    ensure_opacity(&replace_fill(tag, "#2f2f31"), 0.65)
}

fn is_folder_base_fill(tag: &str, accents: &HashSet<String>) -> bool {
    let fill = search(re!(r#"\bfill="([^"]+)""#), tag).map(|m| m.g(1).to_string()).unwrap_or_default();
    if let Some(rest) = fill.strip_prefix("url(#") {
        let id: String = rest.chars().take(rest.chars().count().saturating_sub(1)).collect();
        return accents.contains(&id);
    }
    if fill == "currentColor" {
        return true;
    }
    if fill.starts_with('#') && is_hex_vivid(&fill, 0.12) {
        return true;
    }
    if tag.contains("ColorScheme-Highlight") && fill.is_empty() {
        return true;
    }
    search(re!(r"\bfill:currentColor\b"), tag).is_some()
}

fn folder_gradient(p: &str, mode: &str, vb: (f64, f64, f64, f64)) -> String {
    let (min_x, min_y, w, h) = vb;
    let stops: &[(&str, &str, &str)] = match mode {
        "frosted-dark" | "dark" => &[("0", "#0ea5e9", "1"), ("1", "#0284c7", "1")],
        _ => &[("0", "#b8b8be", ".20"), (".52", "#96969c", ".25"), ("1", "#7e7e84", ".30")],
    };
    let tags: String = stops.iter().map(|(o, c, a)| format!("<stop offset=\"{o}\" stop-color=\"{c}\" stop-opacity=\"{a}\"/>")).collect();
    let x = min_x + w / 2.0;
    format!(
        "<linearGradient id=\"{p}-folder-bg\" x1=\"{x:.3}\" y1=\"{min_y:.3}\" x2=\"{x:.3}\" y2=\"{:.3}\" gradientUnits=\"userSpaceOnUse\">{tags}</linearGradient>",
        min_y + h
    )
}

fn add_gradient(text: &str, g: &str) -> String {
    if let Some(m) = search(re!(r"<defs\b[^>]*>"), text) {
        return format!("{}{g}{}", &text[..m.end], &text[m.end..]);
    }
    if let Some(m) = search(re!(r"<svg\b[^>]*>"), text) {
        return format!("{}<defs>{g}</defs>{}", &text[..m.end], &text[m.end..]);
    }
    text.to_string()
}

/// Recolour the folder body, keeping the themed symbol on it.
pub fn transform_folder_svg(text: &str, mode: &str) -> FR<Option<String>> {
    if !text.contains("<svg") {
        return Ok(None);
    }
    let vb = parse_viewbox(text)?;
    let (_, _, vw, vh) = vb;
    if vw <= 0.0 || vh <= 0.0 {
        return Ok(None);
    }
    let defs = search(re!(r"(?s)<defs\b[^>]*>(.*?)</defs>"), text).map(|m| m.g(1).to_string()).unwrap_or_default();
    let accents = accent_gradient_ids(&defs)?;
    let mut p = "mtf".to_string();
    while text.contains(&format!("id=\"{p}-folder-bg\"")) {
        p.push('x');
    }
    let gref = format!("url(#{p}-folder-bg)");
    let mut changed = false;
    let el = dyn_re(&format!("(?s){ELEMENT}"));
    let mut text = sub_outside_defs(&el, text, |m| {
        let tag = m.text;
        let Some(b) = element_bbox(tag)? else { return Ok(tag.to_string()) };
        let (w, h) = (b.2 - b.0, b.3 - b.1);
        if w < 0.55 * vw || h < 0.35 * vh || !is_folder_base_fill(tag, &accents) {
            return Ok(tag.to_string());
        }
        changed = true;
        Ok(replace_fill(tag, &gref))
    })?;
    if !changed {
        return Ok(None);
    }
    if matches!(mode, "light" | "clear" | "frosted-dark" | "dark-frosted") {
        text = sub_outside_defs(&el, &text, |m| {
            let tag = m.text;
            if !tag.starts_with("<rect") || !is_white_fill(tag) {
                return Ok(tag.to_string());
            }
            let Some(b) = element_bbox(tag)? else { return Ok(tag.to_string()) };
            let (w, h) = (b.2 - b.0, b.3 - b.1);
            Ok(if w >= 0.55 * vw && h >= 0.35 * vh { String::new() } else { tag.to_string() })
        })?;
        text = recolor_svg(&text, 176);
    }
    text = sub_outside_defs(&el, &text, |m| {
        let tag = m.text;
        let Some(b) = element_bbox(tag)? else { return Ok(tag.to_string()) };
        if !is_symbol_element(tag, b, vw, vh, &gref)? {
            return Ok(tag.to_string());
        }
        recolor_symbol(tag, mode)
    })?;
    Ok(Some(add_gradient(&text, &folder_gradient(&p, mode, vb))))
}
