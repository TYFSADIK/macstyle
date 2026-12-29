// Finding, replacing and dressing the squircle tile of an icon.
use super::color::hex_to_rgb;
use super::geometry::*;
use super::util::*;
use crate::re;

fn tile_patterns() -> [&'static Re; 4] {
    [
        re!(
            r#"<rect\b(?![^>]*\btransform=)(?![^>]*\bfilter[:=])(?=[^>]*\bwidth="5[4-6](?:\.\d+)?")(?=[^>]*\bheight="5[1-6](?:\.\d+)?")(?=[^>]*\b(?:rx|ry)="1[2-4](?:\.\d+)?")[^>]*?/?>"#
        ),
        re!(r#"<rect\b(?![^>]*\btransform=)(?=[^>]*\bwidth="14\.8\d*")(?=[^>]*\bheight="14\.8\d*")(?=[^>]*\bfill="url\(#)[^>]*?/?>"#),
        re!(r#"<path\b(?=[^>]*\bfill="url\(#[\w-]+\)")(?=[^>]*\bd="(?:M20\.26 4|M5\.36 1\.058|M4\.498 1\.05|M17\.0\d+ [34]|M62\.44 64H1\.56))[^>]*?/>"#),
        re!(r#"<path\b(?=[^>]*\bd="[mM]5\.36(?:04|03) 1\.058)[^>]*?/>"#),
    ]
}

pub fn path_tile() -> &'static Re {
    re!(
        r#"<path\b(?=[^>]*\bd="[Mm](?:17|47|16\.9|5\.36|4\.498|20\.26|62\.44))(?=[^>]*\bd="[^"]*(?:13\.002|12\.973|12\.974|9\.822|h29\.996|3\.999|h30|12\.9))[^>]*?/?>"#
    )
}

pub const RECT_ATTRS: &str = r#"(?<!-)\b(x|y|width|height|rx|ry)="([\d.]+)""#;

pub fn defs_spans(text: &str) -> Vec<(usize, usize)> {
    finditer(re!(r"(?s)<defs>.*?</defs>"), text).iter().map(|m| (m.start, m.end)).collect()
}

fn in_spans(spans: &[(usize, usize)], pos: usize) -> bool {
    spans.iter().any(|(s, e)| *s <= pos && pos < *e)
}

/// re.sub strictly outside <defs>...</defs> blocks.
pub fn sub_outside_defs<F: FnMut(&M) -> FR<String>>(pattern: &Re, text: &str, mut repl: F) -> FR<String> {
    let defs = defs_spans(text);
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for m in finditer(pattern, text) {
        if in_spans(&defs, m.start) {
            continue;
        }
        out.push_str(&text[last..m.start]);
        out.push_str(&repl(&m)?);
        last = m.end;
    }
    out.push_str(&text[last..]);
    Ok(out)
}

/// The main squircle tile of the icon, if there is one.
pub fn find_tile(text: &str) -> FR<Option<String>> {
    // defs masked, so only renderable elements are searched
    let masked = sub_fn(re!(r"(?s)<defs>.*?</defs>"), text, 0, |m| Ok(" ".repeat(m.text.len()))).unwrap();
    for p in tile_patterns() {
        if let Some(m) = search(p, &masked) {
            return Ok(Some(text[m.start..m.end].to_string()));
        }
    }
    if let Some(m) = search(path_tile(), &masked) {
        return Ok(Some(text[m.start..m.end].to_string()));
    }
    // a rect or path covering about 78% to 102% of the picture with rounded corners
    let (vw, vh) = match search(re!(r#"viewBox="[\d.\-]+ [\d.\-]+ ([\d.]+) ([\d.]+)""#), text) {
        Some(m) => (pf(m.g(1))?, pf(m.g(2))?),
        None => {
            let w = search(re!(r#"<svg\b[^>]*\bwidth="([\d.]+)""#), text);
            let h = search(re!(r#"<svg\b[^>]*\bheight="([\d.]+)""#), text);
            match (w, h) {
                (Some(w), Some(h)) => (pf(w.g(1))?, pf(h.g(1))?),
                _ => (0.0, 0.0),
            }
        }
    };
    if vw != 0.0 && vh != 0.0 {
        for m in finditer(re!(r"<rect\b[^>]*?/?>"), &masked) {
            let tag = &text[m.start..m.end];
            if tag.contains("transform=") || tag.contains("filter=") || tag.contains("fill=\"none\"") {
                continue;
            }
            let v = attr_dict(re!(RECT_ATTRS), tag);
            let w = get_f(&v, "width", 0.0)?;
            let h = get_f(&v, "height", 0.0)?;
            let rx = match v.get("rx").or_else(|| v.get("ry")) {
                Some(s) => pf(s)?,
                None => 0.0,
            };
            if (0.78..=1.02).contains(&(w / vw)) && (0.78..=1.02).contains(&(h / vh)) && w != 0.0 && (rx == 0.0 || (0.12..=0.35).contains(&(rx / w))) {
                return Ok(Some(tag.to_string()));
            }
        }
        for m in finditer(re!(r"<path\b[^>]*?/?>"), &masked) {
            let tag = &text[m.start..m.end];
            if tag.contains("transform=") || tag.contains("filter=") || tag.contains("fill=\"none\"") {
                continue;
            }
            let Some(dm) = search(re!(r#"\bd="([^"]+)""#), tag) else { continue };
            let d = dm.g(1);
            let curvy = d.contains('A') || d.contains('a') || d.contains('C') || d.contains('c');
            let straight = d.contains('H') || d.contains('h') || d.contains('V') || d.contains('v');
            if curvy
                && straight
                && let Some(b) = path_bbox(d)?
            {
                let (pw, ph) = (b.2 - b.0, b.3 - b.1);
                if (0.78..=1.02).contains(&(pw / vw)) && (0.78..=1.02).contains(&(ph / vh)) {
                    return Ok(Some(tag.to_string()));
                }
            }
        }
    }
    Ok(None)
}

pub fn tile_scale_for(tile: &str, viewbox_width: f64) -> FR<f64> {
    Ok(match element_bbox(tile)? {
        Some(b) if b.2 - b.0 > 32.0 => viewbox_width / 64.0,
        _ => 1.0,
    })
}

/// The frosted rim, the specular sheen and the shade at the bottom.
pub fn generate_tile_overlay(tile: &str, p: &str, scale: f64) -> FR<String> {
    let q = |v: f64| trim3(v * scale);
    let c = trim3;
    let (rim, shade);
    if tile.starts_with("<rect") {
        let a = attr_dict(re!(RECT_ATTRS), tile);
        let x = get_f(&a, "x", 0.0)?;
        let y = get_f(&a, "y", 0.0)?;
        let w = get_f(&a, "width", 56.0)?;
        let h = get_f(&a, "height", 56.0)?;
        let rx = match a.get("rx").or_else(|| a.get("ry")) {
            Some(s) => pf(s)?,
            None => 13.0,
        };
        let inset = 0.35 * if scale < 1.0 { scale } else { 1.0 };
        let stroke_w = c((if scale < 1.0 { 0.7 * scale } else { 0.7 }).max(0.35));
        rim = format!(
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"none\" stroke=\"url(#{p}-rim)\" stroke-width=\"{stroke_w}\"/>",
            c(x + inset),
            c(y + inset),
            c(w - 2.0 * inset),
            c(h - 2.0 * inset),
            c((rx - inset).max(0.0))
        );
        shade = format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"url(#{p}-shade)\"/>", c(x), c(y), c(w), c(h), c(rx));
    } else {
        rim = format!(
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"none\" stroke=\"url(#{p}-rim)\" stroke-width=\"{}\"/>",
            q(4.35),
            q(4.35),
            q(55.3),
            q(55.3),
            q(12.7),
            q(0.7 * scale)
        );
        shade = format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" fill=\"url(#{p}-shade)\"/>", q(4.6), q(4.6), q(54.8), q(54.8), q(12.4));
    }
    let sheen = format!(
        "<path d=\"M{} {}h{}c{} 0 {} {} {} {}v{}C{} {} {} {} {} {} {} {} {} {} {} {}z\" fill=\"url(#{p}-sheen)\" filter=\"url(#{p}-blur)\"/>",
        q(17.0),
        q(4.6),
        q(30.0),
        q(6.9),
        q(12.4),
        q(5.5),
        q(12.4),
        q(12.4),
        q(9.5),
        q(48.0),
        q(15.9),
        q(40.4),
        q(8.3),
        q(29.9),
        q(6.9),
        q(23.3),
        q(6.0),
        q(18.5),
        q(5.1),
        q(17.0),
        q(4.6)
    );
    Ok(rim + &sheen + &shade)
}

/// Remove duplicate path tiles outside defs (the tile itself, once, stays).
pub fn remove_extra_path_tiles(text: &str, tile: &str) -> String {
    let defs = defs_spans(text);
    let mut out = String::new();
    let mut last = 0;
    let mut seen = false;
    for m in finditer(path_tile(), text) {
        if in_spans(&defs, m.start) {
            continue;
        }
        if m.text == tile && !seen {
            seen = true;
            continue;
        }
        out.push_str(&text[last..m.start]);
        last = m.end;
    }
    out.push_str(&text[last..]);
    out
}

/// Replace the first instance of a tile outside defs.
pub fn replace_tile(text: &str, tile: &str, new_tile: &str) -> String {
    let defs = defs_spans(text);
    let mut idx = text.find(tile);
    while let Some(i) = idx {
        if !in_spans(&defs, i) {
            break;
        }
        // text.find(tile, idx + 1): the next start after this character
        let next = i + text[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
        idx = text[next..].find(tile).map(|j| next + j);
    }
    match idx {
        Some(i) => format!("{}{new_tile}{}", &text[..i], &text[i + tile.len()..]),
        None => text.to_string(),
    }
}

/// Remove background paths that overlap the tile by 80% or more.
pub fn strip_tile_duplicates(text: &str, tile: &str, gradient_only: bool) -> FR<String> {
    let Some(tb) = element_bbox(tile)? else { return Ok(text.to_string()) };
    sub_outside_defs(re!(r"<path\b[^>]*?/>"), text, |m| {
        let tag = m.text;
        if tag == tile || tag.contains("mtf-") || tag.contains("fill=\"none\"") || tag.contains("clip-path") || tag.contains("mask=") {
            return Ok(tag.to_string());
        }
        let Some(fill) = search(re!(r#"\bfill="([^"]+)""#), tag) else { return Ok(tag.to_string()) };
        if gradient_only && !fill.g(1).starts_with("url(#") {
            return Ok(tag.to_string());
        }
        let Some(b) = element_bbox(tag)? else { return Ok(tag.to_string()) };
        Ok(if compute_iou(tb, b) >= 0.80 { String::new() } else { tag.to_string() })
    })
}

/// Remove dark solid or gradient background cards behind the glyphs.
pub fn strip_dark_backgrounds(text: &str, tile: &str, tile_scale: f64) -> FR<String> {
    if !tile.starts_with("<rect") {
        return Ok(text.to_string());
    }
    let a = attr_dict(re!(RECT_ATTRS), tile);
    let tx = get_f(&a, "x", 0.0)? * tile_scale;
    let ty = get_f(&a, "y", 0.0)? * tile_scale;
    let tw = get_f(&a, "width", 56.0)? * tile_scale;
    let th = get_f(&a, "height", 56.0)? * tile_scale;
    let (tcx, tcy) = (tx + tw / 2.0, ty + th / 2.0);
    sub_outside_defs(re!(r"<rect\b[^>]*?/?>"), text, |m| {
        let tag = m.text;
        if tag.contains("mtf-bg") || tag.contains("fill=\"none\"") {
            return Ok(tag.to_string());
        }
        let v = attr_dict(re!(r#"(?<!-)\b(x|y|width|height)="([\d.]+)""#), tag);
        if !["x", "y", "width", "height"].iter().all(|k| v.contains_key(*k)) {
            return Ok(tag.to_string());
        }
        let (x, y, w, h) = (pf(&v["x"])?, pf(&v["y"])?, pf(&v["width"])?, pf(&v["height"])?);
        if w < 0.6 * tw || h < 0.6 * th {
            return Ok(tag.to_string());
        }
        if ((x + w / 2.0) - tcx).abs() > 0.05 * tw || ((y + h / 2.0) - tcy).abs() > 0.05 * th {
            return Ok(tag.to_string());
        }
        let Some(fill) = search(re!(r#"(?:fill=|fill:)\s*["']?(#[0-9a-fA-F]{3,6})"#), tag) else { return Ok(String::new()) };
        let Some(rgb) = hex_to_rgb(fill.g(1)) else { return Ok(tag.to_string()) };
        let (r, g, b) = (rgb.0 as f64 / 255.0, rgb.1 as f64 / 255.0, rgb.2 as f64 / 255.0);
        let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        Ok(if lum < 0.42 { String::new() } else { tag.to_string() })
    })
}
