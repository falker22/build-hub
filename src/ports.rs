//! The ports the hub knows: where each publishes its releases, what its programs are called, and
//! where it keeps its logs and saves. Taken from each project's own source (December 2026):
//!
//! | Port | Release asset | Launcher | Game | Data and logs (when not portable) |
//! |---|---|---|---|---|
//! | Clancy | `Clancy-<v>.zip` + `.sha256` | `Clancy Launcher.exe` | `bin\clancy.exe` | its own folder |
//! | VODKA | `vodka-win64.zip` + `SHA256SUMS.txt` | `vodka-launcher.exe` | `vodka.exe` | `%APPDATA%\app.skuza.vodka` |
//! | Whiskey | `whiskey-win64.zip` + `SHA256SUMS.txt` | `whiskey-launcher.exe` | `whiskey.exe` | `%APPDATA%\app.whiskey.launcher` |
//! | Sherex AMD | `Sherex-AMD-<v>-win64.zip` + `SHA256SUMS.txt` | `sherex-launcher.exe` | `vodka.exe` | `%LOCALAPPDATA%\sherex-amd` |
//!
//! VODKA and its forks keep their data beside the launcher when the folder is portable (a
//! `launcher-config.json` or `vodka-portable.txt` there); the hub looks in both places.

use std::path::{Path, PathBuf};

use crate::util::env_dir;

/// The cards a build is made for: the first page lists the builds of the card picked there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gpu {
    Amd,
    Nvidia,
    /// Both: listed under AMD and under NVIDIA.
    Both,
}

impl Gpu {
    /// Whether a build for `self` is listed when `brand` is picked.
    pub fn listed_for(self, brand: Gpu) -> bool {
        self == Gpu::Both || self == brand
    }
}

#[derive(Debug)]
pub struct Port {
    pub id: &'static str,
    pub name: &'static str,
    /// `owner/name` on GitHub.
    pub repo: &'static str,
    pub gpu: Gpu,
    /// Whether a pre-release counts as a version (a build that publishes only test versions,
    /// or LarpCity's AMD channel).
    pub pre: bool,
    /// Whether a release asset's name is this port's Windows package.
    pub asset: fn(&str) -> bool,
    /// Whether a release's tag is this port's (one repository can publish two ports).
    pub tag: fn(&str) -> bool,
    /// Its own launcher (or the script that starts it); the first found is opened.
    pub launchers: &'static [&'static str],
    /// The game program, beside which AMDNR's `dxgi.dll` goes.
    pub games: &'static [&'static str],
    /// Folder names under `%APPDATA%` and `%LOCALAPPDATA%` where it keeps data and logs.
    pub app_dirs: &'static [&'static str],
    /// What the hub says about the build: the cards it is for, what it is good at.
    pub notes: [&'static str; 2],
}

impl Port {
    /// What the hub says about it, in the language chosen.
    pub fn note(&self) -> &'static str {
        self.notes[usize::from(crate::util::en())]
    }
}

fn lower(name: &str) -> String {
    name.to_ascii_lowercase()
}

fn clancy_asset(name: &str) -> bool {
    let lower = lower(name);
    lower.strip_prefix("clancy-").and_then(|r| r.strip_suffix(".zip")).is_some_and(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_digit() || c == '.'))
}

fn vodka_asset(name: &str) -> bool {
    name.eq_ignore_ascii_case("vodka-win64.zip")
}

fn whiskey_asset(name: &str) -> bool {
    name.eq_ignore_ascii_case("whiskey-win64.zip")
}

fn sherex_asset(name: &str) -> bool {
    let lower = lower(name);
    lower.starts_with("sherex-amd-") && lower.ends_with("-win64.zip")
}

fn san_asset(name: &str) -> bool {
    let lower = lower(name);
    lower.starts_with("san-amd-enhanced-") && lower.ends_with("-portable.zip")
}

fn aura_asset(name: &str) -> bool {
    let lower = lower(name);
    lower.starts_with("aura") && lower.ends_with(".zip") && !lower.contains("source")
}

/// A complete Windows package of a build whose exact file name the hub does not know: a zip
/// that is not for Linux, not the source, not an update over an older folder, not symbols.
fn windows_zip(name: &str) -> bool {
    let lower = lower(name);
    lower.ends_with(".zip")
        && !["linux", "proton", "source", "src", "update", "symbol", "pdb", "debug", "sdk", "runtime", "macos", "steamdeck"]
            .iter()
            .any(|w| lower.contains(w))
}

fn starts_and_zip(name: &str, prefix: &str) -> bool {
    windows_zip(name) && lower(name).starts_with(prefix)
}

fn larp_amd_asset(name: &str) -> bool {
    windows_zip(name) && lower(name).contains("windows-amd-full")
}

fn larp_nvidia_asset(name: &str) -> bool {
    windows_zip(name) && lower(name).contains("windows-nvidia-full")
}

/// LarpCity's layout (`larp-<v>-windows-<card>-FULL.zip`) when a fork kept it, else any
/// Windows zip that is not for the other card.
fn larp_fork_amd(name: &str) -> bool {
    windows_zip(name) && !lower(name).contains("nvidia")
}

fn larp_fork_nvidia(name: &str) -> bool {
    windows_zip(name) && !lower(name).contains("-amd")
}

fn vodka_rdna_asset(name: &str) -> bool {
    name.eq_ignore_ascii_case("vodka-rdna-win64.zip") || name.eq_ignore_ascii_case("vodka-win64.zip")
}

fn darp_asset(name: &str) -> bool {
    starts_and_zip(name, "darp-") && lower(name).ends_with("-windows-x64.zip")
}

fn tequila_asset(name: &str) -> bool {
    name.eq_ignore_ascii_case("tequila-win64.zip")
}

fn tahiti_asset(name: &str) -> bool {
    name.eq_ignore_ascii_case("tahiti-win64.zip")
}

fn sixmoon_asset(name: &str) -> bool {
    starts_and_zip(name, "sixmoon-") && lower(name).ends_with("-windows.zip") && !lower(name).contains("log")
}

fn funk_asset(name: &str) -> bool {
    starts_and_zip(name, "funk-larp-") && lower(name).ends_with("-win64.zip")
}

fn nomesh_asset(name: &str) -> bool {
    (starts_and_zip(name, "vodka-nomesh-") || starts_and_zip(name, "larp-nomesh-")) && lower(name).ends_with("-win64.zip") && !lower(name).contains("test")
}

fn nextena_asset(name: &str) -> bool {
    starts_and_zip(name, "nextena-") && lower(name).ends_with("-core-windows-x64.zip")
}

fn linko_asset(name: &str) -> bool {
    starts_and_zip(name, "linkoarts")
}

fn any_tag(_: &str) -> bool {
    true
}

fn amd_tag(tag: &str) -> bool {
    lower(tag).ends_with("-amd")
}

fn not_amd_tag(tag: &str) -> bool {
    !amd_tag(tag)
}

fn not_nvidia_tag(tag: &str) -> bool {
    !lower(tag).contains("nvidia")
}

const LARP_GAMES: &[&str] = &["larp.exe", "victory.exe"];

macro_rules! port {
    ($id:literal, $name:literal, $repo:literal, $gpu:ident, $pre:literal, $asset:ident, $tag:ident, [$($l:literal),*], $games:expr, [$($a:literal),*], $note:literal, $note_en:literal) => {
        Port { id: $id, name: $name, repo: $repo, gpu: Gpu::$gpu, pre: $pre, asset: $asset, tag: $tag, launchers: &[$($l),*], games: $games, app_dirs: &[$($a),*], notes: [$note, $note_en] }
    };
}

/// The builds the hub knows. Every one publishes its source under the GPL on GitHub, ships no
/// program without that source, and points to no download outside its GitHub releases (checked
/// December 2026). File names of the newer ones come from their own scripts and READMEs; when a
/// release has no file the hub recognises, it says so instead of guessing.
pub const PORTS: [Port; 28] = [
    port!("vodka", "VODKA", "skuza-oss/vodka", Both, false, vodka_asset, any_tag, ["vodka-launcher.exe"], &["vodka.exe"], ["app.skuza.vodka"],
        "NVIDIA e AMD (AMD experimental desde a 0.7.0). O melhor resultado medido numa RX 9070 XT.", "NVIDIA and AMD (AMD experimental since 0.7.0). The best result measured on an RX 9070 XT."),
    port!("whiskey", "Whiskey", "nerofrizzy/Whiskey", Both, false, whiskey_asset, any_tag, ["whiskey-launcher.exe"], &["whiskey.exe", "vodka.exe"], ["app.whiskey.launcher"],
        "Baseado na VODKA 0.7.0: otimizado para NVIDIA RTX, roda também em AMD.", "Based on VODKA 0.7.0: optimized for NVIDIA RTX, also runs on AMD."),
    port!("clancy", "Clancy", "ka1qux/clancy-larp", Both, false, clancy_asset, any_tag, ["Clancy Launcher.exe"], &["clancy.exe"], [],
        "Roda em AMD, NVIDIA e Intel Arc. DLSS, Ray Reconstruction e geração de quadros.", "Runs on AMD, NVIDIA and Intel Arc. DLSS, Ray Reconstruction and frame generation."),
    port!("minixs", "MiniXS", "Androtim/MiniXS", Both, true, windows_zip, any_tag, ["MiniXS.exe"], &["MiniXS.exe", "larp.exe"], [],
        "NVIDIA e AMD, a que menos usa memória de vídeo e RAM. Só publica versões de teste.", "NVIDIA and AMD, the one that uses the least video memory and RAM. Only publishes test versions."),
    port!("linkoarts", "LinkoArts", "linkoovosh/LinkoArts-build", Both, false, linko_asset, any_tag, ["LinkoArts-Launcher.exe"], LARP_GAMES, [],
        "LarpCity com correções para AMD e launcher próprio (em russo).", "LarpCity with AMD fixes and its own launcher (in Russian)."),
    port!("nomesh", "larp-nomesh-patch", "cgz12345/larp-nomesh-patch", Both, false, nomesh_asset, any_tag, ["vodka-launcher.exe", "Play-LARP-NoMesh.cmd"], &["vodka.exe", "larp.exe"], [],
        "PC fraco: GTX 10 (Pascal) e RX 5000 (RDNA 1), placas sem mesh shaders. Base VODKA 0.7.0.", "Weak PC: GTX 10 (Pascal) and RX 5000 (RDNA 1), cards without mesh shaders. Based on VODKA 0.7.0."),
    port!("larpcity-amd", "LarpCity (AMD)", "larpcity/larp", Amd, true, larp_amd_asset, amd_tag, ["series-x.cmd"], LARP_GAMES, [],
        "O projeto principal, canal AMD (versões de teste com as correções para Radeon). Rode o configure.cmd uma vez.", "The main project, AMD channel (test versions with the Radeon fixes). Run configure.cmd once."),
    port!("sherex", "Sherex AMD", "lyrio4148-code/Sherex-AMD", Amd, false, sherex_asset, any_tag, ["sherex-launcher.exe"], &["vodka.exe"], ["sherex-amd", "app.sherex.amd"],
        "Feito para AMD (testado numa RX 6600).", "Made for AMD (tested on an RX 6600)."),
    port!("san", "San AMD-Enhanced", "san7712/San-AMD-Enhanced", Amd, false, san_asset, any_tag, ["SanLauncher.exe"], &["larp.exe"], [],
        "Feito para AMD (RX 6000 em diante; FSR 4 nativo na RX 9000).", "Made for AMD (RX 6000 onwards; native FSR 4 on the RX 9000)."),
    port!("vodka-rdna", "vodka-rdna", "VGLALALA/vodka-rdna", Amd, false, vodka_rdna_asset, any_tag, ["vodka-launcher.exe"], &["vodka.exe"], ["app.vglalala.vodka-rdna"],
        "VODKA adaptada para Radeon (RX 6000 em diante).", "VODKA adapted for Radeon (RX 6000 onwards)."),
    port!("revictory", "ReVictory-RDNA", "VGLALALA/ReVictory-RDNA", Amd, false, larp_fork_amd, any_tag, ["ReVictory-RDNA3.exe"], LARP_GAMES, [],
        "Ajustado para AMD RX 7000 (RDNA 3).", "Tuned for AMD RX 7000 (RDNA 3)."),
    port!("darp", "Darp", "Zackpaul15/Darp", Amd, false, darp_asset, any_tag, ["Darp.exe"], &["darp-core.exe", "larp.exe"], [],
        "LarpCity AMD focado em FSR 4 e geração de quadros suave.", "LarpCity AMD focused on FSR 4 and smooth frame generation."),
    port!("rockstche", "ROCKSTCHE", "rockstche/rockstche", Amd, false, windows_zip, any_tag, ["ROCKSTCHE.exe"], &["ROCKSTCHE-motor.exe", "rockstche.exe", "larp.exe"], [],
        "Em português. AMD RX 6000, 7000 e 9000.", "In Portuguese. AMD RX 6000, 7000 and 9000."),
    port!("wizardslop", "wizardslop", "wizard369op/wizardslop", Amd, false, windows_zip, any_tag, ["larpslop.exe"], LARP_GAMES, [],
        "Fork do larp para AMD Radeon.", "larp fork for AMD Radeon."),
    port!("aura-amd", "AURA AMD", "nogueiraaaabb/aura", Amd, false, aura_asset, amd_tag, ["aura.cmd"], &["aura.exe"], [],
        "PC fraco: 20 fps estáveis. RX 6000 ou mais nova (testado numa RX 7600).", "Weak PC: a steady 20 fps. RX 6000 or newer (tested on an RX 7600)."),
    port!("lumegx", "LumeGX-RDNA1", "gabztoo/LumeGX-RDNA1", Amd, true, larp_fork_amd, any_tag, ["play-rx5700xt.cmd", "series-x.cmd"], LARP_GAMES, [],
        "PC fraco: AMD RX 5000 (RDNA 1, RX 5700 XT).", "Weak PC: AMD RX 5000 (RDNA 1, RX 5700 XT)."),
    port!("gellhorn", "port-gellhorn", "luannzin/port-gellhorn", Amd, false, windows_zip, any_tag, ["port-gellhorn.exe"], LARP_GAMES, [],
        "PC fraco: ajustado numa RX 7600 8 GB com 16 GB de RAM.", "Weak PC: tuned on an 8 GB RX 7600 with 16 GB of RAM."),
    port!("nextena", "Nextena", "xSavunBeyHD/Nextena", Amd, false, nextena_asset, not_nvidia_tag, [], &["victory.exe", "larp.exe"], [],
        "PC fraco: AMD RX 6000 em diante com 8 GB de vídeo e 16 GB de RAM (em turco).", "Weak PC: AMD RX 6000 onwards with 8 GB of video memory and 16 GB of RAM (in Turkish)."),
    port!("larpcity-nvidia", "LarpCity (NVIDIA)", "larpcity/larp", Nvidia, false, larp_nvidia_asset, not_amd_tag, ["series-x.cmd"], LARP_GAMES, [],
        "O projeto principal, canal estável para NVIDIA. Rode o configure.cmd uma vez.", "The main project, stable channel for NVIDIA. Run configure.cmd once."),
    port!("tequila", "Tequila", "recompdev/tequila", Nvidia, false, tequila_asset, any_tag, ["tequila-launcher.exe"], &["tequila.exe", "vodka.exe"], ["app.tequila.launcher"],
        "Fork da VODKA para NVIDIA RTX, com foco na imagem e no ray tracing.", "VODKA fork for NVIDIA RTX, focused on image quality and ray tracing."),
    port!("sixmoon", "sixmoon", "srmooon/sixmoon", Nvidia, false, sixmoon_asset, any_tag, ["sixmoon.exe"], &["sixmoon.exe"], [],
        "Só NVIDIA RTX: recusa AMD e Intel ao abrir.", "NVIDIA RTX only: refuses AMD and Intel at start."),
    port!("tahiti", "Tahiti", "BeNulster/tahiti", Nvidia, false, tahiti_asset, any_tag, ["tahiti-launcher.exe"], &["tahiti.exe", "vodka.exe"], ["app.tahiti.port"],
        "NVIDIA RTX com 8 GB ou mais.", "NVIDIA RTX with 8 GB or more."),
    port!("funk", "funk-larp", "funkyraptorzz/funk-larp", Nvidia, false, funk_asset, any_tag, ["play-1440p.cmd", "play-1080p.cmd"], LARP_GAMES, [],
        "Fork pessoal do larp para NVIDIA.", "Personal larp fork for NVIDIA."),
    port!("larpception", "LarpCeption", "codyrainy-bit/LarpCeption", Nvidia, false, larp_fork_nvidia, any_tag, ["series-x.cmd"], LARP_GAMES, [],
        "Fork do larp para NVIDIA com ganhos de desempenho e correções visuais.", "larp fork for NVIDIA with performance gains and visual fixes."),
    port!("nvidia-lite", "VIctory-NVIDIA-Lite", "Dipuuu111/VIctory-NVIDIA-Lite", Nvidia, false, larp_fork_nvidia, any_tag, ["series-x.cmd"], LARP_GAMES, [],
        "Versão leve para NVIDIA.", "Light version for NVIDIA."),
    port!("lnx", "LNX-xsp", "Linox-IDK/LNX-xsp", Nvidia, false, windows_zip, any_tag, ["play.cmd"], LARP_GAMES, [],
        "PC fraco: NVIDIA com 8 GB de vídeo.", "Weak PC: NVIDIA with 8 GB of video memory."),
    port!("aura", "AURA (NVIDIA GTX 16)", "nogueiraaaabb/aura", Nvidia, false, aura_asset, not_amd_tag, ["aura.cmd"], &["aura.exe"], [],
        "PC fraco: NVIDIA GTX 16 (sem ray tracing). 20 fps estáveis.", "Weak PC: NVIDIA GTX 16 (no ray tracing). A steady 20 fps."),
    port!("pascal", "pascal-gtx10", "cicicitroen/pascal-gtx10", Nvidia, false, windows_zip, any_tag, ["Jouer-GTX10.cmd"], LARP_GAMES, [],
        "PC fraco: NVIDIA GTX 10 (Pascal), em francês.", "Weak PC: NVIDIA GTX 10 (Pascal), in French."),
];

/// The builds played on a real PC while the hub was made (an RX 9070 XT, December 2026).
const TESTED: [&str; 4] = ["vodka", "whiskey", "sherex", "clancy"];

pub fn tested(port: &Port) -> bool {
    TESTED.contains(&port.id)
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn by_id(id: &str) -> Option<&'static Port> {
    PORTS.iter().find(|p| p.id == id)
}

/// The first file named one of `names` in `dir` or one level below it (a zip that kept its
/// top folder), compared without regard to case.
fn find_in(dir: &Path, names: &[&str]) -> Option<PathBuf> {
    let here = |d: &Path| {
        std::fs::read_dir(d).ok()?.flatten().map(|e| e.path()).find(|p| {
            p.is_file() && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| names.iter().any(|w| w.eq_ignore_ascii_case(n)))
        })
    };
    if let Some(found) = here(dir) {
        return Some(found);
    }
    let mut subs: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    subs.sort();
    subs.iter().find_map(|d| here(d))
}

/// Game programs of larp and the ports built on it, for a port the hub does not know.
pub const GAME_NAMES: [&str; 14] = [
    "vodka.exe", "whiskey.exe", "clancy.exe", "larp.exe", "porto.exe", "aura.exe", "victory.exe", "MiniXS.exe", "darp-core.exe",
    "ROCKSTCHE-motor.exe", "rockstche.exe", "tequila.exe", "sixmoon.exe", "tahiti.exe",
];

/// Scripts many larp-based builds share: they do not tell one build from another.
const SHARED_STARTS: [&str; 4] = ["series-x.cmd", "series-s.cmd", "play.cmd", "configure.cmd"];

/// A launcher in `root` or one level below for a port the hub does not know: a program whose
/// name has "launcher" in it.
fn any_launcher(root: &Path) -> Option<PathBuf> {
    let here = |d: &Path| {
        let mut l: Vec<PathBuf> = std::fs::read_dir(d).ok()?.flatten().map(|e| e.path()).filter(|p| {
            p.is_file()
                && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                    let n = n.to_ascii_lowercase();
                    n.ends_with(".exe") && n.contains("launcher")
                })
        }).collect();
        l.sort();
        l.into_iter().next()
    };
    here(root).or_else(|| {
        let mut subs: Vec<PathBuf> = std::fs::read_dir(root).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        subs.sort();
        subs.iter().find_map(|d| here(d))
    })
}

/// A port in a folder: one the hub knows ([`PORTS`]), or one the user added by hand.
#[derive(Clone, Debug)]
pub struct Place {
    pub name: String,
    pub root: PathBuf,
    pub port: Option<&'static Port>,
}

impl Place {
    pub fn known(port: &'static Port, root: PathBuf) -> Place {
        Place { name: port.name.to_owned(), root, port: Some(port) }
    }

    pub fn custom(name: String, root: PathBuf) -> Place {
        let port = identify(&root);
        Place { name, root, port }
    }

    pub fn launcher(&self) -> Option<PathBuf> {
        self.port.and_then(|p| find_in(&self.root, p.launchers)).or_else(|| any_launcher(&self.root))
    }

    pub fn game(&self) -> Option<PathBuf> {
        self.port.and_then(|p| find_in(&self.root, p.games)).or_else(|| find_in(&self.root, &GAME_NAMES))
    }

    /// The folder AMDNR goes in: the game program's.
    pub fn game_dir(&self) -> Option<PathBuf> {
        self.game().and_then(|g| g.parent().map(Path::to_owned))
    }

    /// Where the port may keep its data and logs: its folder, the launcher's and the game's,
    /// then its folders under `%APPDATA%` and `%LOCALAPPDATA%`.
    pub fn bases(&self) -> Vec<PathBuf> {
        let mut out = vec![self.root.clone()];
        for extra in [self.launcher(), self.game()].into_iter().flatten().filter_map(|p| p.parent().map(Path::to_owned)) {
            if !out.contains(&extra) {
                out.push(extra);
            }
        }
        // Clancy's program sits in `bin`, its logs and data one folder up.
        if let Some(up) = self.game_dir().and_then(|g| g.parent().map(Path::to_owned))
            && !out.contains(&up)
        {
            out.push(up);
        }
        for var in ["APPDATA", "LOCALAPPDATA"] {
            if let Some(base) = env_dir(var) {
                out.extend(self.port.map_or(&[][..], |p| p.app_dirs).iter().map(|d| base.join(d)));
            }
        }
        out
    }

    /// The newest log of a game run: `logs\launcher.log` (VODKA and its forks) or
    /// `logs\play.log` (Clancy, larp) under one of [`Place::bases`].
    pub fn newest_log(&self) -> Option<PathBuf> {
        let mut found: Vec<(std::time::SystemTime, PathBuf)> = self
            .bases()
            .iter()
            .flat_map(|b| ["launcher.log", "play.log", "play.log.err"].map(|n| b.join("logs").join(n)))
            .filter_map(|p| crate::util::modified(&p).map(|t| (t, p)))
            .collect();
        found.sort();
        found.pop().map(|(_, p)| p)
    }

    /// Every save folder found: `data\<title id>\storage` (VODKA, its forks, Clancy) or
    /// `data\<title id>\saves` (larp 1.3 and AURA) under one of [`Place::bases`].
    pub fn saves(&self) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for base in self.bases() {
            let Ok(titles) = std::fs::read_dir(base.join("data")) else { continue };
            for title in titles.flatten() {
                for kind in ["storage", "saves"] {
                    let dir = title.path().join(kind);
                    if dir.is_dir() && !out.contains(&dir) {
                        out.push(dir);
                    }
                }
            }
        }
        out
    }
}

/// The known port in `root`, by its launcher's name. Scripts several builds share do not
/// count; when several builds use the same launcher (VODKA and its forks), the one whose name
/// is in the folder's path wins, else the first.
pub fn identify(root: &Path) -> Option<&'static Port> {
    let own = |p: &Port| p.launchers.iter().copied().filter(|l| !SHARED_STARTS.iter().any(|s| s.eq_ignore_ascii_case(l))).collect::<Vec<_>>();
    let found: Vec<&'static Port> = PORTS.iter().filter(|p| find_in(root, &own(p)).is_some()).collect();
    let path = root.to_string_lossy().to_ascii_lowercase();
    let squash = |s: &str| s.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase();
    let path_squashed = squash(&path);
    found.iter().copied().filter(|p| p.id != "vodka").find(|p| path_squashed.contains(&squash(p.id)) || path_squashed.contains(&squash(p.name))).or_else(|| found.first().copied())
}

/// Folders below the user's Desktop, Downloads, Documents and `C:\Games` (two levels down)
/// that hold a game program of larp or a port of it.
pub fn scan() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(home) = env_dir("USERPROFILE") {
        for d in ["Desktop", "Downloads", "Documents", "OneDrive\\Desktop", "OneDrive\\Área de Trabalho"] {
            roots.push(home.join(d));
        }
    }
    roots.push(PathBuf::from("C:\\Games"));
    let mut found = Vec::new();
    for root in roots {
        let Ok(level1) = std::fs::read_dir(&root) else { continue };
        for d in level1.flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
            if find_in(&d, &GAME_NAMES).is_some() && !found.contains(&d) {
                found.push(d);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_port_knows_its_own_package_only() {
        let names = ["vodka-win64.zip", "whiskey-win64.zip", "Sherex-AMD-1.15.28-win64.zip", "Clancy-1.8.0.zip"];
        for (id, own) in [("vodka", 0), ("whiskey", 1), ("sherex", 2), ("clancy", 3)] {
            let port = by_id(id).unwrap();
            for (i, name) in names.iter().enumerate() {
                assert_eq!((port.asset)(name), i == own, "{id} {name}");
            }
        }
        assert!(!sherex_asset("Sherex-AMD-1.15.28-update.zip"));
        assert!(!sherex_asset("Sherex-RDNA-1.13.28-win64.zip"));
        assert!(!clancy_asset("Clancy-1.7.0-test.1.zip"));
        assert!(!vodka_asset("whiskey-source.zip"));
        assert!(san_asset("San-AMD-Enhanced-1.3.1-Portable.zip") && !san_asset("San-AMD-Enhanced-1.3.1-Setup.exe"));
        assert!(aura_asset("AURA-v1.0.3-windows-FULL.zip") && !aura_asset("aura-source.zip"));
        let (amd, nv) = (by_id("aura-amd").unwrap(), by_id("aura").unwrap());
        assert!((amd.tag)("v1.0.3-amd") && !(amd.tag)("v1.0.3") && (nv.tag)("v1.0.3") && !(nv.tag)("v1.0.3-amd"));
    }

    #[test]
    fn larpcity_gives_each_card_its_own_full_package() {
        let (amd, nv) = (by_id("larpcity-amd").unwrap(), by_id("larpcity-nvidia").unwrap());
        assert!((amd.asset)("larp-v1.3.2-windows-amd-FULL.zip") && !(amd.asset)("larp-v1.3.2-windows-amd-UPDATE.zip"));
        assert!((nv.asset)("larp-v1.3.2-windows-nvidia-FULL.zip") && !(nv.asset)("larp-v1.3.2-linux-proton-FULL.zip"));
        assert!(!(amd.asset)("larp-v1.3.2-windows-nvidia-FULL.zip") && !(nv.asset)("larp-v1.3.2-windows-amd-FULL.zip"));
        assert!(amd.pre && (amd.tag)("v1.3.2-amd") && (nv.tag)("v1.3.2") && !(nv.tag)("v1.3.2-amd"));
        assert!(larp_fork_amd("ReVictory-RDNA3-v3.8.1.zip") && !larp_fork_amd("larp-v1-windows-nvidia-FULL.zip"));
        assert!(!windows_zip("larp-v1-linux-proton-FULL.zip") && !windows_zip("Source code.zip") && !windows_zip("x.7z"));
        assert!(nomesh_asset("vodka-nomesh-v0.8.5-win64.zip") && !nomesh_asset("larp-nomesh-test-win64.zip"));
        assert!(nextena_asset("Nextena-v1.2.0-core-windows-x64.zip") && !(by_id("nextena").unwrap().tag)("v1.1.0-nvidia-beta"));
        assert!(sixmoon_asset("sixmoon-1.3.11-windows.zip") && darp_asset("Darp-v1.3.1-darp.1-windows-x64.zip"));
    }

    #[test]
    fn ids_are_unique_and_each_card_has_builds() {
        let mut ids: Vec<&str> = PORTS.iter().map(|p| p.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), PORTS.len());
        assert!(PORTS.iter().filter(|p| p.gpu.listed_for(Gpu::Amd)).count() >= 10);
        assert!(PORTS.iter().filter(|p| p.gpu.listed_for(Gpu::Nvidia)).count() >= 10);
        assert!(!Gpu::Amd.listed_for(Gpu::Nvidia) && Gpu::Both.listed_for(Gpu::Nvidia));
    }

    #[test]
    fn a_fork_with_the_same_launcher_is_told_apart_by_its_folder() {
        let base = std::env::temp_dir().join(format!("porthub-id-{}", std::process::id()));
        let (plain, rdna) = (base.join("vodka-win64"), base.join("vodka-rdna-1.4"));
        for d in [&plain, &rdna] {
            std::fs::create_dir_all(d).unwrap();
            std::fs::write(d.join("vodka-launcher.exe"), b"MZ").unwrap();
        }
        assert_eq!(identify(&plain).map(|p| p.id), Some("vodka"));
        assert_eq!(identify(&rdna).map(|p| p.id), Some("vodka-rdna"));
        let larp = base.join("Larp");
        std::fs::create_dir_all(&larp).unwrap();
        std::fs::write(larp.join("series-x.cmd"), b"@echo").unwrap();
        assert!(identify(&larp).is_none());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn programs_are_found_in_the_folder_or_one_below() {
        let dir = std::env::temp_dir().join(format!("porthub-test-{}", std::process::id()));
        let inner = dir.join("vodka-win64");
        std::fs::create_dir_all(&inner).unwrap();
        std::fs::write(inner.join("VODKA.exe"), b"MZ").unwrap();
        let vodka = Place::known(by_id("vodka").unwrap(), dir.clone());
        assert_eq!(vodka.game_dir(), Some(inner.clone()));
        assert_eq!(vodka.launcher(), None);
        std::fs::write(inner.join("Porto Launcher.exe"), b"MZ").unwrap();
        let other = Place::custom("Porto".into(), dir.clone());
        assert!(other.port.is_none());
        assert_eq!(other.launcher(), Some(inner.join("Porto Launcher.exe")));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
