#![forbid(unsafe_code)]
use std::{fs::File, io::Read, path::Path};
pub fn read(path: &Path) -> Result<String, String> {
    let mut text = String::new();
    File::open(path)
        .and_then(|f| f.take(128 * 1024 + 1).read_to_string(&mut text))
        .map_err(|_| "Select a readable UTF-8 text file")?;
    if text.len() > 128 * 1024 || text.contains('\0') {
        return Err("Choose a text file up to 128 KiB".into());
    }
    Ok(text)
}
