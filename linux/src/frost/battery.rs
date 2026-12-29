// Battery charging icons: an Apple-green charge and a white lightning bolt, in every variant. The
// file is read as an XML tree and written back the way Python's ElementTree writes it (the
// original converter did it that way), so the results match.
use super::util::{FR, Fail};

const SVG: &str = "http://www.w3.org/2000/svg";
const XLINK: &str = "http://www.w3.org/1999/xlink";
const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";

const BOLT_MARKERS: &[&str] =
    &["6.1581", "4.0542", "m17 9-7", "7.334", "10.834", "3.4206", "4.3047", "8.834 4-3.334", "3.334 5h3l-0.75 3", "3.334-5h-3l0.75-3"];
const SHELL_MARKERS: &[&str] = &[
    "m3 3c-1.662",
    "m4 7c-1.108",
    "m3 5c-1.662",
    "m3.3125 3",
    "M 3.3125 3",
    "m15 6v4",
    "m15 9.5",
    "m20 10v4",
    "m18 6v4",
    "M 4,7",
    "m2 3c-1.108",
    "m4.5 8c-2.493",
];

pub fn is_battery_charging_icon(name: &str) -> bool {
    let l = name.to_lowercase();
    l.contains("charging") || l.contains("plugged")
}

#[derive(Debug, Default)]
pub struct El {
    pub tag: String,
    pub attrs: Vec<(String, String)>,
    pub text: Option<String>,
    pub tail: Option<String>,
    pub children: Vec<El>,
}

impl El {
    fn get(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
    }
    fn set(&mut self, k: &str, v: &str) {
        match self.attrs.iter_mut().find(|(a, _)| a == k) {
            Some(e) => e.1 = v.to_string(),
            None => self.attrs.push((k.to_string(), v.to_string())),
        }
    }
    fn del(&mut self, k: &str) {
        self.attrs.retain(|(a, _)| a != k);
    }
    fn has(&self, k: &str) -> bool {
        self.attrs.iter().any(|(a, _)| a == k)
    }
}

// --- a small XML parser with namespaces (what expat gives ElementTree) ---------------------------

struct P<'a> {
    s: &'a str,
    i: usize,
}

fn err<T>(m: &str) -> FR<T> {
    Err(Fail(format!("XML: {m}")))
}

fn decode(raw: &str, attr: bool) -> FR<String> {
    // line ends first, then (in attributes) blanks become spaces, then entities
    let raw = raw.replace("\r\n", "\n").replace('\r', "\n");
    let raw = if attr { raw.replace(['\n', '\t'], " ") } else { raw };
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw.as_str();
    while let Some(a) = rest.find('&') {
        out.push_str(&rest[..a]);
        let Some(b) = rest[a..].find(';') else { return err("bad entity") };
        let name = &rest[a + 1..a + b];
        match name {
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "amp" => out.push('&'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            n if n.starts_with("#x") || n.starts_with("#X") => {
                out.push(char::from_u32(u32::from_str_radix(&n[2..], 16).map_err(|_| Fail("bad char ref".into()))?).ok_or(Fail("bad char".into()))?)
            }
            n if n.starts_with('#') => {
                out.push(char::from_u32(n[1..].parse::<u32>().map_err(|_| Fail("bad char ref".into()))?).ok_or(Fail("bad char".into()))?)
            }
            _ => return err("undefined entity"),
        }
        rest = &rest[a + b + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

impl P<'_> {
    fn starts(&self, t: &str) -> bool {
        self.s[self.i..].starts_with(t)
    }
    fn skip_to(&mut self, t: &str) -> FR<()> {
        match self.s[self.i..].find(t) {
            Some(k) => {
                self.i += k + t.len();
                Ok(())
            }
            None => err("unclosed construct"),
        }
    }
    fn ws(&mut self) {
        while self.i < self.s.len() && matches!(self.s.as_bytes()[self.i], b' ' | b'\t' | b'\r' | b'\n') {
            self.i += 1;
        }
    }
    fn name(&mut self) -> FR<String> {
        let st = self.i;
        while self.i < self.s.len() {
            let c = self.s.as_bytes()[self.i];
            if matches!(c, b' ' | b'\t' | b'\r' | b'\n' | b'/' | b'>' | b'=' | b'<' | b'"' | b'\'') {
                break;
            }
            self.i += 1;
        }
        if self.i == st { err("name expected") } else { Ok(self.s[st..self.i].to_string()) }
    }
    /// Skip comments, processing instructions and the doctype between elements.
    fn misc(&mut self) -> FR<()> {
        loop {
            self.ws();
            if self.starts("<!--") {
                self.skip_to("-->")?;
            } else if self.starts("<?") {
                self.skip_to("?>")?;
            } else if self.starts("<!DOCTYPE") {
                let rest = &self.s[self.i..];
                let gt = rest.find('>').ok_or(Fail("doctype".into()))?;
                if rest[..gt].contains('[') {
                    return err("internal DTD subsets are not supported");
                }
                self.i += gt + 1;
            } else {
                return Ok(());
            }
        }
    }
}

type Scope = Vec<(String, String)>; // prefix -> uri ("" is the default)

fn resolve(name: &str, scopes: &[Scope], is_attr: bool) -> FR<String> {
    let (prefix, local) = match name.split_once(':') {
        Some((p, l)) => (p, l),
        None => ("", name),
    };
    if prefix == "xml" {
        return Ok(format!("{{{XML_NS}}}{local}"));
    }
    if prefix.is_empty() && is_attr {
        return Ok(local.to_string());
    }
    for s in scopes.iter().rev() {
        if let Some((_, uri)) = s.iter().rev().find(|(p, _)| p == prefix) {
            return Ok(if uri.is_empty() { local.to_string() } else { format!("{{{uri}}}{local}") });
        }
    }
    if prefix.is_empty() { Ok(local.to_string()) } else { err("unbound prefix") }
}

fn parse_element(p: &mut P, scopes: &mut Vec<Scope>) -> FR<El> {
    if !p.starts("<") {
        return err("element expected");
    }
    p.i += 1;
    let raw_tag = p.name()?;
    let mut raw_attrs: Vec<(String, String)> = Vec::new();
    let mut scope: Scope = Vec::new();
    let self_closing;
    loop {
        p.ws();
        if p.starts("/>") {
            p.i += 2;
            self_closing = true;
            break;
        }
        if p.starts(">") {
            p.i += 1;
            self_closing = false;
            break;
        }
        let n = p.name()?;
        p.ws();
        if !p.starts("=") {
            return err("= expected");
        }
        p.i += 1;
        p.ws();
        let q = p.s[p.i..].chars().next().ok_or(Fail("value".into()))?;
        if q != '"' && q != '\'' {
            return err("quote expected");
        }
        p.i += 1;
        let end = p.s[p.i..].find(q).ok_or(Fail("unclosed value".into()))?;
        let raw = &p.s[p.i..p.i + end];
        if raw.contains('<') {
            return err("< in attribute value");
        }
        let v = decode(raw, true)?;
        p.i += end + 1;
        if n == "xmlns" {
            scope.push((String::new(), v));
        } else if let Some(pre) = n.strip_prefix("xmlns:") {
            scope.push((pre.to_string(), v));
        } else {
            raw_attrs.push((n, v));
        }
    }
    scopes.push(scope);
    let mut el = El { tag: resolve(&raw_tag, scopes, false)?, ..Default::default() };
    for (n, v) in raw_attrs {
        let k = resolve(&n, scopes, true)?;
        if el.has(&k) {
            return err("duplicate attribute");
        }
        el.attrs.push((k, v));
    }
    if !self_closing {
        let mut text = String::new();
        loop {
            let rest = &p.s[p.i..];
            let lt = rest.find('<').ok_or(Fail("unclosed element".into()))?;
            text.push_str(&decode(&rest[..lt], false)?);
            p.i += lt;
            if p.starts("</") {
                p.i += 2;
                let n = p.name()?;
                if n != raw_tag {
                    return err("mismatched tag");
                }
                p.ws();
                if !p.starts(">") {
                    return err("> expected");
                }
                p.i += 1;
                break;
            } else if p.starts("<!--") {
                p.skip_to("-->")?;
            } else if p.starts("<?") {
                p.skip_to("?>")?;
            } else if p.starts("<![CDATA[") {
                p.i += 9;
                let end = p.s[p.i..].find("]]>").ok_or(Fail("cdata".into()))?;
                text.push_str(&p.s[p.i..p.i + end].replace("\r\n", "\n"));
                p.i += end + 3;
            } else {
                // text before the first child is the element's text; after a child, its tail
                if el.children.is_empty() {
                    if !text.is_empty() {
                        el.text = Some(std::mem::take(&mut text));
                    }
                } else if !text.is_empty() {
                    el.children.last_mut().unwrap().tail = Some(std::mem::take(&mut text));
                }
                text.clear();
                let child = parse_element(p, scopes)?;
                el.children.push(child);
            }
        }
        if !text.is_empty() {
            if el.children.is_empty() {
                el.text = Some(text);
            } else {
                el.children.last_mut().unwrap().tail = Some(text);
            }
        }
    }
    scopes.pop();
    Ok(el)
}

pub fn parse(s: &str) -> FR<El> {
    let s = s.strip_prefix('\u{feff}').unwrap_or(s);
    let mut p = P { s, i: 0 };
    p.misc()?;
    let root = parse_element(&mut p, &mut Vec::new())?;
    p.misc()?;
    if p.i < p.s.len() {
        return err("junk after the document element");
    }
    Ok(root)
}

// --- writing it as ElementTree does ----------------------------------------------------------------

fn namespace_map(uri: &str) -> Option<&'static str> {
    Some(match uri {
        XML_NS => "xml",
        "http://www.w3.org/1999/xhtml" => "html",
        "http://www.w3.org/1999/02/22-rdf-syntax-ns#" => "rdf",
        "http://schemas.xmlsoap.org/wsdl/" => "wsdl",
        "http://www.w3.org/2001/XMLSchema" => "xs",
        "http://www.w3.org/2001/XMLSchema-instance" => "xsi",
        "http://purl.org/dc/elements/1.1/" => "dc",
        SVG => "",
        XLINK => "xlink",
        _ => return None,
    })
}

struct Names {
    qnames: Vec<(String, String)>,
    namespaces: Vec<(String, String)>, // uri -> prefix, in order found
}

impl Names {
    fn add(&mut self, q: &str) {
        if self.qnames.iter().any(|(k, _)| k == q) {
            return;
        }
        if let Some(rest) = q.strip_prefix('{') {
            let (uri, tag) = rest.rsplit_once('}').unwrap();
            let prefix = match self.namespaces.iter().find(|(u, _)| u == uri) {
                Some((_, p)) => p.clone(),
                None => {
                    let p = namespace_map(uri).map(String::from).unwrap_or_else(|| format!("ns{}", self.namespaces.len()));
                    if p != "xml" {
                        self.namespaces.push((uri.to_string(), p.clone()));
                    }
                    p
                }
            };
            let qn = if prefix.is_empty() { tag.to_string() } else { format!("{prefix}:{tag}") };
            self.qnames.push((q.to_string(), qn));
        } else {
            self.qnames.push((q.to_string(), q.to_string()));
        }
    }
    fn get(&self, q: &str) -> &str {
        &self.qnames.iter().find(|(k, _)| k == q).unwrap().1
    }
}

fn collect(el: &El, n: &mut Names) {
    n.add(&el.tag);
    for (k, _) in &el.attrs {
        n.add(k);
    }
    for c in &el.children {
        collect(c, n);
    }
}

fn esc_attr(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\r', "&#13;")
        .replace('\n', "&#10;")
        .replace('\t', "&#09;")
}

fn esc_cdata(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn write(el: &El, n: &Names, root: bool, out: &mut String) {
    let tag = n.get(&el.tag);
    out.push('<');
    out.push_str(tag);
    if root {
        let mut ns = n.namespaces.clone();
        ns.sort_by(|a, b| a.1.cmp(&b.1));
        for (uri, p) in ns {
            let k = if p.is_empty() { String::new() } else { format!(":{p}") };
            out.push_str(&format!(" xmlns{k}=\"{}\"", esc_attr(&uri)));
        }
    }
    for (k, v) in &el.attrs {
        out.push_str(&format!(" {}=\"{}\"", n.get(k), esc_attr(v)));
    }
    let text = el.text.as_deref().filter(|t| !t.is_empty());
    if text.is_some() || !el.children.is_empty() {
        out.push('>');
        if let Some(t) = text {
            out.push_str(&esc_cdata(t));
        }
        for c in &el.children {
            write(c, n, false, out);
        }
        out.push_str(&format!("</{tag}>"));
    } else {
        out.push_str(" />");
    }
    if let Some(t) = el.tail.as_deref().filter(|t| !t.is_empty()) {
        out.push_str(&esc_cdata(t));
    }
}

pub fn tostring(root: &El) -> String {
    let mut n = Names { qnames: Vec::new(), namespaces: Vec::new() };
    collect(root, &mut n);
    let mut out = String::new();
    write(root, &n, true, &mut out);
    out
}

// --- the transformation ----------------------------------------------------------------------------

fn clean_style(style: &str, keep_fill: &str, stroke_spec: &str) -> String {
    let drop = ["fill:", "fill-opacity:", "color:", "stroke:", "stroke-width:", "stroke-linejoin:", "stroke-linecap:", "paint-order:", "-inkscape-stroke:"];
    let mut parts: Vec<String> = style.split(';').map(|p| p.trim().to_string()).filter(|p| !p.is_empty() && !drop.iter().any(|d| p.starts_with(d))).collect();
    if !keep_fill.is_empty() {
        parts.push(format!("fill:{keep_fill}"));
    }
    if !stroke_spec.is_empty() {
        parts.push(stroke_spec.to_string());
    }
    parts.join(";")
}

fn local(tag: &str) -> &str {
    tag.rsplit('}').next().unwrap_or(tag)
}

fn each_mut(el: &mut El, f: &mut dyn FnMut(&mut El)) {
    f(el);
    for c in el.children.iter_mut() {
        each_mut(c, f);
    }
}

pub fn transform_battery_svg(content: &str, dark: bool) -> FR<String> {
    let mut root = parse(content)?;
    let text_color = if dark { "#f2f2f2" } else { "#232629" };
    let defs_tag = format!("{{{SVG}}}defs");
    let style_tag = format!("{{{SVG}}}style");
    if let Some(defs) = root.children.iter_mut().find(|c| c.tag == defs_tag)
        && let Some(style) = defs.children.iter_mut().find(|c| c.tag == style_tag)
        && style.get("id") == Some("current-color-scheme")
    {
        style.text = Some(format!(".ColorScheme-Text {{ color:{text_color}; }} .ColorScheme-PositiveText {{ color:#30d158; }}"));
    }
    each_mut(&mut root, &mut |el| {
        let tag = local(&el.tag).to_string();
        if tag != "path" && tag != "rect" {
            return;
        }
        if el.get("transform").unwrap_or("").contains("translate(-1 -25.427)") {
            return;
        }
        let d = el.get("d").unwrap_or("").to_string();
        let bolt = (tag == "path" || tag == "polygon") && BOLT_MARKERS.iter().any(|m| d.contains(m));
        let op = el.get("opacity").unwrap_or("").to_string();
        let shell = [".5", "0.5", ".45", "0.45", ".35", "0.35"].contains(&op.as_str()) || SHELL_MARKERS.iter().any(|m| d.contains(m));
        if bolt {
            el.set("fill", "#ffffff");
            el.set("opacity", "1");
            if el.get("transform").unwrap_or("").contains("scale(") {
                el.del("transform");
            }
            el.del("class");
            el.del("color");
            if dark {
                el.set("stroke", "none");
                for k in ["stroke-width", "stroke-linejoin", "stroke-linecap", "paint-order"] {
                    el.del(k);
                }
                if let Some(s) = el.get("style").map(String::from) {
                    el.set("style", &clean_style(&s, "#ffffff", "stroke:none"));
                }
            } else {
                el.set("stroke", "#1c1c1e");
                el.set("stroke-width", "0.8");
                el.set("stroke-linejoin", "round");
                el.set("paint-order", "stroke fill");
                if let Some(s) = el.get("style").map(String::from) {
                    el.set("style", &clean_style(&s, "#ffffff", "paint-order:stroke fill;stroke:#1c1c1e;stroke-width:0.8;stroke-linejoin:round"));
                }
            }
        } else if shell {
            el.set("class", "ColorScheme-Text");
            el.set("fill", "currentColor");
            el.set("opacity", "0.5");
            if let Some(s) = el.get("style").map(String::from) {
                el.set("style", &clean_style(&s, "currentColor", ""));
            }
        } else {
            el.set("fill", "#30d158");
            el.set("opacity", "1");
            el.del("class");
            if let Some(s) = el.get("style").map(String::from) {
                el.set("style", &clean_style(&s, "#30d158", ""));
            }
            el.del("color");
        }
    });
    Ok(tostring(&root))
}
