// The frosted-glass transformation of one SVG icon.
use super::color::*;
use super::defs::*;
use super::tile::*;
use super::util::*;
use crate::re;

const DARK_MODE_FOREGROUND_MIN_LIGHTNESS: f64 = 0.30;
const DARK_GLYPH_MAX_LUMINANCE: f64 = 0.25;

fn semantic_colors(name: &str) -> Option<(&'static str, &'static str)> {
    let table: &[(&str, (&str, &str))] = &[
        (r"(?i)(?:display|kscreen|randr|screenlocker|monitor)", ("#5194f5", "#3377f4")),
        (r"(?i)(?:sound|audio|volume|speaker|pulseaudio)", ("#fc7390", "#ea425a")),
        (r"(?i)bluetooth", ("#5194f5", "#3377f4")),
        (r"(?i)(?:network|wifi|wireless|connection|proxy|lan|hotspot)", ("#5194f5", "#3377f4")),
        (r"(?i)(?:notification|bell)", ("#ffc35a", "#faae2a")),
        (r"(?i)(?:firewall|security|shield)", ("#fc7390", "#ea425a")),
        (r"(?i)(?:power|battery|energy|powerdevil)", ("#7dda58", "#42a603")),
        (r"(?i)(?:access|universal-access)", ("#5194f5", "#3377f4")),
        (r"(?i)(?:users|account)", ("#5194f5", "#3377f4")),
        (r"(?i)(?:search|krunner|baloo|find)", ("#5194f5", "#3377f4")),
        (r"(?i)(?:effects|animation|kwin|tabbox|workspace)", ("#c77dff", "#9d4edd")),
        (r"(?i)(?:theme|style|lookandfeel|appearance)", ("#c77dff", "#9d4edd")),
        (r"(?i)(?:clock|time|date)", ("#5194f5", "#3377f4")),
        (r"(?i)(?:password|wallet|key|credentials|login|sddm)", ("#ffd60a", "#ff9f0a")),
        (r"(?i)(?:preferences-desktop|preferences-system|systemsettings)", ("#5194f5", "#3377f4")),
    ];
    table.iter().find(|(p, _)| search(&dyn_re(p), name).is_some()).map(|(_, c)| *c)
}

fn recolor_glyph_tag(tag: &str, gid: &str) -> String {
    if tag.starts_with("<defs") || tag.starts_with("</defs") {
        return tag.to_string();
    }
    let light_fill = re!(r#"(?i)\bfill="(?:#fff|#ffffff|#fffff9|#fcfcfc|#f5f5f5|#f0f0f0|#dedede|#eee|#d0d0d0|#bebebe)""#);
    let light_css = re!(r"(?i)fill:(?:#fff|#ffffff|#fffff9|#fcfcfc|#f5f5f5|#f0f0f0|#dedede|#eee|#d0d0d0|#bebebe)");
    let light_stroke = re!(r#"(?i)\bstroke="(?:#fff|#ffffff|#dedede)""#);
    let mut tag = sub(light_fill, tag, &format!("fill=\"url(#{gid})\""), 0);
    tag = sub(light_css, &tag, &format!("fill:url(#{gid})"), 0);
    if tag.contains(&format!("url(#{gid})")) && tag.contains("fill=\"#363636\"") {
        tag = tag.replace("fill=\"#363636\"", "");
    }
    tag = sub(light_stroke, &tag, &format!("stroke=\"url(#{gid})\""), 0);
    sub_fn(re!(r#"\b(fill|stroke)="(#[0-9a-fA-F]{3,6})""#), &tag, 0, |m| {
        let Some(rgb) = hex_to_rgb(m.g(2)) else { return Ok(m.text.to_string()) };
        let (r, g, b) = (rgb.0 as f64 / 255.0, rgb.1 as f64 / 255.0, rgb.2 as f64 / 255.0);
        let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        if lum >= DARK_GLYPH_MAX_LUMINANCE {
            return Ok(m.text.to_string());
        }
        Ok(format!("{}=\"url(#{gid})\"", m.g(1)))
    })
    .unwrap()
}

pub struct Engine {
    pub mode: String,
    base: String,
}

impl Engine {
    pub fn new(mode: &str) -> Engine {
        Engine { mode: if mode == "light" { "clear".into() } else { mode.to_string() }, base: "mtf".into() }
    }

    fn prefix(&self, text: &str) -> String {
        let mut p = self.base.clone();
        while text.contains(&format!("id=\"{p}-bg\"")) {
            p.push('x');
        }
        p
    }

    fn frosted_family(&self) -> bool {
        matches!(self.mode.as_str(), "clear" | "frosted-dark" | "dark-frosted")
    }

    pub fn transform_fallback(&self, text: &str, icon_name: &str) -> FR<String> {
        let p = self.prefix(text);
        let width = match search(re!(r#"viewBox="[\d.\-]+ [\d.\-]+ ([\d.]+) ([\d.]+)""#), text) {
            Some(m) => pf(m.g(1))?,
            None => match search(re!(r#"\bwidth="([\d.]+)""#), text) {
                Some(m) => pf(m.g(1))?,
                None => 64.0,
            },
        };
        let mut text = sub(re!(r"<image\b[^>]*/>"), text, "", 0);
        text = strip_dangling_uses(&text);
        // background rects of 85% or more of the picture
        text = sub_outside_defs(re!(r"<rect\b[^>]*?/?>"), &text, |m| {
            let tag = m.text;
            if tag.contains("fill=\"none\"") {
                return Ok(tag.to_string());
            }
            let v = attr_dict(re!(r#"(?<!-)\b(x|y|width|height)="([\d.]+)""#), tag);
            let (Some(w), Some(h)) = (v.get("width"), v.get("height")) else { return Ok(tag.to_string()) };
            let (w, h) = (pf(w)?, pf(h)?);
            Ok(if w >= 0.85 * width && h >= 0.85 * width { String::new() } else { tag.to_string() })
        })?;
        // transformed rect cards
        text = sub_outside_defs(re!(r#"<rect\b[^>]*\btransform="[^"]*"[^>]*?/?>"#), &text, |m| {
            let tag = m.text;
            let v = attr_dict(re!(r#"(?<!-)\b(width|height)="([\d.]+)""#), tag);
            let w = super::geometry::get_f(&v, "width", 0.0)?;
            let h = super::geometry::get_f(&v, "height", 0.0)?;
            Ok(if 0.8 * width <= w && w <= 0.9 * width && 0.8 * width <= h && h <= 0.9 * width { String::new() } else { tag.to_string() })
        })?;
        text = sub(re!(r#"<path\b[^>]*\bd="M1\.559 [\d.]+h60\.882[vV][\d.]+H1\.559z"[^>]*?/>"#), &text, "", 0);
        // known MacTahoe path tiles
        text = sub_outside_defs(re!(r"<path\b[^>]*?/>"), &text, |m| {
            let tag = m.text;
            let Some(d) = search(re!(r#"\bd="([^"]+)""#), tag) else { return Ok(tag.to_string()) };
            let v = d.g(1);
            let starts = v.starts_with("M17") || v.starts_with("M47") || v.starts_with("m5.3604") || v.starts_with("m5.3603");
            let markers = ["13.002", "12.973", "h29.996", "9.822", "3.999", "C54.174", "13 13", "12.974", "12.9"];
            Ok(if starts && markers.iter().any(|mk| v.contains(mk)) { String::new() } else { tag.to_string() })
        })?;
        let scale = width / 64.0;
        let tile = format!(
            "<rect x=\"{:.3}\" y=\"{:.3}\" width=\"{:.3}\" height=\"{:.3}\" rx=\"{:.3}\" fill=\"url(#{p}-bg)\"/>",
            4.0 * scale,
            4.0 * scale,
            56.0 * scale,
            56.0 * scale,
            13.0 * scale
        );
        text = strip_dark_backgrounds(&text, &tile, 1.0)?;
        text = strip_tile_duplicates(&text, &tile, true)?;
        let mut dark_glyph = None;
        if self.frosted_family() {
            text = ensure_fill(&apply_glyph_gradients(&recolor_svg(&text, FROSTED_GLYPH_TONE_FLOOR), &p), &p);
        } else if self.mode == "dark" {
            let target = if icon_name.is_empty() { None } else { semantic_colors(icon_name) };
            if let Some((top, bottom)) = target
                && !foreground_has_vivid_colors(&text, "", DARK_MODE_FOREGROUND_MIN_LIGHTNESS)
            {
                let gid = format!("{p}-glyph");
                dark_glyph = Some(build_dark_glyph_gradient(&p, top, bottom));
                text = sub_outside_defs(re!(r"<[^>]+>"), &text, |m| Ok(recolor_glyph_tag(m.text, &gid)))?;
            }
        }
        let overlay = generate_tile_overlay(&tile, &p, scale)?;
        let defs = build_frost_defs(&p, scale, &self.mode, dark_glyph.as_deref());
        let start = search(re!(r"<svg\b[^>]*>"), &text).map(|m| m.end).unwrap_or(0);
        let draw = re!(r"(?s)<(?:defs\b.*?</defs>|path\b|rect\b|circle\b|ellipse\b|polygon\b|polyline\b|g\b|image\b|text\b)");
        let mut insert_at = start;
        for m in finditer_from(draw, &text, start) {
            if m.text.starts_with("<defs") {
                continue;
            }
            insert_at = m.start;
            break;
        }
        let block = format!("<defs>{defs}</defs>{tile}{overlay}");
        Ok(format!("{}{block}{}", &text[..insert_at], &text[insert_at..]))
    }

    /// The frosted SVG; None when no tile was found and no fallback is wanted.
    pub fn transform(&self, text: &str, fallback: bool, icon_name: &str) -> FR<Option<String>> {
        let Some(tile) = find_tile(text)? else {
            return if fallback { self.transform_fallback(text, icon_name).map(Some) } else { Ok(None) };
        };
        let p = self.prefix(text);
        let mut tile_colors = if self.mode == "dark" { extract_tile_colors(text, &tile) } else { vec![] };
        if self.mode == "dark"
            && tile_colors.is_empty()
            && !icon_name.is_empty()
            && let Some((a, b)) = semantic_colors(icon_name)
        {
            tile_colors = vec![a.into(), b.into()];
        }
        let target: Option<(String, String)> = match tile_colors.len() {
            0 => None,
            1 => Some((tile_colors[0].clone(), tile_colors[0].clone())),
            _ => {
                let (c1, c2) = (tile_colors[0].clone(), tile_colors[tile_colors.len() - 1].clone());
                match (hex_to_rgb(&c1), hex_to_rgb(&c2)) {
                    (Some(a), Some(b)) => {
                        let l1 = rgb_to_hls(a.0 as f64 / 255.0, a.1 as f64 / 255.0, a.2 as f64 / 255.0).1;
                        let l2 = rgb_to_hls(b.0 as f64 / 255.0, b.1 as f64 / 255.0, b.2 as f64 / 255.0).1;
                        if l1 >= l2 { Some((c1, c2)) } else { Some((c2, c1)) }
                    }
                    _ => Some((c1, c2)),
                }
            }
        };
        let mut new_tile = sub(re!(r#"fill="[^"]*""#), &tile, &format!("fill=\"url(#{p}-bg)\""), 1);
        new_tile = sub(re!(r#"fill:[^;"]+"#), &new_tile, &format!("fill:url(#{p}-bg)"), 0);
        if !new_tile.contains("fill=") && !new_tile.contains("fill:") {
            new_tile = new_tile.replace("/>", &format!(" fill=\"url(#{p}-bg)\"/>"));
        }
        let vbw = match search(re!(r#"viewBox="[\d.\-]+ [\d.\-]+ ([\d.]+) "#), text) {
            Some(m) => pf(m.g(1))?,
            None => match search(re!(r#"<svg\b[^>]*\bwidth="([\d.]+)""#), text) {
                Some(m) => pf(m.g(1))?,
                None => 64.0,
            },
        };
        let scale = vbw / 64.0;
        let mut text = text.to_string();
        if tile.starts_with("<rect") {
            let geom = |tag: &str| -> FR<[f64; 6]> {
                let a = attr_dict(re!(RECT_ATTRS), tag);
                let mut out = [0.0; 6];
                for (i, k) in ["x", "y", "width", "height", "rx", "ry"].iter().enumerate() {
                    let v = super::geometry::get_f(&a, k, 0.0)?;
                    out[i] = (v * 1000.0).round_ties_even() / 1000.0;
                }
                Ok(out)
            };
            let g = geom(&tile)?;
            let split = text.find(&tile).map(|i| i + tile.len()).unwrap_or(tile.len() - 1);
            let (head, tail) = text.split_at(split.min(text.len()));
            let tail = sub_fn(re!(r"<rect\b[^>]*?/?>"), tail, 0, |m| {
                let tag = m.text;
                if tag.contains("filter=") || tag.contains("filter:") || tag.contains("fill=\"none\"") {
                    return Ok(tag.to_string());
                }
                Ok(if geom(tag)? == g { String::new() } else { tag.to_string() })
            })?;
            text = format!("{head}{tail}");
        }
        text = sub(re!(r"<image\b[^>]*/>"), &text, "", 0);
        text = strip_dangling_uses(&text);
        text = sub(re!(r#"<path\b[^>]*\bd="M1\.559 [\d.]+h60\.882[vV][\d.]+H1\.559z"[^>]*?/>"#), &text, "", 0);
        if tile.starts_with("<path") {
            text = remove_extra_path_tiles(&text, &tile);
        }
        text = sub(re!(r#"<path\b[^>]*\bd="M18 4C10\.244[^"]*"[^>]*?/>"#), &text, "", 0);
        text = sub(re!(r#"<path\b[^>]*\bd="M17 4\.6h30[^"]*"[^>]*?/>"#), &text, "", 0);
        text = sub(re!(r#"<path\b[^>]*\bd="M9 2C5\.122[^"]*"[^>]*?/>"#), &text, "", 0);
        if search(re!(r#"width="14\.8"#), &tile).is_some() {
            text = sub(re!(r#"<(?:rect|path|circle|ellipse)\b[^>]*transform="scale\(\.0?2645[0-9]*\)"[^>]*?/>"#), &text, "", 0);
        }
        text = replace_tile(&text, &tile, &new_tile);
        text = strip_tile_duplicates(&text, &tile, false)?;
        let mut dark_glyph = None;
        if self.frosted_family() {
            text = strip_dark_backgrounds(&text, &tile, tile_scale_for(&tile, vbw)?)?;
            text = ensure_fill(&apply_glyph_gradients(&recolor_svg(&text, FROSTED_GLYPH_TONE_FLOOR), &p), &p);
        } else if self.mode == "dark"
            && let Some((top, bottom)) = &target
            && !foreground_has_vivid_colors(&text, &new_tile, DARK_MODE_FOREGROUND_MIN_LIGHTNESS)
        {
            let gid = format!("{p}-glyph");
            dark_glyph = Some(build_dark_glyph_gradient(&p, top, bottom));
            text = sub_outside_defs(re!(r"<[^>]+>"), &text, |m| Ok(recolor_glyph_tag(m.text, &gid)))?;
        }
        let defs = build_frost_defs(&p, scale, &self.mode, dark_glyph.as_deref());
        if let Some(m) = search(re!(r"<defs>"), &text) {
            text = format!("{}{defs}{}", &text[..m.end], &text[m.end..]);
        } else if let Some(m) = search(re!(r"<svg\b[^>]*>"), &text) {
            text = format!("{}<defs>{defs}</defs>{}", &text[..m.end], &text[m.end..]);
        }
        let overlay = generate_tile_overlay(&tile, &p, scale)?;
        Ok(Some(text.replacen(&new_tile, &format!("{new_tile}{overlay}"), 1)))
    }
}
