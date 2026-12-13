//! Checks of the PC that changed how the ports ran (December 2026, an RX 9070 XT with 32 GB):
//! a page file Windows managed at 5 GB gave stalls of 1-3 s, which a fixed 32 GB ended.

/// The RAM and the commit limit (RAM and page files), in GB.
pub fn memory_gb() -> (f64, f64) {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: a sized structure.
    if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 {
        return (0.0, 0.0);
    }
    let gb = |b: u64| b as f64 / f64::from(1u32 << 30);
    (gb(m.ullTotalPhys), gb(m.ullTotalPageFile))
}

/// As the Clancy launcher says it: under 56 GB of commit limit a long run is likely to stall;
/// the fixed page file to set (MB, initial and maximum alike) makes 64 GB with the RAM, 16 GB at
/// the least and 48 GB at the most.
pub fn page_file_advice(ram_gb: f64, limit_gb: f64) -> Option<u64> {
    if ram_gb <= 0.0 || limit_gb >= 56.0 {
        return None;
    }
    Some(((64.0 - ram_gb.round()).clamp(16.0, 48.0) as u64) * 1024)
}

/// Programs that weigh on a test when they run beside the game: (name shown, process names).
/// Only these can be closed from the hub; nothing of Windows or of the card's driver is here.
pub const HEAVY: [(&str, &[&str]); 16] = [
    ("Brave", &["brave.exe"]),
    ("Chrome", &["chrome.exe"]),
    ("Edge", &["msedge.exe"]),
    ("Firefox", &["firefox.exe"]),
    ("Opera", &["opera.exe"]),
    ("Opera GX", &["opera_gx.exe"]),
    ("OBS", &["obs64.exe"]),
    ("Discord", &["discord.exe"]),
    ("Spotify", &["spotify.exe"]),
    ("Steam", &["steam.exe", "steamwebhelper.exe"]),
    ("Epic Games", &["epicgameslauncher.exe", "epicwebhelper.exe"]),
    ("EA app", &["eadesktop.exe"]),
    ("Ubisoft Connect", &["upc.exe", "ubisoftconnect.exe"]),
    ("Battle.net", &["battle.net.exe"]),
    ("Microsoft Teams", &["ms-teams.exe", "teams.exe"]),
    ("WhatsApp", &["whatsapp.exe", "whatsapp.root.exe"]),
];

fn exes_of(label: &str) -> &'static [&'static str] {
    HEAVY.iter().find(|(l, _)| *l == label).map_or(&[][..], |(_, e)| e)
}

/// Closes a program of [`HEAVY`] by asking its windows to close (as clicking the X), so it can
/// save first; `force` ends it at once, for one that did not close. Only names of the list.
#[cfg(windows)]
pub fn close(label: &str, force: bool) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    for exe in exes_of(label) {
        let mut cmd = std::process::Command::new("taskkill.exe");
        if force {
            cmd.arg("/F");
        }
        cmd.args(["/T", "/IM", exe]).creation_flags(NO_WINDOW).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status()?;
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn close(_label: &str, _force: bool) -> std::io::Result<()> {
    Err(std::io::Error::other(tr!("só no Windows", "Windows only")))
}

/// Which of [`HEAVY`] are running now.
pub fn heavy_running() -> Vec<&'static str> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
    let mut found = Vec::new();
    // SAFETY: a snapshot of the processes, walked and closed here.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return found;
        }
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(snap, &mut e) != 0;
        while ok {
            let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            let name = String::from_utf16_lossy(&e.szExeFile[..len]);
            for (label, exes) in HEAVY {
                if exes.iter().any(|exe| name.eq_ignore_ascii_case(exe)) && !found.contains(&label) {
                    found.push(label);
                }
            }
            ok = Process32NextW(snap, &mut e) != 0;
        }
        CloseHandle(snap);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_programs_of_the_list_can_be_closed() {
        assert_eq!(exes_of("Steam"), ["steam.exe", "steamwebhelper.exe"]);
        assert!(exes_of("explorer").is_empty() && exes_of("Windows").is_empty());
        for (_, exes) in HEAVY {
            for exe in exes {
                assert!(exe.ends_with(".exe") && !["explorer.exe", "svchost.exe", "csrss.exe", "dwm.exe"].contains(exe));
            }
        }
    }

    #[test]
    fn the_page_file_advice_matches_the_launcher_s() {
        assert_eq!(page_file_advice(32.0, 37.8), Some(32768));
        assert_eq!(page_file_advice(32.0, 64.0), None);
        assert_eq!(page_file_advice(16.0, 20.0), Some(49152));
    }
}
