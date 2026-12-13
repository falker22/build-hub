//! Small pieces shared by the hub's modules.

/// The line a long task shows while it runs (download, install).
pub type Progress = std::sync::Arc<std::sync::Mutex<String>>;

/// Taken from the Clancy launcher (`optiscaler::set_keys`): `text` (an INI file) with each
/// `(section, key, value)` set: the key's line in the section changed, else added at the end of
/// the section, else the section added at the end. Every other line, and the file's line ends,
/// as they were. Sections and keys without regard to case.
pub fn set_keys(text: &str, keys: &[(&str, &str, &str)]) -> String {
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    for &(section, key, value) in keys {
        let mut current = String::new();
        let mut end = None;
        let mut done = false;
        for (i, line) in lines.iter_mut().enumerate() {
            let t = line.trim();
            if let Some(name) = t.strip_prefix('[').and_then(|l| l.split(']').next()) {
                current = name.trim().to_owned();
                if current.eq_ignore_ascii_case(section) {
                    end = Some(i + 1);
                }
                continue;
            }
            if !current.eq_ignore_ascii_case(section) || t.is_empty() || t.starts_with(';') || t.starts_with('#') {
                continue;
            }
            end = Some(i + 1);
            if let Some((k, _)) = t.split_once('=')
                && k.trim().eq_ignore_ascii_case(key)
            {
                *line = format!("{}={value}", k.trim());
                done = true;
                break;
            }
        }
        if !done {
            match end {
                Some(at) => lines.insert(at, format!("{key}={value}")),
                None => {
                    lines.push(String::new());
                    lines.push(format!("[{section}]"));
                    lines.push(format!("{key}={value}"));
                }
            }
        }
    }
    let mut out = lines.join(nl);
    if text.ends_with('\n') {
        out.push_str(nl);
    }
    out
}

/// The value of `key` in `section` of an INI text, as written (trimmed), if there is one.
/// Commented lines (`;`, `#`) are not read.
pub fn ini_value(text: &str, section: &str, key: &str) -> Option<String> {
    let mut current = String::new();
    for line in text.lines() {
        let t = line.trim();
        if let Some(name) = t.strip_prefix('[').and_then(|l| l.split(']').next()) {
            current = name.trim().to_owned();
            continue;
        }
        if t.starts_with(';') || t.starts_with('#') || !current.eq_ignore_ascii_case(section) {
            continue;
        }
        if let Some((k, v)) = t.split_once('=')
            && k.trim().eq_ignore_ascii_case(key)
        {
            return Some(v.split(';').next().unwrap_or_default().trim().to_owned());
        }
    }
    None
}

/// When `path` was last changed, or `None`.
pub fn modified(path: &std::path::Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// An environment variable as a path, when it is set.
pub fn env_dir(name: &str) -> Option<std::path::PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(std::path::PathBuf::from)
}

/// Opens a file, folder or web address with the program Windows has for it.
pub fn open(target: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("explorer.exe").arg(target).creation_flags(CREATE_NO_WINDOW).spawn();
    }
    #[cfg(not(windows))]
    let _ = target;
}

/// Opens a web address in the default browser (through Windows' URL handler, as a link the
/// user clicked would). Only `https://` addresses.
pub fn open_url(url: &str) {
    if !url.starts_with("https://") {
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("rundll32.exe").arg("url.dll,FileProtocolHandler").arg(url).creation_flags(CREATE_NO_WINDOW).spawn();
    }
}

/// A local time stamp for file names (`2026-12-13_21-05-09`), from the system clock (UTC; good
/// enough to tell backups apart and keep them in order).
pub fn stamp() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (days, rest) = (secs / 86_400, secs % 86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}_{:02}-{:02}-{:02}", rest / 3600, rest % 3600 / 60, rest % 60)
}

static EN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the hub speaks English (else Portuguese).
pub fn en() -> bool {
    EN.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_en(on: bool) {
    EN.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Whether Windows itself is in a language other than Portuguese: the hub's first language.
#[cfg(windows)]
pub fn system_is_english() -> bool {
    // LANG_PORTUGUESE is 0x16 in the low 10 bits of the language id.
    unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() & 0x3ff != 0x16 }
}

#[cfg(not(windows))]
pub fn system_is_english() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ini_value_is_read_from_its_section_only() {
        let ini = "[Menu]\r\nDxgi=true\r\n[Spoofing]\r\n; Dxgi=true\r\nDxgi = auto ; note\r\n";
        assert_eq!(ini_value(ini, "spoofing", "dxgi").as_deref(), Some("auto"));
        assert_eq!(ini_value(ini, "Inputs", "Dxgi"), None);
        let set = set_keys(ini, &[("Spoofing", "Dxgi", "false")]);
        assert_eq!(ini_value(&set, "Spoofing", "Dxgi").as_deref(), Some("false"));
        assert_eq!(ini_value(&set, "Menu", "Dxgi").as_deref(), Some("true"));
    }

    #[test]
    fn a_stamp_has_a_date_and_a_time() {
        let s = stamp();
        assert_eq!(s.len(), 19);
        assert!(s.starts_with("20"));
    }
}
