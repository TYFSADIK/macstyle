//! The registry, with keys written as PowerShell writes them ("HKCU:\Software\...", "HKLM:\...").
//! That is also how they are stored in original\registry.json, so an install made by the old
//! PowerShell version can be undone by this one.
use serde_json::{json, Value};
use std::borrow::Cow;
use winreg::enums::*;
use winreg::{RegKey, RegValue};

#[derive(Clone, Debug, PartialEq)]
pub enum Val { Str(String), Expand(String), DWord(u32), QWord(u64), Binary(Vec<u8>), Multi(Vec<String>) }

fn split(path: &str) -> Option<(RegKey, String)> {
    let (root, rest) = path.split_once('\\').unwrap_or((path, ""));
    let hk = match root.trim_end_matches(':').to_ascii_uppercase().as_str() {
        "HKCU" | "HKEY_CURRENT_USER" => HKEY_CURRENT_USER,
        "HKLM" | "HKEY_LOCAL_MACHINE" => HKEY_LOCAL_MACHINE,
        "HKCR" | "HKEY_CLASSES_ROOT" => HKEY_CLASSES_ROOT,
        "HKU" | "HKEY_USERS" => HKEY_USERS,
        _ => return None,
    };
    Some((RegKey::predef(hk), rest.trim_matches('\\').to_string()))
}

pub fn is_reg_path(p: &str) -> bool {
    let u = p.to_ascii_uppercase();
    u.starts_with("HKCU:\\") || u.starts_with("HKLM:\\") || u.starts_with("HKEY_")
}

fn open(path: &str, write: bool) -> Option<RegKey> {
    let (root, sub) = split(path)?;
    let flags = if write { KEY_READ | KEY_WRITE } else { KEY_READ };
    root.open_subkey_with_flags(&sub, flags).ok()
}

pub fn key_exists(path: &str) -> bool { open(path, false).is_some() }

/// The parent of a key ("HKCU:\A\B" -> "HKCU:\A"), None at the top
pub fn parent(path: &str) -> Option<String> {
    let t = path.trim_end_matches('\\');
    let p = &t[..t.rfind('\\')?];
    if p.contains('\\') { Some(p.to_string()) } else { None }   // "HKCU:" itself is the top
}

fn utf16z(s: &str) -> Vec<u8> {
    s.encode_utf16().chain(Some(0)).flat_map(|u| u.to_le_bytes()).collect()
}
fn from_utf16(b: &[u8]) -> String {
    let u: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    let n = u.iter().position(|&c| c == 0).unwrap_or(u.len());
    String::from_utf16_lossy(&u[..n])
}

pub fn get(path: &str, name: &str) -> Option<Val> {
    let k = open(path, false)?;
    let v = k.get_raw_value(name).ok()?;
    let b = &v.bytes;
    Some(match v.vtype {
        REG_SZ => Val::Str(from_utf16(b)),
        REG_EXPAND_SZ => Val::Expand(from_utf16(b)),
        REG_DWORD => Val::DWord(u32::from_le_bytes(b.get(..4)?.try_into().ok()?)),
        REG_QWORD => Val::QWord(u64::from_le_bytes(b.get(..8)?.try_into().ok()?)),
        REG_MULTI_SZ => {
            let u: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
            Val::Multi(u.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect())
        }
        _ => Val::Binary(b.to_vec()),
    })
}

pub fn get_string(path: &str, name: &str) -> Option<String> {
    match get(path, name)? { Val::Str(s) | Val::Expand(s) => Some(s), Val::DWord(d) => Some(d.to_string()), _ => None }
}
pub fn get_dword(path: &str, name: &str) -> Option<u32> {
    match get(path, name)? { Val::DWord(d) => Some(d), _ => None }
}

pub fn value_names(path: &str) -> Vec<String> {
    open(path, false).map(|k| k.enum_values().flatten().map(|(n, _)| n).collect()).unwrap_or_default()
}
pub fn subkeys(path: &str) -> Vec<String> {
    open(path, false).map(|k| k.enum_keys().flatten().collect()).unwrap_or_default()
}

pub fn set(path: &str, name: &str, v: &Val) -> Result<(), String> {
    let (root, sub) = split(path).ok_or(format!("not a registry key: {path}"))?;
    let (k, _) = root.create_subkey(&sub).map_err(|e| format!("{path}: {e}"))?;
    let (bytes, vtype) = match v {
        Val::Str(s) => (utf16z(s), REG_SZ),
        Val::Expand(s) => (utf16z(s), REG_EXPAND_SZ),
        Val::DWord(d) => (d.to_le_bytes().to_vec(), REG_DWORD),
        Val::QWord(q) => (q.to_le_bytes().to_vec(), REG_QWORD),
        Val::Binary(b) => (b.clone(), REG_BINARY),
        Val::Multi(m) => {
            let mut b: Vec<u8> = Vec::new();
            for s in m { b.extend(utf16z(s)); }
            b.extend([0, 0]);
            (b, REG_MULTI_SZ)
        }
    };
    k.set_raw_value(name, &RegValue { bytes: Cow::Owned(bytes), vtype }).map_err(|e| format!("{path}\\{name}: {e}"))
}

pub fn delete_value(path: &str, name: &str) {
    if let Some(k) = open(path, true) { let _ = k.delete_value(name); }
}

pub fn delete_tree(path: &str) -> Result<(), String> {
    let (root, sub) = split(path).ok_or(format!("not a registry key: {path}"))?;
    if sub.is_empty() { return Err(format!("refusing to delete {path}")); }
    match root.delete_subkey_all(&sub) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{path}: {e}")),
    }
}

// ------------------------------------------------- registry.json (the format PowerShell wrote)

/// The kind as PowerShell names it, and the value as PowerShell's ConvertTo-Json wrote it
pub fn to_json(v: &Val) -> (Value, &'static str) {
    match v {
        Val::Str(s) => (json!(s), "String"),
        Val::Expand(s) => (json!(s), "ExpandString"),
        Val::DWord(d) => (json!(*d as i32), "DWord"),
        Val::QWord(q) => (json!(*q as i64), "QWord"),
        Val::Binary(b) => (json!(b), "Binary"),
        Val::Multi(m) => (json!(m), "MultiString"),
    }
}

pub fn from_json(v: &Value, kind: &str) -> Option<Val> {
    Some(match kind {
        "String" => Val::Str(v.as_str().map(String::from).unwrap_or_else(|| v.to_string())),
        "ExpandString" => Val::Expand(v.as_str().unwrap_or_default().to_string()),
        "DWord" => Val::DWord(v.as_i64().or_else(|| v.as_u64().map(|u| u as i64)).or_else(|| v.as_str()?.parse().ok())? as u32),
        "QWord" => Val::QWord(v.as_i64().map(|i| i as u64).or_else(|| v.as_u64())?),
        "Binary" => Val::Binary(v.as_array()?.iter().filter_map(|x| x.as_u64().map(|b| b as u8)).collect()),
        "MultiString" => Val::Multi(match v {
            Value::Array(a) => a.iter().filter_map(|x| x.as_str().map(String::from)).collect(),
            Value::String(s) => vec![s.clone()],
            _ => vec![],
        }),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn json_round_trip_like_powershell() {
        for v in [Val::Str("a".into()), Val::Expand("%X%".into()), Val::DWord(0xFFFF840A), Val::QWord(7), Val::Binary(vec![1, 2]), Val::Multi(vec!["a".into(), "b".into()])] {
            let (j, k) = to_json(&v);
            assert_eq!(from_json(&j, k), Some(v));
        }
        // PowerShell stored 0xFFFF840A as a negative Int32
        assert_eq!(from_json(&json!(-31734), "DWord"), Some(Val::DWord(0xFFFF840A)));
    }
    #[test]
    fn parents() {
        assert_eq!(parent(r"HKCU:\Software\A\B").as_deref(), Some(r"HKCU:\Software\A"));
        assert_eq!(parent(r"HKCU:\Software").as_deref(), None);
    }
}
