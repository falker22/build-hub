//! The hub's own settings, in `buildhub.ini` beside `BuildHub.exe`: the folder of each port, the
//! ports the user added by hand, whether the notice was accepted, and where the hub keeps its
//! downloads and save backups (`BuildHub-dados\`, beside it too). A `porthub.ini` (the name of
//! the first test versions) is read when there is no `buildhub.ini` yet.
//!
//! ```ini
//! [hub]
//! aviso=aceito
//! idioma=pt
//! [ports]
//! vodka=C:\Users\x\Desktop\vodka-win64
//! [custom]
//! Porto=C:\Users\x\Downloads\Porto-Portable-0.1.0-beta
//! ```

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config {
    /// A known port's id → its folder.
    pub ports: BTreeMap<String, PathBuf>,
    /// A port the user added → its folder.
    pub custom: BTreeMap<String, PathBuf>,
    /// Whether the person accepted the notice that the builds are other people's.
    pub accepted: bool,
    /// The language chosen: `Some(true)` English, `Some(false)` Portuguese, `None` as Windows.
    pub english: Option<bool>,
}

/// The hub's folder: `BuildHub.exe`'s.
pub fn home() -> PathBuf {
    std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_owned)).unwrap_or_else(|| PathBuf::from("."))
}

pub fn data_dir() -> PathBuf {
    home().join("BuildHub-dados")
}

pub fn parse(text: &str) -> Config {
    let mut c = Config::default();
    let mut section = String::new();
    for line in text.lines() {
        let t = line.trim();
        if let Some(s) = t.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = s.trim().to_ascii_lowercase();
        } else if let Some((k, v)) = t.split_once('=') {
            if section == "hub" && k.trim().eq_ignore_ascii_case("aviso") {
                c.accepted = v.trim().eq_ignore_ascii_case("aceito");
                continue;
            }
            if section == "hub" && k.trim().eq_ignore_ascii_case("idioma") {
                c.english = match v.trim().to_ascii_lowercase().as_str() {
                    "en" => Some(true),
                    "pt" => Some(false),
                    _ => None,
                };
                continue;
            }
            let (k, v) = (k.trim().to_owned(), PathBuf::from(v.trim()));
            if k.is_empty() || v.as_os_str().is_empty() {
                continue;
            }
            match section.as_str() {
                "ports" => {
                    c.ports.insert(k, v);
                }
                "custom" => {
                    c.custom.insert(k, v);
                }
                _ => {}
            }
        }
    }
    c
}

pub fn write(c: &Config) -> String {
    let mut out = format!("[hub]\r\naviso={}\r\n", if c.accepted { "aceito" } else { "pendente" });
    if let Some(en) = c.english {
        out.push_str(if en { "idioma=en\r\n" } else { "idioma=pt\r\n" });
    }
    out.push_str("[ports]\r\n");
    for (k, v) in &c.ports {
        out.push_str(&format!("{k}={}\r\n", v.display()));
    }
    out.push_str("[custom]\r\n");
    for (k, v) in &c.custom {
        out.push_str(&format!("{}={}\r\n", k.replace('=', "-"), v.display()));
    }
    out
}

pub fn load() -> Config {
    ["buildhub.ini", "porthub.ini"].iter().find_map(|n| std::fs::read_to_string(home().join(n)).ok()).map(|t| parse(&t)).unwrap_or_default()
}

pub fn save(c: &Config) -> std::io::Result<()> {
    std::fs::write(home().join("buildhub.ini"), write(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_read_back_as_written() {
        let mut c = Config::default();
        c.ports.insert("vodka".into(), PathBuf::from("C:\\Games\\vodka-win64"));
        c.custom.insert("Porto beta".into(), PathBuf::from("D:\\Porto"));
        assert_eq!(parse(&write(&c)), c);
        c.accepted = true;
        assert_eq!(parse(&write(&c)), c);
        c.english = Some(true);
        assert_eq!(parse(&write(&c)), c);
        c.english = Some(false);
        assert_eq!(parse(&write(&c)), c);
    }
}
