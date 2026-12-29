// What the converter needs from Python to give the same results: colorsys, round(), float(), the
// % operator on floats, and regular expressions with look-around (fancy-regex).
use std::sync::OnceLock;

/// A conversion that cannot go on (Python raised an exception there).
#[derive(Debug)]
pub struct Fail(pub String);

pub type FR<T> = Result<T, Fail>;

/// Python's float() for the [\d.]+ strings of SVG attributes.
pub fn pf(s: &str) -> FR<f64> {
    let t = s.trim();
    if t.is_empty() || t == "." {
        return Err(Fail(format!("could not convert string to float: '{s}'")));
    }
    t.parse::<f64>().map_err(|_| Fail(format!("could not convert string to float: '{s}'")))
}

/// Python's % on floats (the result has the sign of the divisor).
pub fn pmod(a: f64, b: f64) -> f64 {
    let m = a % b;
    if m != 0.0 && ((b < 0.0) != (m < 0.0)) { m + b } else { m }
}

/// Python's round(x): halves to even.
pub fn pround(x: f64) -> i64 {
    x.round_ties_even() as i64
}

pub fn rgb_to_hls(r: f64, g: f64, b: f64) -> (f64, f64, f64) {
    let maxc = r.max(g).max(b);
    let minc = r.min(g).min(b);
    let sumc = maxc + minc;
    let rangec = maxc - minc;
    let l = sumc / 2.0;
    if minc == maxc {
        return (0.0, l, 0.0);
    }
    let s = if l <= 0.5 { rangec / sumc } else { rangec / (2.0 - maxc - minc) };
    let rc = (maxc - r) / rangec;
    let gc = (maxc - g) / rangec;
    let bc = (maxc - b) / rangec;
    let h = if r == maxc {
        bc - gc
    } else if g == maxc {
        2.0 + rc - bc
    } else {
        4.0 + gc - rc
    };
    (pmod(h / 6.0, 1.0), l, s)
}

const ONE_THIRD: f64 = 1.0 / 3.0;
const ONE_SIXTH: f64 = 1.0 / 6.0;
const TWO_THIRD: f64 = 2.0 / 3.0;

fn v(m1: f64, m2: f64, hue: f64) -> f64 {
    let hue = pmod(hue, 1.0);
    if hue < ONE_SIXTH {
        return m1 + (m2 - m1) * hue * 6.0;
    }
    if hue < 0.5 {
        return m2;
    }
    if hue < TWO_THIRD {
        return m1 + (m2 - m1) * (TWO_THIRD - hue) * 6.0;
    }
    m1
}

pub fn hls_to_rgb(h: f64, l: f64, s: f64) -> (f64, f64, f64) {
    if s == 0.0 {
        return (l, l, l);
    }
    let m2 = if l <= 0.5 { l * (1.0 + s) } else { l + s - (l * s) };
    let m1 = 2.0 * l - m2;
    (v(m1, m2, h + ONE_THIRD), v(m1, m2, h), v(m1, m2, h - ONE_THIRD))
}

pub type Re = fancy_regex::Regex;

/// A compiled pattern, kept for the whole run.
#[macro_export]
macro_rules! re {
    ($pat:expr) => {{
        static R: std::sync::OnceLock<$crate::frost::util::Re> = std::sync::OnceLock::new();
        R.get_or_init(|| $crate::frost::util::Re::new($pat).expect($pat))
    }};
}

/// A pattern made at run time (from an id), cached by its text.
pub fn dyn_re(pat: &str) -> Re {
    static CACHE: OnceLock<std::sync::Mutex<std::collections::HashMap<String, Re>>> = OnceLock::new();
    let m = CACHE.get_or_init(Default::default);
    let mut g = m.lock().unwrap();
    g.entry(pat.to_string()).or_insert_with(|| Re::new(pat).expect(pat)).clone()
}

pub struct M<'t> {
    pub start: usize,
    pub end: usize,
    pub text: &'t str,
    caps: Option<fancy_regex::Captures<'t, str>>,
}

impl<'t> M<'t> {
    pub fn group(&self, i: usize) -> Option<&'t str> {
        self.caps.as_ref().and_then(|c| c.get(i)).map(|m| m.as_str())
    }
    pub fn g(&self, i: usize) -> &'t str {
        self.group(i).unwrap_or("")
    }
    pub fn gstart(&self, i: usize) -> usize {
        self.caps.as_ref().and_then(|c| c.get(i)).map(|m| m.start()).unwrap_or(self.start)
    }
    pub fn gend(&self, i: usize) -> usize {
        self.caps.as_ref().and_then(|c| c.get(i)).map(|m| m.end()).unwrap_or(self.end)
    }
}

/// re.search
pub fn search<'t>(re: &Re, text: &'t str) -> Option<M<'t>> {
    search_from(re, text, 0)
}

pub fn search_from<'t>(re: &Re, text: &'t str, pos: usize) -> Option<M<'t>> {
    let c = re.captures_from_pos(text, pos).ok().flatten()?;
    let m = c.get(0).unwrap();
    Some(M { start: m.start(), end: m.end(), text: m.as_str(), caps: Some(c) })
}

/// re.finditer (non-overlapping, empty matches step one character on)
pub fn finditer<'t>(re: &Re, text: &'t str) -> Vec<M<'t>> {
    finditer_from(re, text, 0)
}

pub fn finditer_from<'t>(re: &Re, text: &'t str, from: usize) -> Vec<M<'t>> {
    let mut out = Vec::new();
    let mut pos = from;
    while pos <= text.len() {
        let Some(m) = search_from(re, text, pos) else { break };
        if m.end == m.start {
            pos = m.end + text[m.end..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
        } else {
            pos = m.end;
        }
        out.push(m);
    }
    out
}

/// re.findall with groups: each match's groups 1..=n
pub fn findall_groups(re: &Re, text: &str, n: usize) -> Vec<Vec<String>> {
    finditer(re, text).iter().map(|m| (1..=n).map(|i| m.g(i).to_string()).collect()).collect()
}

/// re.findall without groups (the whole match)
pub fn findall(re: &Re, text: &str) -> Vec<String> {
    finditer(re, text).iter().map(|m| m.text.to_string()).collect()
}

/// re.sub with a function; count 0 means all.
pub fn sub_fn<F: FnMut(&M) -> FR<String>>(re: &Re, text: &str, count: usize, mut f: F) -> FR<String> {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for (n, m) in finditer(re, text).into_iter().enumerate() {
        if count > 0 && n >= count {
            break;
        }
        out.push_str(&text[last..m.start]);
        out.push_str(&f(&m)?);
        last = m.end;
    }
    out.push_str(&text[last..]);
    Ok(out)
}

/// re.sub with a fixed replacement (no group references).
pub fn sub(re: &Re, text: &str, repl: &str, count: usize) -> String {
    sub_fn(re, text, count, |_| Ok(repl.to_string())).unwrap()
}

/// dict(re.findall(PATTERN, tag)) for two groups: the last value of each key wins.
pub fn attr_dict(re: &Re, tag: &str) -> std::collections::HashMap<String, String> {
    let mut d = std::collections::HashMap::new();
    for g in findall_groups(re, tag, 2) {
        d.insert(g[0].clone(), g[1].clone());
    }
    d
}

/// Python's f"{x:.3f}".rstrip("0").rstrip(".")
pub fn trim3(x: f64) -> String {
    let s = format!("{x:.3}");
    let s = s.trim_end_matches('0');
    s.trim_end_matches('.').to_string()
}

/// text[max(0, at - n chars) : at]
pub fn chars_before(text: &str, at: usize, n: usize) -> &str {
    let mut start = at;
    let mut k = 0;
    while k < n && start > 0 {
        start -= 1;
        while !text.is_char_boundary(start) {
            start -= 1;
        }
        k += 1;
    }
    &text[start..at]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn python_like() {
        assert_eq!(pround(17.5), 18);
        assert_eq!(pround(16.5), 16);
        assert_eq!(pmod(-0.25, 1.0), 0.75);
        assert_eq!(trim3(0.0), "0");
        assert_eq!(trim3(12.3456), "12.346");
        assert_eq!(trim3(10.0), "10");
        let (h, l, s) = rgb_to_hls(1.0, 0.0, 0.0);
        assert_eq!((h, l, s), (0.0, 0.5, 1.0));
    }
}
