//! "Which port for this PC?": the card in the PC (from the registry, as the Clancy launcher
//! reads it) against what each port supports, then what the logs measured on this PC.
//!
//! What a port supports is what its own README says (December 2026): VODKA 0.7.0 and its forks
//! run on Radeon RX 6000 and newer (RDNA 2+); AURA AMD on RX 6000 and newer (tested on an
//! RX 7600), AURA on NVIDIA GTX 16; San AMD-Enhanced on RX 6000 and newer, FSR 4 on RX 9000; Whiskey's speed-ups are for NVIDIA RTX. Measured on an
//! RX 9070 XT: VODKA with neural rendering 29-30 fps (60 with frame generation), Whiskey about the
//! same, Sherex and Clancy lower.

use crate::logs::Run;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Card {
    /// Radeon RX 9000 (RDNA 4), RX 7000 (RDNA 3), RX 6000 (RDNA 2), RX 5000 (RDNA 1).
    Rdna4,
    Rdna3,
    Rdna2,
    Rdna1,
    /// RX 500/400 and Vega.
    AmdOld,
    /// Radeon graphics in the processor.
    AmdIntegrated,
    NvidiaRtx,
    NvidiaGtx16,
    /// GTX 10 (Pascal).
    NvidiaGtx10,
    NvidiaOld,
    IntelArc,
    IntelIntegrated,
    Unknown,
}

/// The cards the filter offers, in its list.
pub const CHOICES: [(Card, &str); 12] = [
    (Card::Rdna4, "AMD RX 9000 (RX 9060, 9070…)"),
    (Card::Rdna3, "AMD RX 7000 (RX 7600, 7800, 7900…)"),
    (Card::Rdna2, "AMD RX 6000 (RX 6600, 6700, 6800…)"),
    (Card::Rdna1, "AMD RX 5000 (RX 5500, 5600, 5700)"),
    (Card::AmdOld, "AMD RX 580 / 570 / Vega e mais antigas"),
    (Card::AmdIntegrated, "AMD vídeo integrado (Ryzen)"),
    (Card::NvidiaRtx, "NVIDIA RTX (20, 30, 40, 50)"),
    (Card::NvidiaGtx16, "NVIDIA GTX 16 (1650, 1660)"),
    (Card::NvidiaGtx10, "NVIDIA GTX 10 (1050, 1060, 1070, 1080)"),
    (Card::NvidiaOld, "NVIDIA mais antiga que a GTX 10"),
    (Card::IntelArc, "Intel Arc"),
    (Card::IntelIntegrated, "Intel vídeo integrado"),
];

impl Card {
    pub fn label(self) -> &'static str {
        CHOICES.iter().find(|(c, _)| *c == self).map_or("placa não identificada", |(_, l)| l)
    }

    /// The make whose builds the first page lists for this card.
    pub fn brand(self) -> Option<crate::ports::Gpu> {
        use crate::ports::Gpu;
        match self {
            Card::Rdna4 | Card::Rdna3 | Card::Rdna2 | Card::Rdna1 | Card::AmdOld | Card::AmdIntegrated => Some(Gpu::Amd),
            Card::NvidiaRtx | Card::NvidiaGtx16 | Card::NvidiaGtx10 | Card::NvidiaOld => Some(Gpu::Nvidia),
            _ => None,
        }
    }
}

pub fn classify(name: &str) -> Card {
    let n = name.to_ascii_uppercase();
    let rx = |p: &str| n.contains(&format!("RX {p}")) || n.contains(&format!("RX{p}"));
    if n.contains("NVIDIA") || n.contains("GEFORCE") {
        if n.contains("RTX") {
            Card::NvidiaRtx
        } else if n.contains("GTX 16") || n.contains("GTX16") {
            Card::NvidiaGtx16
        } else if n.contains("GTX 10") || n.contains("GTX10") {
            Card::NvidiaGtx10
        } else {
            Card::NvidiaOld
        }
    } else if n.contains("RADEON") || n.contains("AMD") {
        if rx("9") {
            Card::Rdna4
        } else if rx("7") && !n.contains("RX 7 ") {
            Card::Rdna3
        } else if rx("6") {
            Card::Rdna2
        } else if rx("5") && (rx("55") || rx("56") || rx("57")) {
            Card::Rdna1
        } else if rx("5") || rx("4") || n.contains("VEGA") || n.contains("R9") || n.contains("R7") {
            if n.contains("RX ") || n.contains("RX5") || n.contains("RX4") || n.contains("R9") || n.contains("R7") { Card::AmdOld } else { Card::AmdIntegrated }
        } else {
            Card::AmdIntegrated
        }
    } else if n.contains("INTEL") {
        if n.contains("ARC") { Card::IntelArc } else { Card::IntelIntegrated }
    } else {
        Card::Unknown
    }
}

type Picks = Vec<(&'static str, &'static str)>;

/// The builds to try on `card` with `vram_gb` of video memory and `ram_gb` of RAM, best first,
/// with why; and notes on the PC. The names are those of [`crate::ports::PORTS`].
pub fn for_card(card: Card, vram_gb: f64, ram_gb: f64) -> (Picks, Vec<String>) {
    let mut notes = Vec::new();
    let small = vram_gb > 0.0 && vram_gb < 8.5;
    let mut ports: Picks = match card {
        Card::Rdna4 | Card::Rdna3 => {
            let mut v = vec![
                ("VODKA", "melhor resultado medido numa RX 9070 XT: 30 fps firmes, 60 com geração de quadros, com renderização neural"),
                ("Whiskey", "baseado na VODKA 0.7.0; rendeu igual numa AMD"),
                ("vodka-rdna", "VODKA adaptada para Radeon"),
                ("Darp", "LarpCity AMD focado em FSR 4"),
                ("ROCKSTCHE", "em português, para RX 6000 a 9000"),
                ("Sherex AMD", "feito para AMD; rendeu um pouco menos"),
                ("San AMD-Enhanced", "feito para AMD primeiro, com FSR 4 nativo"),
                ("LarpCity (AMD)", "o projeto principal, canal AMD"),
                ("Clancy", "o único com Ray Reconstruction numa AMD (pesado)"),
            ];
            if card == Card::Rdna3 {
                v.insert(2, ("ReVictory-RDNA", "ajustado para a RX 7000"));
            }
            v
        }
        Card::Rdna2 => vec![
            ("VODKA", "suporte a RX 6000 desde a 0.7.0"),
            ("Sherex AMD", "feito e testado numa RX 6600"),
            ("San AMD-Enhanced", "feito para AMD primeiro, com modos para placas de 8 GB"),
            ("vodka-rdna", "VODKA adaptada para Radeon"),
            ("ROCKSTCHE", "em português, para RX 6000 a 9000"),
            ("LarpCity (AMD)", "o projeto principal, canal AMD"),
            ("AURA AMD", "para PCs fracos: segura 20 fps estáveis (experimental)"),
        ],
        Card::Rdna1 => vec![
            ("LumeGX-RDNA1", "feito para a RX 5700 XT"),
            ("larp-nomesh-patch", "para placas sem mesh shaders, como a RX 5000"),
        ],
        Card::AmdOld => {
            notes.push("RX 580, RX 570 e Vega: nenhuma build desta lista roda nelas (as que tentam ainda não publicaram versão).".to_owned());
            vec![]
        }
        Card::AmdIntegrated => {
            notes.push("Vídeo integrado AMD: espere pouco FPS. Se for tentar, use o perfil Series S.".to_owned());
            vec![("AURA AMD", "o mais leve, se o vídeo integrado for RDNA 2 ou mais novo (Ryzen 6000 em diante)"), ("MiniXS", "a que menos usa memória")]
        }
        Card::NvidiaRtx => {
            let mut v = vec![
                ("Whiskey", "otimizado para NVIDIA RTX"),
                ("VODKA", "o projeto de base, com DLSS"),
                ("Tequila", "fork da VODKA para RTX, com foco na imagem"),
                ("sixmoon", "feito só para RTX"),
                ("LarpCity (NVIDIA)", "o projeto principal, canal estável"),
                ("Clancy", "DLSS, Ray Reconstruction e geração de quadros"),
                ("LarpCeption", "fork do larp com ganhos de desempenho"),
                ("funk-larp", "fork pessoal do larp"),
            ];
            if !small {
                v.insert(3, ("Tahiti", "para RTX com 8 GB ou mais"));
            }
            v
        }
        Card::NvidiaGtx16 => vec![
            ("AURA (NVIDIA GTX 16)", "feito para GTX 16: 20 fps estáveis, ray tracing por software"),
            ("MiniXS", "a que menos usa memória"),
        ],
        Card::NvidiaGtx10 => vec![
            ("pascal-gtx10", "feito para GTX 10"),
            ("larp-nomesh-patch", "para placas sem mesh shaders, como a GTX 10"),
        ],
        Card::NvidiaOld => {
            notes.push("NVIDIA anterior à GTX 10: nenhuma build desta lista diz suportar.".to_owned());
            vec![]
        }
        Card::IntelArc => {
            notes.push("Intel Arc: nenhuma build foi testada. O Clancy tem geração de quadros XeSS 3× e 4× nas placas Intel.".to_owned());
            vec![("Clancy", "o único com recursos próprios para Intel Arc")]
        }
        Card::IntelIntegrated => {
            notes.push("Vídeo integrado Intel: as builds não rodam de forma jogável.".to_owned());
            vec![]
        }
        Card::Unknown => vec![],
    };
    // Little video memory: the builds made for it first.
    if small {
        let light: Picks = match card {
            Card::Rdna2 | Card::Rdna3 | Card::Rdna4 => vec![
                ("port-gellhorn", "ajustado numa RX 7600 de 8 GB com 16 GB de RAM"),
                ("Nextena", "para AMD com 8 GB de vídeo e 16 GB de RAM"),
                ("AURA AMD", "para PCs fracos: segura 20 fps estáveis"),
                ("MiniXS", "a que menos usa memória de vídeo e RAM"),
            ],
            Card::NvidiaRtx => vec![
                ("LNX-xsp", "para NVIDIA com 8 GB"),
                ("MiniXS", "a que menos usa memória de vídeo e RAM"),
                ("VIctory-NVIDIA-Lite", "versão leve para NVIDIA"),
            ],
            _ => vec![],
        };
        for (i, pick) in light.into_iter().enumerate() {
            ports.retain(|(n, _)| *n != pick.0);
            ports.insert(i, pick);
        }
        notes.push(format!("{vram_gb:.0} GB de memória de vídeo: use o perfil Series S e texturas mais baixas; a renderização neural não cabe."));
    }
    if ram_gb > 0.0 && ram_gb < 24.0 {
        notes.push(format!(
            "{ram_gb:.0} GB de RAM: aumente o arquivo de paginação (página PC), feche o navegador antes de jogar e prefira as builds de PC fraco."
        ));
    }
    if matches!(card, Card::Rdna2) {
        notes.push("Renderização neural (NeuralHub) em RX 6000: ainda em teste pelo autor.".to_owned());
    }
    (ports, notes)
}

/// The run that went best on this PC: the highest average among runs of 3 minutes or more in
/// the world, where the game saw the real card (not AMDNR's NVIDIA disguise on an AMD card).
pub fn best_measured(runs: &[(String, Option<std::path::PathBuf>, Run)], amd_pc: bool) -> Option<(&str, f64)> {
    runs.iter()
        .filter(|(_, _, r)| r.minutes() >= 3.0 && !(amd_pc && r.sees_nvidia()))
        .filter_map(|(n, _, r)| r.average().map(|a| (n.as_str(), a)))
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

// ---------------------------------------------------------------------------------------------
// The cards in the PC, from the registry (the Clancy launcher's `system::adapters`).

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn reg_text(key: &str, name: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_MULTI_SZ, RRF_RT_REG_SZ, RegGetValueW};
    let (k, n) = (wide(key), wide(name));
    let mut buf = vec![0u16; 8192];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: terminated names; a buffer of `size` bytes.
    let ok = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, k.as_ptr(), n.as_ptr(), RRF_RT_REG_SZ | RRF_RT_REG_MULTI_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut size)
    } == 0;
    ok.then(|| String::from_utf16_lossy(&buf[..(size as usize / 2).saturating_sub(1)]))
}

fn reg_u64(key: &str, name: &str) -> Option<u64> {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_ANY, RegGetValueW};
    let (k, n) = (wide(key), wide(name));
    let mut buf = [0u8; 8];
    let mut size = 8u32;
    // SAFETY: terminated names; eight bytes.
    let ok = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, k.as_ptr(), n.as_ptr(), RRF_RT_ANY, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut size) } == 0;
    ok.then(|| match size {
        4 => u64::from(u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]])),
        8 => u64::from_le_bytes(buf),
        _ => 0,
    })
}

const DISPLAY_CLASS: &str = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";

/// The display adapters: (name, memory in GB), the one with the most memory first (a PC with
/// a card and graphics in the processor plays on the card).
pub fn cards() -> Vec<(String, f64)> {
    let mut out: Vec<(String, f64)> = (0..32)
        .filter_map(|i| {
            let key = format!(r"{DISPLAY_CLASS}\{i:04}");
            let name = reg_text(&key, "DriverDesc")?;
            let mem = reg_u64(&key, "HardwareInformation.qwMemorySize").or_else(|| reg_u64(&key, "HardwareInformation.MemorySize")).unwrap_or(0);
            Some((name, mem as f64 / f64::from(1u32 << 30)))
        })
        .filter(|(n, _)| !n.to_ascii_uppercase().contains("BASIC") && !n.to_ascii_uppercase().contains("VIRTUAL"))
        .collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_are_told_apart() {
        assert_eq!(classify("AMD Radeon RX 9070 XT"), Card::Rdna4);
        assert_eq!(classify("AMD Radeon RX 7600"), Card::Rdna3);
        assert_eq!(classify("AMD Radeon RX 6600"), Card::Rdna2);
        assert_eq!(classify("Radeon RX 580 Series"), Card::AmdOld);
        assert_eq!(classify("AMD Radeon RX 5700 XT"), Card::Rdna1);
        assert_eq!(classify("AMD Radeon(TM) Graphics"), Card::AmdIntegrated);
        assert_eq!(classify("NVIDIA GeForce GTX 1660"), Card::NvidiaGtx16);
        assert_eq!(classify("NVIDIA GeForce RTX 4080"), Card::NvidiaRtx);
        assert_eq!(classify("NVIDIA GeForce GTX 1060 6GB"), Card::NvidiaGtx10);
        assert_eq!(classify("NVIDIA GeForce GTX 970"), Card::NvidiaOld);
        assert_eq!(classify("Intel(R) Arc(TM) A770 Graphics"), Card::IntelArc);
        assert_eq!(classify("Intel(R) UHD Graphics 630"), Card::IntelIntegrated);
    }

    #[test]
    fn every_suggested_build_is_one_the_hub_knows() {
        for (card, _) in CHOICES {
            for vram in [4.0, 8.0, 16.0] {
                let (picks, _) = for_card(card, vram, 16.0);
                for (name, _) in &picks {
                    assert!(crate::ports::PORTS.iter().any(|p| p.name == *name), "{card:?}: {name}");
                }
                let mut names: Vec<_> = picks.iter().map(|p| p.0).collect();
                names.sort_unstable();
                names.dedup();
                assert_eq!(names.len(), picks.len(), "{card:?} lists a build twice");
            }
        }
        let (small, notes) = for_card(Card::Rdna3, 8.0, 16.0);
        assert_eq!(small[0].0, "port-gellhorn");
        assert!(notes.iter().any(|n| n.contains("RAM")));
        assert_eq!(for_card(Card::Rdna4, 16.0, 32.0).0[0].0, "VODKA");
    }

    #[test]
    fn the_best_run_ignores_short_and_disguised_ones() {
        let run = |card: &str, fps: f64, n: usize| Run { card: Some(card.into()), samples: vec![fps; n], hitches: vec![] };
        let runs = vec![
            ("Sherex".to_owned(), None, run("NVIDIA GeForce RTX 5090", 40.0, 100)),
            ("VODKA".to_owned(), None, run("AMD Radeon RX 9070 XT", 29.2, 100)),
            ("Whiskey".to_owned(), None, run("AMD Radeon RX 9070 XT", 35.0, 10)),
        ];
        let (port, fps) = best_measured(&runs, true).unwrap();
        assert_eq!(port, "VODKA");
        assert!((fps - 29.2).abs() < 1e-6);
    }
}
