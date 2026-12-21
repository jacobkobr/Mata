use std::{os::windows::ffi::OsStrExt, path::Path, ptr::null};
use windows_sys::Win32::Storage::FileSystem::ReplaceFileW;

/// Use the Windows replacement operation with metadata merge errors enabled.
pub fn replace(target: &Path, staged: &Path) -> std::io::Result<()> {
    let wide = |path: &Path| {
        path.as_os_str()
            .encode_wide()
            .chain([0])
            .collect::<Vec<_>>()
    };
    let target = wide(target);
    let staged = wide(staged);
    // The file picker and generated sibling path cannot contain interior NULs.
    // Both buffers live until the synchronous call returns. No backup or reserved data.
    if unsafe { ReplaceFileW(target.as_ptr(), staged.as_ptr(), null(), 0, null(), null()) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// Move within a volume without replacing an existing destination.
pub fn move_new(from: &Path, to: &Path) -> std::io::Result<()> {
    let wide = |s: &Path| s.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    let a = wide(from);
    let b = wide(to);
    // Both validated, nul-terminated absolute paths outlive this synchronous call.
    if unsafe { windows_sys::Win32::Storage::FileSystem::MoveFileW(a.as_ptr(), b.as_ptr()) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}
