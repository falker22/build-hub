//! Neural rendering on AMD cards: what it takes and what the hub can get for it.
//!
//! - AMDNR, beside the game program ([`crate::amdnr`]), with `Dxgi = false`: with the card
//!   spoofed as NVIDIA's, VODKA and its forks take NVIDIA's paths and their replacement shaders
//!   hang an AMD card (seen December 2026, VODKA 0.7.0 and Whiskey 0.1.1 on an RX 9070 XT).
//! - Daniel Blanco's NeuralHub, whose runtime (Daniel 0.9) AMDNR loads. Its installer
//!   (`NeuralHub_v<x>_setup.exe`) is published at <https://github.com/danielblnc/DLSS-NR-on-AMD>;
//!   the hub downloads it only with a SHA-256 GitHub lists for it, and leaves running it to the
//!   user.
//! - NVIDIA's `nvngx_dlssnr.dll` (310.8.0.0 or later), which NeuralHub imports. Nobody may
//!   redistribute it, and copies from DLL sites have been tampered with (December 2026: one
//!   with a broken signature). The hub downloads none: it checks a file the user picks
//!   (NVIDIA's Authenticode signature, valid, and its version) before the user imports it.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};

use crate::amdnr::{Json, parse_json};
use crate::util::{Progress, env_dir};

pub const NEURALHUB_REPO: &str = "danielblnc/DLSS-NR-on-AMD";
pub const NEURALHUB_PAGE: &str = "https://github.com/danielblnc/DLSS-NR-on-AMD/releases/latest";

/// NVIDIA's other DLSS DLLs, which NeuralHub can also import (optional), at TechPowerUp.
pub const OPTIONAL_DLLS: [(&str, &str, &str); 3] = [
    ("nvngx_dlss.dll", "DLSS (upscaling)", "https://www.techpowerup.com/download/nvidia-dlss-dll/"),
    ("nvngx_dlssd.dll", "DLSS Ray Reconstruction", "https://www.techpowerup.com/download/nvidia-dlss-3-ray-reconstruction-dll/"),
    ("nvngx_dlssg.dll", "DLSS Frame Generation", "https://www.techpowerup.com/download/nvidia-dlss-3-frame-generation-dll/"),
];

/// Where NeuralHub is installed, if the hub finds it: a `NeuralHub` folder under
/// `%LOCALAPPDATA%`, `%APPDATA%`, `%LOCALAPPDATA%\Programs` or Program Files.
pub fn neuralhub_dir() -> Option<PathBuf> {
    let mut places = Vec::new();
    if let Some(l) = env_dir("LOCALAPPDATA") {
        places.push(l.join("NeuralHub"));
        places.push(l.join("Programs").join("NeuralHub"));
    }
    if let Some(a) = env_dir("APPDATA") {
        places.push(a.join("NeuralHub"));
    }
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(p) = env_dir(var) {
            places.push(p.join("NeuralHub"));
        }
    }
    places.into_iter().find(|p| p.is_dir())
}

/// The runtime versions NeuralHub holds (`runtime\v0.9.0` → `v0.9.0`).
pub fn runtimes(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir.join("runtime"))
        .map(|d| d.flatten().filter(|e| e.path().is_dir()).filter_map(|e| e.file_name().to_str().map(str::to_owned)).collect())
        .unwrap_or_default();
    out.sort();
    out
}

/// A version string from a DLL's version resource (`FileVersion`, UTF-16 as Windows keeps it).
pub fn file_version(bytes: &[u8]) -> Option<String> {
    let key: Vec<u8> = "FileVersion\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let at = bytes.windows(key.len()).position(|w| w == key.as_slice())? + key.len();
    // The value starts on the next 32-bit boundary.
    let mut i = at + (4 - at % 4) % 4;
    let mut units = Vec::new();
    while i + 1 < bytes.len() && units.len() < 40 {
        let u = u16::from_le_bytes([bytes[i], bytes[i + 1]]);
        if u == 0 {
            break;
        }
        units.push(u);
        i += 2;
    }
    let v = String::from_utf16(&units).ok()?.replace(", ", ".").replace(',', ".");
    let v = v.split_whitespace().next()?.to_owned();
    v.chars().next().is_some_and(|c| c.is_ascii_digit()).then_some(v)
}

/// Whether a version (`310.9.16.0`) is 310.8 or later.
pub fn new_enough(version: &str) -> bool {
    let mut parts = version.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    let (major, minor) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
    (major, minor) >= (310, 8)
}

/// What the hub found in a `nvngx_dlssnr.dll` the user picked.
pub struct Checked {
    pub signer: String,
    pub version: String,
    pub sha: String,
}

/// Checks a `nvngx_dlssnr.dll`: a valid Authenticode signature by NVIDIA, and version 310.8 or
/// later. An error says what is wrong; the file is not touched.
pub fn check_dlssnr(path: &Path) -> Result<Checked> {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    ensure!(name.eq_ignore_ascii_case("nvngx_dlssnr.dll"), "{}", trf!("o arquivo se chama {name}, e não nvngx_dlssnr.dll", "the file is named {name}, not nvngx_dlssnr.dll"));
    let signer = clancy_net::signer(path).map_err(|_| anyhow::anyhow!("{}", trf!("a assinatura digital é inválida ou está faltando: o arquivo foi alterado ou não é da NVIDIA. Não use este arquivo", "the digital signature is invalid or missing: the file was altered or is not NVIDIA's. Do not use this file")))?;
    if !signer.contains("O=NVIDIA Corporation") {
        bail!("{}", trf!("o arquivo está assinado por outra empresa ({signer}), e não pela NVIDIA. Não use este arquivo", "the file is signed by another company ({signer}), not by NVIDIA. Do not use this file"));
    }
    let bytes = std::fs::read(path).with_context(|| trf!("lendo {}", "reading {}", path.display()))?;
    let version = file_version(&bytes).unwrap_or_else(|| "?".to_owned());
    ensure!(version == "?" || new_enough(&version), "{}", trf!("versão {version}: a renderização neural precisa da 310.8.0.0 ou mais nova", "version {version}: neural rendering needs 310.8.0.0 or newer"));
    let sha = clancy_net::sha256_file(path)?;
    Ok(Checked { signer, version, sha })
}

/// NeuralHub's installer in its newest release: name, address, size and SHA-256 (GitHub's
/// `digest`), or an error when the release lists no SHA-256 for it.
pub fn neuralhub_installer() -> Result<(String, String, u64, String)> {
    let url = format!("https://api.github.com/repos/{NEURALHUB_REPO}/releases?per_page=10");
    let text = clancy_net::text(&url).context(tr!("perguntando ao GitHub pelas versões do NeuralHub", "asking GitHub for NeuralHub's versions"))?;
    let json = parse_json(&text).context(tr!("resposta do GitHub ilegível", "unreadable answer from GitHub"))?;
    let stable = |r: &&Json| !r.get("draft").is_some_and(Json::truth) && !r.get("prerelease").is_some_and(Json::truth);
    for rel in json.arr().iter().filter(stable) {
        for a in rel.get("assets").map_or(&[][..], Json::arr) {
            let name = a.get("name").and_then(Json::str).unwrap_or_default();
            let lower = name.to_ascii_lowercase();
            if !(lower.starts_with("neuralhub_") && lower.ends_with("_setup.exe")) {
                continue;
            }
            let sha = a.get("digest").and_then(Json::str).and_then(|d| d.strip_prefix("sha256:")).filter(|h| h.len() == 64).map(str::to_ascii_uppercase);
            let Some(sha) = sha else { bail!("{}", trf!("o GitHub não lista um SHA-256 para {name}: baixe pela página oficial", "GitHub lists no SHA-256 for {name}: download it from the official page")) };
            let size = match a.get("size") {
                Some(Json::Num(n)) => *n as u64,
                _ => 0,
            };
            let url = a.get("browser_download_url").and_then(Json::str).unwrap_or_default().to_owned();
            return Ok((name.to_owned(), url, size, sha));
        }
    }
    bail!("{}", trf!("nenhuma versão do NeuralHub com o instalador NeuralHub_v…_setup.exe", "no NeuralHub version with the NeuralHub_v…_setup.exe installer"))
}

/// Downloads NeuralHub's installer into `dir` and checks it; its path.
pub fn fetch_neuralhub(dir: &Path, progress: &Progress) -> Result<PathBuf> {
    let say = |s: String| {
        if let Ok(mut p) = progress.lock() {
            *p = s;
        }
    };
    let (name, url, size, sha) = neuralhub_installer()?;
    std::fs::create_dir_all(dir)?;
    let out = dir.join(&name);
    clancy_net::download(&url, &out, |done, total| say(trf!("Baixando {name}: {} de {} MB", "Downloading {name}: {} of {} MB", done >> 20, total.unwrap_or(size).max(1) >> 20)))?;
    let got = clancy_net::sha256_file(&out)?;
    if !got.eq_ignore_ascii_case(&sha) {
        let _ = std::fs::remove_file(&out);
        bail!("{}", trf!("{name}: SHA-256 diferente do publicado; o arquivo foi apagado", "{name}: SHA-256 differs from the published one; the file was deleted"));
    }
    say(trf!("{name} baixado e conferido (SHA-256)", "{name} downloaded and checked (SHA-256)"));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_resource_is_read() {
        let mut bytes = b"junk".to_vec();
        bytes.extend("FileVersion\0".encode_utf16().flat_map(u16::to_le_bytes));
        while !bytes.len().is_multiple_of(4) {
            bytes.push(0);
        }
        bytes.extend("310.9.16.0\0".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(file_version(&bytes).as_deref(), Some("310.9.16.0"));
        assert!(new_enough("310.9.16.0") && new_enough("311.0") && !new_enough("310.4.0.0"));
    }
}
