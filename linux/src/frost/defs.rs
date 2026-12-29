// The <defs> of a frosted icon: the glass gradients and blur filter, the glyph shading, and
// cleaning up references to elements that are gone.
use super::color::{ensure_luminance, hex_to_rgb};
use super::util::*;
use crate::re;
use std::collections::HashSet;

pub const GLYPH_TONES: [i64; 6] = [255, 244, 232, 218, 205, 194];
const GLYPH_GRADIENT_STRENGTH: f64 = 2.5;
pub const FROSTED_GLYPH_TONE_FLOOR: i64 = 140;

pub const FROST_DEFS_LIGHT: &str = r##"<linearGradient id="{p}-bg" x1="0" y1="0" x2="0" y2="1">
<stop offset="0" stop-color="#b8b8be" stop-opacity=".20"/>
<stop offset=".52" stop-color="#96969c" stop-opacity=".25"/>
<stop offset="1" stop-color="#7e7e84" stop-opacity=".30"/>
</linearGradient>
<linearGradient id="{p}-rim" x1="0" y1="0" x2="0" y2="1">
<stop offset="0" stop-color="#ffffff" stop-opacity=".75"/>
<stop offset=".45" stop-color="#ffffff" stop-opacity=".18"/>
<stop offset="1" stop-color="#ffffff" stop-opacity=".04"/>
</linearGradient>
<radialGradient id="{p}-sheen" cx="0" cy="0" r="1" gradientUnits="objectBoundingBox">
<stop offset="0" stop-color="#ffffff" stop-opacity=".20"/>
<stop offset=".20" stop-color="#ffffff" stop-opacity=".14"/>
<stop offset=".40" stop-color="#ffffff" stop-opacity=".085"/>
<stop offset=".60" stop-color="#ffffff" stop-opacity=".04"/>
<stop offset=".80" stop-color="#ffffff" stop-opacity=".012"/>
<stop offset="1" stop-color="#ffffff" stop-opacity="0"/>
</radialGradient>
<linearGradient id="{p}-shade" x1="0" y1="0" x2="0" y2="1">
<stop offset=".55" stop-color="#000000" stop-opacity="0"/>
<stop offset="1" stop-color="#000000" stop-opacity=".10"/>
</linearGradient>
<filter id="{p}-blur" x="-25%" y="-25%" width="150%" height="150%">
<feGaussianBlur stdDeviation="{blur}"/>
</filter>
{gradients}"##;

pub const FROST_DEFS_DARK: &str = r##"<linearGradient id="{p}-bg" x1="0" y1="0" x2="0" y2="1">
<stop offset="0" stop-color="#242428" stop-opacity="1"/>
<stop offset=".50" stop-color="#161619" stop-opacity="1"/>
<stop offset="1" stop-color="#0c0c0e" stop-opacity="1"/>
</linearGradient>
<linearGradient id="{p}-rim" x1="0" y1="0" x2="0" y2="1">
<stop offset="0" stop-color="#ffffff" stop-opacity=".18"/>
<stop offset=".50" stop-color="#ffffff" stop-opacity=".06"/>
<stop offset="1" stop-color="#ffffff" stop-opacity=".01"/>
</linearGradient>
<radialGradient id="{p}-sheen" cx="0" cy="0" r="1" gradientUnits="objectBoundingBox">
<stop offset="0" stop-color="#ffffff" stop-opacity=".08"/>
<stop offset=".20" stop-color="#ffffff" stop-opacity=".055"/>
<stop offset=".40" stop-color="#ffffff" stop-opacity=".034"/>
<stop offset=".60" stop-color="#ffffff" stop-opacity=".016"/>
<stop offset=".80" stop-color="#ffffff" stop-opacity=".005"/>
<stop offset="1" stop-color="#ffffff" stop-opacity="0"/>
</radialGradient>
<linearGradient id="{p}-shade" x1="0" y1="0" x2="0" y2="1">
<stop offset=".55" stop-color="#000000" stop-opacity="0"/>
<stop offset="1" stop-color="#000000" stop-opacity=".20"/>
</linearGradient>
<filter id="{p}-blur" x="-25%" y="-25%" width="150%" height="150%">
<feGaussianBlur stdDeviation="{blur}"/>
</filter>
{gradients}"##;

pub fn frosted_dark_defs() -> String {
    FROST_DEFS_LIGHT
        .replace(r##"<stop offset="0" stop-color="#b8b8be" stop-opacity=".20"/>"##, r##"<stop offset="0" stop-color="#000000" stop-opacity=".20"/>"##)
        .replace(r##"<stop offset=".52" stop-color="#96969c" stop-opacity=".25"/>"##, r##"<stop offset=".52" stop-color="#000000" stop-opacity=".25"/>"##)
        .replace(r##"<stop offset="1" stop-color="#7e7e84" stop-opacity=".30"/>"##, r##"<stop offset="1" stop-color="#000000" stop-opacity=".30"/>"##)
}

/// Remove <use> elements that reference ids which do not exist.
pub fn strip_dangling_uses(text: &str) -> String {
    let ids: HashSet<String> = findall_groups(re!(r#"\bid="([^"]+)""#), text, 1).into_iter().map(|g| g[0].clone()).collect();
    sub_fn(re!(r"<use\b[^>]*?/?>"), text, 0, |m| {
        let tag = m.text;
        if let Some(h) = search(re!(r##"(?:xlink:)?href="#([^"]+)""##), tag)
            && !ids.contains(h.g(1))
        {
            return Ok(String::new());
        }
        Ok(tag.to_string())
    })
    .unwrap()
}

pub fn build_glyph_gradients(p: &str) -> String {
    let mut parts = String::new();
    for (idx, tone) in GLYPH_TONES.iter().enumerate() {
        let tone = *tone;
        let top = (tone + pround(7.0 * GLYPH_GRADIENT_STRENGTH)).min(255);
        let lower = pround(tone as f64 * (1.0 - 0.07 * GLYPH_GRADIENT_STRENGTH));
        let bottom = pround(tone as f64 * (1.0 - 0.16 * GLYPH_GRADIENT_STRENGTH));
        parts += &format!(
            "<linearGradient id=\"{p}-g{idx}\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\"><stop offset=\"0\" stop-color=\"#{top:02x}{top:02x}{top:02x}\"/><stop offset=\".35\" stop-color=\"#{tone:02x}{tone:02x}{tone:02x}\"/><stop offset=\".70\" stop-color=\"#{lower:02x}{lower:02x}{lower:02x}\"/><stop offset=\"1\" stop-color=\"#{bottom:02x}{bottom:02x}{bottom:02x}\"/></linearGradient>"
        );
    }
    parts
}

/// Bright fill and stroke colours mapped to the nearest glyph gradient.
pub fn apply_glyph_gradients(text: &str, p: &str) -> String {
    sub_fn(re!(r#"\b(fill|stroke)="(#[0-9a-fA-F]{3,6})""#), text, 0, |m| {
        let Some(rgb) = hex_to_rgb(m.g(2)) else { return Ok(m.text.to_string()) };
        let tone = rgb.0 as i64;
        if tone < 92 {
            return Ok(m.text.to_string());
        }
        let mut idx = 0;
        for (i, t) in GLYPH_TONES.iter().enumerate().skip(1) {
            if (t - tone).abs() < (GLYPH_TONES[idx] - tone).abs() {
                idx = i;
            }
        }
        Ok(format!("{}=\"url(#{p}-g{idx})\"", m.g(1)))
    })
    .unwrap()
}

/// Graphic elements without a fill get the first glyph gradient.
pub fn ensure_fill(text: &str, p: &str) -> String {
    sub_fn(re!(r"<(?:path|rect|circle|ellipse|polygon|polyline)\b[^>]*?/?>"), text, 0, |m| {
        let tag = m.text;
        if tag.contains("fill=") || tag.contains("fill:") {
            return Ok(tag.to_string());
        }
        Ok(if let Some(t) = tag.strip_suffix("/>") {
            format!("{t} fill=\"url(#{p}-g0)\"/>")
        } else {
            format!("{} fill=\"url(#{p}-g0)\">", &tag[..tag.len() - 1])
        })
    })
    .unwrap()
}

pub fn build_dark_glyph_gradient(p: &str, top: &str, bottom: &str) -> String {
    let top = ensure_luminance(top, 0.35);
    let bottom = ensure_luminance(bottom, 0.35);
    format!(
        "<linearGradient id=\"{p}-glyph\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\">\n<stop offset=\"0\" stop-color=\"{top}\"/>\n<stop offset=\"1\" stop-color=\"{bottom}\"/>\n</linearGradient>\n"
    )
}

pub fn build_frost_defs(p: &str, scale: f64, mode: &str, dark_glyph: Option<&str>) -> String {
    let blur = (0.9 * scale).max(0.22);
    let template = match mode {
        "frosted-dark" | "dark-frosted" => frosted_dark_defs(),
        "dark" => FROST_DEFS_DARK.to_string(),
        _ => FROST_DEFS_LIGHT.to_string(),
    };
    let glyphs = if mode == "dark" { dark_glyph.unwrap_or("").to_string() } else { build_glyph_gradients(p) };
    template.replace("{p}", p).replace("{gradients}", &glyphs).replace("{blur}", &format!("{blur:.2}"))
}
