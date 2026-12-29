// SVG path bounding boxes and transforms.
use super::util::*;
use crate::re;

pub type BBox = (f64, f64, f64, f64);

/// The bounding box of an SVG path's d (its points and control points).
pub fn path_bbox(d: &str) -> FR<Option<BBox>> {
    let tokens = findall(re!(r"[MmLlHhVvCcSsQqTtAaZz]|[-+]?(?:\d*\.\d+|\d+\.?)(?:[eE][-+]?\d+)?"), d);
    let mut index = 0usize;
    let mut command: Option<char> = None;
    let (mut x, mut y, mut sx, mut sy) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let mut points: Vec<(f64, f64)> = Vec::new();
    let is_cmd = |t: &str| t.len() == 1 && "MmLlHhVvCcSsQqTtAaZz".contains(t);
    'outer: while index < tokens.len() {
        let token = &tokens[index];
        if is_cmd(token) {
            let c = token.chars().next().unwrap();
            command = Some(c);
            index += 1;
            if c == 'Z' || c == 'z' {
                x = sx;
                y = sy;
                points.push((x, y));
                command = None;
            }
            continue;
        }
        let Some(cmd) = command else {
            index += 1;
            continue;
        };
        let upper = cmd.to_ascii_uppercase();
        let rel = cmd.is_ascii_lowercase();
        // number(): an IndexError ends the parse; a command letter where a number is due is
        // Python's float() failing (ValueError)
        macro_rules! num {
            () => {{
                if index >= tokens.len() {
                    break 'outer;
                }
                let t = &tokens[index];
                index += 1;
                pf(t)?
            }};
        }
        match upper {
            'M' => {
                let (nx, ny) = (num!(), num!());
                (x, y) = if rel { (x + nx, y + ny) } else { (nx, ny) };
                (sx, sy) = (x, y);
                points.push((x, y));
                command = Some(if rel { 'l' } else { 'L' });
            }
            'L' | 'T' => {
                let (nx, ny) = (num!(), num!());
                (x, y) = if rel { (x + nx, y + ny) } else { (nx, ny) };
                points.push((x, y));
            }
            'H' => {
                let nx = num!();
                x = if rel { x + nx } else { nx };
                points.push((x, y));
            }
            'V' => {
                let ny = num!();
                y = if rel { y + ny } else { ny };
                points.push((x, y));
            }
            'C' => {
                let mut v = [0.0; 6];
                for item in v.iter_mut() {
                    *item = num!();
                }
                let [mut x1, mut y1, mut x2, mut y2, mut nx, mut ny] = v;
                if rel {
                    (x1, y1, x2, y2, nx, ny) = (x1 + x, y1 + y, x2 + x, y2 + y, nx + x, ny + y);
                }
                points.extend([(x1, y1), (x2, y2), (nx, ny)]);
                (x, y) = (nx, ny);
            }
            'S' | 'Q' => {
                let mut v = [0.0; 4];
                for item in v.iter_mut() {
                    *item = num!();
                }
                let [mut x2, mut y2, mut nx, mut ny] = v;
                if rel {
                    (x2, y2, nx, ny) = (x2 + x, y2 + y, nx + x, ny + y);
                }
                points.extend([(x2, y2), (nx, ny)]);
                (x, y) = (nx, ny);
            }
            'A' => {
                let mut v = [0.0; 7];
                for item in v.iter_mut() {
                    *item = num!();
                }
                let (nx, ny) = (v[5], v[6]);
                (x, y) = if rel { (x + nx, y + ny) } else { (nx, ny) };
                points.push((x, y));
            }
            _ => index += 1,
        }
    }
    if points.is_empty() {
        return Ok(None);
    }
    let fold = |f: fn(f64, f64) -> f64, init: f64, sel: fn(&(f64, f64)) -> f64| points.iter().map(sel).fold(init, f);
    // min()/max() of Python keep the first of equal values; for floats the value is the same
    Ok(Some((
        fold(pymin, f64::INFINITY, |p| p.0),
        fold(pymin, f64::INFINITY, |p| p.1),
        fold(pymax, f64::NEG_INFINITY, |p| p.0),
        fold(pymax, f64::NEG_INFINITY, |p| p.1),
    )))
}

fn pymin(a: f64, b: f64) -> f64 {
    if b < a { b } else { a }
}
fn pymax(a: f64, b: f64) -> f64 {
    if b > a { b } else { a }
}

/// Apply an SVG transform (matrix, scale, translate) to a bounding box.
pub fn transform_bbox(b: BBox, transform: Option<&str>) -> FR<Option<BBox>> {
    let Some(t) = transform.filter(|t| !t.is_empty()) else { return Ok(Some(b)) };
    let (x0, y0, x1, y1) = b;
    let corners = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)];
    if let Some(m) = search(re!(r"matrix\(\s*([-\d.]+)[ ,]+([-\d.]+)[ ,]+([-\d.]+)[ ,]+([-\d.]+)[ ,]+([-\d.]+)[ ,]+([-\d.]+)\s*\)"), t) {
        let v: Vec<f64> = (1..=6).map(|i| pf(m.g(i))).collect::<FR<_>>()?;
        let (a, bb, c, d, e, f) = (v[0], v[1], v[2], v[3], v[4], v[5]);
        let pts: Vec<(f64, f64)> = corners.iter().map(|(x, y)| (a * x + c * y + e, bb * x + d * y + f)).collect();
        let xs = pts.iter().map(|p| p.0);
        let ys = pts.iter().map(|p| p.1);
        return Ok(Some((
            xs.clone().fold(f64::INFINITY, pymin),
            ys.clone().fold(f64::INFINITY, pymin),
            xs.fold(f64::NEG_INFINITY, pymax),
            ys.fold(f64::NEG_INFINITY, pymax),
        )));
    }
    if let Some(m) = search(re!(r"scale\(\s*([-\d.]+)(?:[ ,]+([-\d.]+))?\s*\)"), t) {
        let sx = pf(m.g(1))?;
        let sy = match m.group(2) {
            Some(s) if !s.is_empty() => pf(s)?,
            _ => sx,
        };
        return Ok(Some((x0 * sx, y0 * sy, x1 * sx, y1 * sy)));
    }
    if let Some(m) = search(re!(r"translate\(\s*([-\d.]+)(?:[ ,]+([-\d.]+))?\s*\)"), t) {
        let tx = pf(m.g(1))?;
        let ty = match m.group(2) {
            Some(s) if !s.is_empty() => pf(s)?,
            _ => 0.0,
        };
        return Ok(Some((x0 + tx, y0 + ty, x1 + tx, y1 + ty)));
    }
    Ok(None)
}

pub fn get_f(d: &std::collections::HashMap<String, String>, k: &str, default: f64) -> FR<f64> {
    match d.get(k) {
        Some(v) => pf(v),
        None => Ok(default),
    }
}

/// The world-space bounding box of an element tag.
pub fn element_bbox(tag: &str) -> FR<Option<BBox>> {
    let transform = search(re!(r#"\btransform="([^"]+)""#), tag).map(|m| m.g(1).to_string());
    let b = if tag.starts_with("<rect") {
        let v = attr_dict(re!(r#"(?<!-)\b(x|y|width|height)="([\d.]+)""#), tag);
        let (x, y) = (get_f(&v, "x", 0.0)?, get_f(&v, "y", 0.0)?);
        let (w, h) = (get_f(&v, "width", 0.0)?, get_f(&v, "height", 0.0)?);
        Some((x, y, x + w, y + h))
    } else {
        let Some(d) = search(re!(r#"\bd="([^"]+)""#), tag) else { return Ok(None) };
        path_bbox(d.g(1))?
    };
    match b {
        None => Ok(None),
        Some(b) => transform_bbox(b, transform.as_deref()),
    }
}

pub fn compute_iou(a: BBox, b: BBox) -> f64 {
    let (ix0, iy0) = (a.0.max(b.0), a.1.max(b.1));
    let (ix1, iy1) = (a.2.min(b.2), a.3.min(b.3));
    if ix1 <= ix0 || iy1 <= iy0 {
        return 0.0;
    }
    let inter = (ix1 - ix0) * (iy1 - iy0);
    let union = (a.2 - a.0) * (a.3 - a.1) + (b.2 - b.0) * (b.3 - b.1) - inter;
    if union > 0.0 { inter / union } else { 0.0 }
}
