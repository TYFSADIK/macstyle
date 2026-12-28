//! Text files as Windows apps write them: with or without a byte order mark, UTF-8, UTF-16 or the
//! old Windows code page. PowerShell 5.1 wrote macstyle's own lists in that code page.
use std::{fs, io, path::Path};

pub fn decode(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(&bytes[3..]).into_owned();
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let u: Vec<u16> = bytes[2..].as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        return String::from_utf16_lossy(&u);
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let u: Vec<u16> = bytes[2..].as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c)).collect();
        return String::from_utf16_lossy(&u);
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => ansi(bytes),
    }
}

#[cfg(windows)]
fn ansi(bytes: &[u8]) -> String {
    use windows::Win32::Globalization::{MultiByteToWideChar, CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS};
    unsafe {
        let n = MultiByteToWideChar(CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, None);
        if n <= 0 { return String::from_utf8_lossy(bytes).into_owned(); }
        let mut w = vec![0u16; n as usize];
        MultiByteToWideChar(CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, Some(&mut w));
        String::from_utf16_lossy(&w)
    }
}
#[cfg(not(windows))]
fn ansi(bytes: &[u8]) -> String { bytes.iter().map(|&b| b as char).collect() }

pub fn read(path: &Path) -> io::Result<String> { Ok(decode(&fs::read(path)?)) }

/// UTF-8 without a byte order mark (what Windows Terminal, PowerToys and Seelen UI write)
pub fn write(path: &Path, text: &str) -> io::Result<()> {
    if let Some(d) = path.parent() { fs::create_dir_all(d)?; }
    fs::write(path, text.as_bytes())
}

/// UTF-8 with a byte order mark: Windows PowerShell 5.1 reads a profile without one in the old code page
pub fn write_bom(path: &Path, text: &str) -> io::Result<()> {
    if let Some(d) = path.parent() { fs::create_dir_all(d)?; }
    let mut b = vec![0xEF, 0xBB, 0xBF];
    b.extend_from_slice(text.as_bytes());
    fs::write(path, b)
}

/// UTF-16 LE with a byte order mark (desktop.ini)
pub fn write_utf16(path: &Path, text: &str) -> io::Result<()> {
    let mut b = vec![0xFF, 0xFE];
    for u in text.encode_utf16() { b.extend_from_slice(&u.to_le_bytes()); }
    fs::write(path, b)
}

pub fn lines(path: &Path) -> Vec<String> {
    read(path).map(|t| t.lines().map(|l| l.trim_end_matches('\r').to_string()).filter(|l| !l.is_empty()).collect()).unwrap_or_default()
}

/// Reads JSON, also with a byte order mark. Windows PowerShell 5.1 could write a list as a list
/// inside a list: `flat_list` flattens that.
pub fn read_json(path: &Path) -> Option<serde_json::Value> {
    serde_json::from_str(read(path).ok()?.trim_start_matches('\u{feff}')).ok()
}

pub fn flat_list(v: Option<serde_json::Value>) -> Vec<serde_json::Value> {
    fn go(v: serde_json::Value, out: &mut Vec<serde_json::Value>) {
        match v {
            serde_json::Value::Array(a) => a.into_iter().for_each(|x| go(x, out)),
            serde_json::Value::Null => {}
            x => out.push(x),
        }
    }
    let mut out = Vec::new();
    if let Some(v) = v { go(v, &mut out) }
    out
}

pub fn write_json(path: &Path, v: &serde_json::Value) -> io::Result<()> {
    write(path, &serde_json::to_string_pretty(v).unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decodes_every_kind() {
        assert_eq!(decode(b"\xEF\xBB\xBFcaf\xC3\xA9"), "café");
        assert_eq!(decode(b"\xFF\xFEa\x00b\x00"), "ab");
        assert_eq!(decode("café".as_bytes()), "café");
    }
    #[test]
    fn flattens_nested_lists() {
        let v = serde_json::json!([[{"a":1},{"a":2}],{"a":3}]);
        assert_eq!(flat_list(Some(v)).len(), 3);
        assert_eq!(flat_list(Some(serde_json::json!({"a":1}))).len(), 1);
    }
}
