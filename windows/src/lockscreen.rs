//! The lock screen picture (Windows Runtime: Windows.System.UserProfile.LockScreen). Each call runs
//! on its own thread in the multithreaded apartment, where waiting on the result is safe.
use crate::sys::Res;
use std::path::{Path, PathBuf};

fn mta<T: Send + 'static>(f: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    std::thread::spawn(move || {
        unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED); }
        f()
    }).join().unwrap_or_else(|_| Err("the lock screen call stopped".into()))
}

pub fn set(pic: &Path) -> Res {
    let p = pic.display().to_string();
    mta(move || {
        use windows::Storage::StorageFile;
        use windows::System::UserProfile::LockScreen;
        let f = StorageFile::GetFileFromPathAsync(&windows::core::HSTRING::from(p.as_str())).and_then(|a| a.join()).map_err(|e| e.message())?;
        LockScreen::SetImageFileAsync(&f).and_then(|a| a.join()).map_err(|e| e.message())
    })
}

/// The picture on the lock screen now, kept as `dest` + .png or .jpg (from what it really is).
/// Ok(None): Windows did not hand one over.
pub fn save(dest: &Path) -> Res<Option<PathBuf>> {
    let dest = dest.to_path_buf();
    mta(move || {
        use windows::Storage::Streams::DataReader;
        use windows::System::UserProfile::LockScreen;
        let stream = match LockScreen::GetImageStream() { Ok(s) => s, Err(_) => return Ok(None) };
        let size = stream.Size().map_err(|e| e.message())? as u32;
        if size == 0 { return Ok(None); }
        let input = stream.GetInputStreamAt(0).map_err(|e| e.message())?;
        let reader = DataReader::CreateDataReader(&input).map_err(|e| e.message())?;
        let got = reader.LoadAsync(size).and_then(|a| a.join()).map_err(|e| e.message())?;
        if got == 0 { return Ok(None); }
        let mut bytes = vec![0u8; got as usize];
        reader.ReadBytes(&mut bytes).map_err(|e| e.message())?;
        let _ = reader.Close();
        let _ = stream.Close();
        let ext = if bytes.len() > 4 && bytes[0] == 0x89 && bytes[1] == 0x50 { "png" } else { "jpg" };
        let out = PathBuf::from(format!("{}.{ext}", dest.display()));
        if let Some(d) = out.parent() { let _ = std::fs::create_dir_all(d); }
        std::fs::write(&out, bytes).map_err(|e| e.to_string())?;
        Ok(Some(out))
    })
}

pub fn saved(original: &Path) -> Option<PathBuf> {
    ["png", "jpg"].iter().map(|e| original.join(format!("lockscreen.{e}"))).find(|p| p.is_file())
}
