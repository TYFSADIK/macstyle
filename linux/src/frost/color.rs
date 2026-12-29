// Colour conversion and the palette changes of the frosted icons.
use super::util::*;
use crate::re;

pub const NAMED_COLORS: &[(&str, (u8, u8, u8))] = &[
    ("black", (0, 0, 0)),
    ("white", (255, 255, 255)),
    ("red", (255, 0, 0)),
    ("green", (0, 128, 0)),
    ("blue", (0, 0, 255)),
    ("yellow", (255, 255, 0)),
    ("orange", (255, 165, 0)),
    ("purple", (128, 0, 128)),
    ("gray", (128, 128, 128)),
    ("grey", (128, 128, 128)),
    ("cyan", (0, 255, 255)),
    ("magenta", (255, 0, 255)),
    ("brown", (165, 42, 42)),
    ("pink", (255, 192, 203)),
    ("lime", (0, 255, 0)),
    ("navy", (0, 0, 128)),
    ("teal", (0, 128, 128)),
    ("maroon", (128, 0, 0)),
    ("olive", (128, 128, 0)),
    ("silver", (192, 192, 192)),
    ("gold", (255, 215, 0)),
];

/// #RGB or #RRGGBB (the # optional) as (R, G, B).
pub fn hex_to_rgb(value: &str) -> Option<(u8, u8, u8)> {
    let clean = value.trim_start_matches('#');
    let clean: String = if clean.chars().count() == 3 { clean.chars().flat_map(|c| [c, c]).collect() } else { clean.to_string() };
    if clean.chars().count() != 6 || !clean.is_ascii() {
        return None;
    }
    let p = |i: usize| u8::from_str_radix(&clean[i..i + 2], 16).ok();
    // int(x, 16) also takes a sign or spaces; SVG colours here never have them
    Some((p(0)?, p(2)?, p(4)?))
}

fn unit(rgb: (u8, u8, u8)) -> (f64, f64, f64) {
    (rgb.0 as f64 / 255.0, rgb.1 as f64 / 255.0, rgb.2 as f64 / 255.0)
}

pub fn is_vivid_color(r: f64, g: f64, b: f64, min_lightness: f64) -> bool {
    let (_, l, s) = rgb_to_hls(r, g, b);
    s > 0.18 && min_lightness < l && l < 0.90
}

pub fn is_hex_vivid(hex: &str, min_lightness: f64) -> bool {
    match hex_to_rgb(hex) {
        Some(rgb) => {
            let (r, g, b) = unit(rgb);
            is_vivid_color(r, g, b, min_lightness)
        }
        None => false,
    }
}

fn esc(s: &str) -> String {
    fancy_regex::escape(s).into_owned()
}

/// Stop colours of a linearGradient in defs, following xlink:href references.
pub fn extract_gradient_stops(defs: &str, id: &str, depth: usize) -> Vec<String> {
    if depth > 50 {
        return vec![];
    }
    let pat = format!(r#"(?s)<linearGradient\b[^>]*\bid=["']{}["'][^>]*>(.*?)</linearGradient>"#, esc(id));
    let Some(m) = search(&dyn_re(&pat), defs) else {
        let pat = format!(r#"(?s)<linearGradient\b[^>]*\bid=["']{}["'][^>]*/>"#, esc(id));
        if let Some(ms) = search(&dyn_re(&pat), defs)
            && let Some(h) = search(re!(r#"(?:xlink:)?href=["']#([^"']+)["']"#), ms.text)
        {
            return extract_gradient_stops(defs, h.g(1), depth + 1);
        }
        return vec![];
    };
    let body = m.g(1);
    let mut colors = Vec::new();
    for tag in findall(re!(r"<stop\b[^>]*?/?>"), body) {
        if let Some(sm) = search(re!(r"stop-color\s*:\s*(#[0-9a-fA-F]{3,6})"), &tag) {
            colors.push(sm.g(1).to_string());
            continue;
        }
        if let Some(am) = search(re!(r#"stop-color=["'](#[0-9a-fA-F]{3,6})["']"#), &tag) {
            colors.push(am.g(1).to_string());
        }
    }
    if colors.is_empty()
        && let Some(h) = search(re!(r#"(?:xlink:)?href=["']#([^"']+)["']"#), m.text)
    {
        return extract_gradient_stops(defs, h.g(1), depth + 1);
    }
    colors
}

/// Vivid colours of a tile (from its gradient or its fill).
pub fn extract_tile_colors(svg: &str, tile: &str) -> Vec<String> {
    let defs = search(re!(r"(?s)<defs\b[^>]*>(.*?)</defs>"), svg).map(|m| m.g(1).to_string()).unwrap_or_default();
    if let Some(m) = search(re!(r#"(?:fill=["']url\(#([^"')]+)\)["']|fill:url\(#([^"');]+)\))"#), tile) {
        let gid = if m.group(1).is_some() { m.g(1) } else { m.g(2) };
        let stops = extract_gradient_stops(&defs, gid, 0);
        let vivid: Vec<String> = stops.into_iter().filter(|s| is_hex_vivid(s, 0.12)).collect();
        if !vivid.is_empty() {
            return vivid;
        }
    }
    if let Some(m) = search(re!(r#"(?:fill=["'](#[0-9a-fA-F]{3,6})["']|fill:(#[0-9a-fA-F]{3,6}))"#), tile) {
        let h = if m.group(1).is_some() { m.g(1) } else { m.g(2) };
        if is_hex_vivid(h, 0.12) {
            return vec![h.to_string()];
        }
    }
    vec![]
}

/// Do the visible foreground elements already have vivid colours?
pub fn foreground_has_vivid_colors(svg: &str, tile: &str, min_lightness: f64) -> bool {
    let outside = sub(re!(r"(?s)<defs\b.*?</defs>"), svg, "", 0);
    let outside = outside.replacen(tile, "", 1);
    let outside = sub(re!(r#"<path\b[^>]*\bd="M(?:9 2C5\.122|18 4C10\.244|17 4\.6)[^"]*"[^>]*?/>"#), &outside, "", 0);
    findall(re!(r"#[0-9a-fA-F]{3,6}\b"), &outside).iter().any(|h| is_hex_vivid(h, min_lightness))
}

pub fn relative_luminance(r: f64, g: f64, b: f64) -> f64 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Lighten a colour until it is legible on the dark solid background (hue and saturation kept).
pub fn ensure_luminance(hex: &str, min: f64) -> String {
    let Some(rgb) = hex_to_rgb(hex) else { return hex.to_string() };
    let (r, g, b) = unit(rgb);
    if relative_luminance(r, g, b) >= min {
        return hex.to_string();
    }
    let (h, l, s) = rgb_to_hls(r, g, b);
    for step in 1..=100 {
        let nl = l + (1.0 - l) * step as f64 / 100.0;
        let (nr, ng, nb) = hls_to_rgb(h, nl, s);
        if relative_luminance(nr, ng, nb) >= min {
            return format!("#{:02x}{:02x}{:02x}", pround(nr * 255.0), pround(ng * 255.0), pround(nb * 255.0));
        }
    }
    "#ffffff".into()
}

/// The luminance mapped to a pearl-white or silver tone.
pub fn lighten_color(r: f64, g: f64, b: f64, floor: i64) -> String {
    let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let tone = floor + pround(((lum - 0.20) / 0.80).clamp(0.0, 1.0).min(1.0) * (255 - floor) as f64);
    format!("#{tone:02x}{tone:02x}{tone:02x}")
}

/// Desaturate and lighten icon colours for the monochrome glass look.
pub fn recolor_svg(body: &str, floor: i64) -> String {
    let visible = sub(re!(r"(?s)<defs>.*?</defs>"), body, "", 0);
    let (mut dark, mut light) = (0, 0);
    for v in findall(re!(r"#[0-9a-fA-F]{3,6}\b"), &visible) {
        let Some(rgb) = hex_to_rgb(&v) else { continue };
        let (r, g, b) = unit(rgb);
        let (_, l, s) = rgb_to_hls(r, g, b);
        if s <= 0.12 {
            if l < 0.35 {
                dark += 1;
            } else if l > 0.75 {
                light += 1;
            }
        }
    }
    let invert_dark = dark > 0 && dark > light;
    let names: Vec<&str> = NAMED_COLORS.iter().map(|(n, _)| *n).collect();
    let named = dyn_re(&format!(r#"(stop-color|fill|stroke)="({})""#, names.join("|")));
    let body = sub_fn(&named, body, 0, |m| {
        let rgb = NAMED_COLORS.iter().find(|(n, _)| *n == m.g(2)).unwrap().1;
        let (r, g, b) = unit(rgb);
        Ok(format!("{}=\"{}\"", m.g(1), lighten_color(r, g, b, floor)))
    })
    .unwrap();
    let b2 = body.clone();
    sub_fn(re!(r"#[0-9a-fA-F]{3,6}\b"), &body, 0, |m| {
        let value = m.text;
        let Some(rgb) = hex_to_rgb(value) else { return Ok(value.to_string()) };
        let (r, g, b) = unit(rgb);
        let (_, _, s) = rgb_to_hls(r, g, b);
        let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let context = chars_before(&b2, m.start, 24);
        if context.contains("stop-color=\"") || context.contains("stop-color:") {
            return Ok(lighten_color(r, g, b, floor));
        }
        if s <= 0.20 && lum < 0.35 && !invert_dark {
            return Ok(value.to_string());
        }
        Ok(lighten_color(r, g, b, floor))
    })
    .unwrap()
}
