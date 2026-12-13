//! Windows' folder and file pickers (taken from the Clancy launcher's `paths::pick_folder`).

use std::path::{Path, PathBuf};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn pick_folder(title: &str, start: &str, new_folder: bool) -> Option<PathBuf> {
    use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree};
    use windows_sys::Win32::UI::Shell::{
        BIF_NEWDIALOGSTYLE, BIF_NONEWFOLDERBUTTON, BIF_RETURNONLYFSDIRS, BROWSEINFOW, SHBrowseForFolderW, SHGetPathFromIDListW,
    };
    unsafe extern "system" fn callback(hwnd: windows_sys::Win32::Foundation::HWND, msg: u32, _l: isize, data: isize) -> i32 {
        const BFFM_INITIALIZED: u32 = 1;
        const BFFM_SETSELECTIONW: u32 = 0x0400 + 103;
        if msg == BFFM_INITIALIZED && data != 0 {
            // SAFETY: the dialog's window and the start path `pick_folder` keeps alive.
            unsafe { windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW(hwnd, BFFM_SETSELECTIONW, 1, data) };
        }
        0
    }
    let title = wide(title);
    let start_w = wide(start.trim());
    let has_start = !start.trim().is_empty() && Path::new(start.trim()).is_dir();
    // SAFETY: COM for this thread (already so where the window's library made it); a dialog
    // with terminated strings that live through it; the list it returns freed once.
    unsafe {
        CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let info = BROWSEINFOW {
            // No owner: it runs on a thread of its own, the launcher's window going on.
            hwndOwner: std::ptr::null_mut(),
            pidlRoot: std::ptr::null_mut(),
            pszDisplayName: std::ptr::null_mut(),
            lpszTitle: title.as_ptr(),
            ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE | if new_folder { 0 } else { BIF_NONEWFOLDERBUTTON },
            lpfn: Some(callback),
            lParam: if has_start { start_w.as_ptr() as isize } else { 0 },
            iImage: 0,
        };
        let list = SHBrowseForFolderW(&info);
        if list.is_null() {
            return None;
        }
        let mut buf = vec![0u16; 1024];
        let ok = SHGetPathFromIDListW(list, buf.as_mut_ptr()) != 0;
        CoTaskMemFree(list as *const _);
        if !ok {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let path = String::from_utf16_lossy(&buf[..len]);
        Some(PathBuf::from(path.trim_end_matches('\\')))
    }
}

/// A file chosen in Windows' Open dialog, limited to `pattern` (`nvngx_dlssnr.dll`).
pub fn pick_file(title: &str, label: &str, pattern: &str) -> Option<PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW};
    let title = wide(title);
    // "label\0pattern\0\0"
    let filter: Vec<u16> = label.encode_utf16().chain([0]).chain(pattern.encode_utf16()).chain([0, 0]).collect();
    let mut buf = vec![0u16; 1024];
    let mut ofn = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: buf.as_mut_ptr(),
        nMaxFile: buf.len() as u32,
        lpstrTitle: title.as_ptr(),
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    // SAFETY: a filled structure whose strings and buffer live through the call.
    if unsafe { GetOpenFileNameW(&mut ofn) } == 0 {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])))
}
