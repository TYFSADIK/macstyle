// WhiteSur-Light-soft: WhiteSur-Light with softer backgrounds. Only its gtk-3.0 and gtk-4.0
// stylesheets are new (background colours swapped by lib/map-softer.json, libadwaita's variables
// for gtk-4.0); everything else is a link into WhiteSur-Light. (lib/make-soft-theme.sh and
// lib/soften-css.py of the shell version.)
use crate::files;
use crate::sys::{Ctx, R};
use regex::Regex;
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

fn table(v: Option<&Value>) -> HashMap<String, String> {
    v.and_then(|v| v.as_object()).map(|o| o.iter().map(|(k, v)| (k.to_lowercase(), v.as_str().unwrap_or("").to_string())).collect()).unwrap_or_default()
}

/// The stylesheet with the mapping's background colours, `@define-color` values and (with_vars)
/// libadwaita variables; url()s are left as they are.
pub fn soften(css: &str, mapping: &Value, with_vars: bool) -> String {
    let bars = table(mapping.get("bars"));
    let rest = table(mapping.get("rest"));
    let defines: HashMap<String, String> = mapping
        .get("defines")
        .and_then(|v| v.as_object())
        .map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect())
        .unwrap_or_default();
    let define_re = Regex::new(r"(@define-color\s+)([\w-]+)(\s+)([^;]+);").unwrap();
    let css = define_re.replace_all(css, |c: &regex::Captures| {
        let name = &c[2];
        let value = defines.get(name).cloned().unwrap_or_else(|| c[4].to_string());
        format!("{}{}{}{};", &c[1], name, &c[3], value)
    });
    let bar = Regex::new(r"headerbar|\.titlebar|\.top-bar|\.toolbar|actionbar|searchbar").unwrap();
    let decl = Regex::new(r"(background(?:-color)?\s*:\s*)([^;}]+)").unwrap();
    let colour = Regex::new(r"#[0-9a-fA-F]{3,8}\b|rgba?\([^)]*\)").unwrap();
    let ws = Regex::new(r"\s+").unwrap();
    let rule = Regex::new(r"([^{}]+)\{([^{}]*)\}").unwrap();
    let mut out = rule
        .replace_all(&css, |m: &regex::Captures| {
            let selectors = &m[1];
            let is_bar = bar.is_match(selectors);
            let table = if is_bar { &bars } else { &rest };
            let body = decl.replace_all(&m[2], |d: &regex::Captures| {
                let swapped = colour.replace_all(&d[2], |c: &regex::Captures| {
                    let key = ws.replace_all(&c[0].to_lowercase(), " ").into_owned();
                    table
                        .get(&key)
                        .filter(|v| !v.is_empty())
                        .or_else(|| if is_bar { rest.get(&key).filter(|v| !v.is_empty()) } else { None })
                        .cloned()
                        .unwrap_or_else(|| c[0].to_string())
                });
                format!("{}{}", &d[1], swapped)
            });
            format!("{selectors}{{{body}}}")
        })
        .into_owned();
    if with_vars && let Some(vars) = mapping.get("vars").and_then(|v| v.as_object()).filter(|o| !o.is_empty()) {
        out.push_str("\n:root {\n");
        for (k, v) in vars {
            out.push_str(&format!("  {k}: {};\n", v.as_str().unwrap_or("")));
        }
        out.push_str("}\n");
    }
    out
}

/// Make OUT, a GTK theme next to SRC whose gtk-3.0 and gtk-4.0 stylesheets are softened.
pub fn make(src: &Path, out: &Path, mapping_file: &Path) -> R<()> {
    let src = std::fs::canonicalize(src).ctx(src.display())?;
    if !src.join("gtk-3.0/gtk.css").is_file() || !src.join("gtk-4.0/gtk.css").is_file() {
        return Err(format!("not a GTK theme: {}", src.display()));
    }
    let mapping: Value = serde_json::from_str(&files::read(mapping_file)).ctx(mapping_file.display())?;
    let name = out.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let new = out.with_file_name(format!("{name}.new"));
    files::rm_rf(&new)?;
    files::mkdir_p(&new)?;
    let mut entries: Vec<_> = std::fs::read_dir(&src).ctx(src.display())?.flatten().map(|e| e.file_name()).collect();
    entries.sort();
    let index_re = Regex::new(r"(?m)^(Name|GtkTheme|MetacityTheme)=.*$").unwrap();
    for base in entries {
        let entry = src.join(&base);
        let b = base.to_string_lossy();
        if b == "gtk-3.0" || b == "gtk-4.0" {
            std::fs::create_dir(new.join(&base)).ctx(b.to_string())?;
            let mut parts: Vec<_> = std::fs::read_dir(&entry).ctx(entry.display())?.flatten().map(|e| e.file_name()).collect();
            parts.sort();
            for part in parts {
                if part != "gtk.css" {
                    std::os::unix::fs::symlink(entry.join(&part), new.join(&base).join(&part)).ctx(part.to_string_lossy())?;
                }
            }
        } else if b == "index.theme" {
            let text = files::read(&entry);
            std::fs::write(new.join("index.theme"), index_re.replace_all(&text, |c: &regex::Captures| format!("{}={name}", &c[1])).as_ref())
                .ctx("index.theme")?;
        } else {
            std::os::unix::fs::symlink(&entry, new.join(&base)).ctx(b.to_string())?;
        }
    }
    let mut gtk3 = mapping.clone();
    if let Some(o) = gtk3.as_object_mut() {
        o.remove("vars");
    }
    std::fs::write(new.join("gtk-3.0/gtk.css"), soften(&files::read(&src.join("gtk-3.0/gtk.css")), &gtk3, false)).ctx("gtk-3.0/gtk.css")?;
    std::fs::write(new.join("gtk-4.0/gtk.css"), soften(&files::read(&src.join("gtk-4.0/gtk.css")), &mapping, true)).ctx("gtk-4.0/gtk.css")?;
    files::rm_rf(out)?;
    std::fs::rename(&new, out).ctx(out.display())
}

#[cfg(test)]
mod tests {
    #[test]
    fn softens_backgrounds_only() {
        let map: serde_json::Value = serde_json::json!({
            "bars": {"#ffffff": "#f3f3f5"}, "rest": {"#ffffff": "#f7f7f8"},
            "defines": {"window_bg_color": "#eeeef0"}, "vars": {"--x": "#111"}
        });
        let css = "@define-color window_bg_color #ffffff;\nheaderbar { background-color: #FFFFFF; color: #ffffff; }\n.view { background: #ffffff; }";
        let out = super::soften(css, &map, true);
        assert!(out.contains("@define-color window_bg_color #eeeef0;"));
        assert!(out.contains("headerbar { background-color: #f3f3f5; color: #ffffff; }"));
        assert!(out.contains(".view { background: #f7f7f8; }"));
        assert!(out.ends_with(":root {\n  --x: #111;\n}\n"));
    }
}
