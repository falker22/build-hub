//! Build Hub (`BuildHub.exe`): one window for the PC ports of the game built on larp (VODKA,
//! Whiskey, Sherex AMD, Clancy, and any other the user adds by its folder).
//!
//! - Ports: installs a port's newest release into a new folder (checked against the SHA-256 its
//!   release publishes), opens its own launcher, finds the ports already on the PC.
//! - Neural rendering: AMDNR beside the game with `Dxgi = false` (set again before each start
//!   from the hub), NeuralHub's installer, and a check of a `nvngx_dlssnr.dll` the user picked.
//! - Saves: backups, a port's progress copied to another, one save for every port.
//! - Performance: the last run of each port, read from its log.
//! - PC: the page file, and the programs that weigh on a test.
#![windows_subsystem = "windows"]

/// Text in the language chosen: `tr!("português", "English")`.
macro_rules! tr {
    ($pt:literal, $en:literal $(,)?) => {
        if crate::util::en() { $en } else { $pt }
    };
}

/// `format!` in the language chosen: `trf!("{} em português", "{} in English", x)`.
macro_rules! trf {
    ($pt:literal, $en:literal $($a:tt)*) => {
        if crate::util::en() { format!($en $($a)*) } else { format!($pt $($a)*) }
    };
}

mod advice;
mod amdnr;
mod config;
mod dialogs;
mod logs;
mod map;
mod mapview;
mod neural;
mod pc;
mod ports;
mod releases;
mod saves;
mod util;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};

use eframe::egui;

use crate::ports::{Gpu, PORTS, Place};
use crate::util::{Progress, ini_value, open, set_keys};

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([980.0, 720.0]).with_min_inner_size([760.0, 520.0]).with_title("Build Hub"),
        centered: true,
        ..Default::default()
    };
    eframe::run_native("Build Hub", options, Box::new(|_| Ok(Box::new(Hub::new()))))
}

/// A task running on a thread of its own: what it says now, and its end.
struct Task {
    label: String,
    progress: Progress,
    done: Receiver<Result<Vec<String>, String>>,
}

/// What a picker that is open was opened for.
enum Pick {
    /// The folder of a port the hub knows, already installed.
    Folder(&'static str),
    /// A new folder to install a port's release in.
    Install(releases::Release, &'static str),
    /// A port the user adds by hand.
    Custom,
    /// A `nvngx_dlssnr.dll` to check.
    Dll,
    /// The picture of the game's map.
    Picture,
    /// A list of map points someone shared.
    ImportList,
    /// The backups of a save before and after picking an item up.
    SaveBefore,
    SaveAfter,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Ports,
    Neural,
    Saves,
    Map,
    Performance,
    Pc,
}

struct Hub {
    page: Page,
    config: config::Config,
    task: Option<Task>,
    picking: Option<Receiver<(Pick, Option<PathBuf>)>>,
    /// What the last tasks said, newest last.
    messages: Vec<(bool, String)>,
    latest: Arc<Mutex<BTreeMap<&'static str, Result<releases::Release, String>>>>,
    dll: Option<Result<neural::Checked, String>>,
    neuralhub_setup: Option<PathBuf>,
    runs: Vec<(String, Option<PathBuf>, logs::Run)>,
    copy_from: usize,
    copy_to: usize,
    heavy: Vec<&'static str>,
    /// Programs of [`pc::HEAVY`] the person unticked: not closed by "Fechar os marcados".
    keep: std::collections::BTreeSet<&'static str>,
    /// Programs the hub asked to close: still open a few seconds later, they get "Forçar".
    asked: std::collections::BTreeSet<&'static str>,
    /// When to look at the running programs again, after asking some to close.
    rescan_at: Option<std::time::Instant>,
    /// The make whose builds the first page lists.
    brand: Gpu,
    /// The PC the first page's filter recommends for: card, video memory and RAM in GB.
    pick_card: advice::Card,
    pick_vram: f64,
    pick_ram: f64,
    /// The Map page.
    mapv: mapview::State,
}

/// What the person reads, and accepts, the first time the hub opens; also kept on the first page.
fn notice() -> [&'static str; 6] {
    [
    tr!("O Build Hub não é dono de nenhuma das builds da lista. Cada uma é do seu próprio autor; o hub só baixa da página oficial dela no GitHub.", "Build Hub owns none of the builds on the list. Each one belongs to its own author; the hub only downloads from its official GitHub page."),
    tr!("Não temos nenhuma responsabilidade pelas builds: nem pelo que fazem no seu PC, nem por travamentos, perda de save, arquivos estragados ou qualquer outro problema.", "We take no responsibility for the builds: not for what they do on your PC, nor for crashes, lost saves, broken files or any other problem."),
    tr!("Nem todas as builds foram testadas. Só as marcadas \"testada\" foram usadas num PC de verdade; as outras entraram na lista pela leitura do código e da página delas.", "Not every build has been tested. Only the ones marked \"tested\" were used on a real PC; the others were added after reading their code and their page."),
    tr!("Conferimos que cada build publica o código-fonte e não manda baixar de fora do GitHub, mas isso não garante que ela seja segura nem que funcione.", "We checked that each build publishes its source code and sends you to no download outside GitHub, but that does not guarantee it is safe or that it works."),
    tr!("O hub não traz nenhum arquivo do jogo nem da NVIDIA: você precisa da sua própria cópia do jogo.", "The hub ships no game files and no NVIDIA files: you need your own copy of the game."),
    tr!("Faça backup dos seus saves antes de testar uma build nova (página Saves).", "Back up your saves before trying a new build (Saves page)."),
    ]
}

/// 12345 as "12.345".
fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    out
}

/// The value of `Dxgi` in the `OptiScaler.ini` beside the game, when AMDNR (or another
/// OptiScaler) is there.
fn dxgi_of(game_dir: &Path) -> Option<String> {
    if !game_dir.join("dxgi.dll").is_file() {
        return None;
    }
    let text = std::fs::read_to_string(game_dir.join("OptiScaler.ini")).unwrap_or_default();
    Some(ini_value(&text, "Spoofing", "Dxgi").unwrap_or_else(|| "auto".to_owned()))
}

/// Sets `Dxgi=false` (and `Vulkan=false`) in the `OptiScaler.ini` beside the game; whether it
/// changed anything.
fn fix_dxgi(game_dir: &Path) -> std::io::Result<bool> {
    let ini = game_dir.join("OptiScaler.ini");
    if !game_dir.join("dxgi.dll").is_file() || !ini.is_file() {
        return Ok(false);
    }
    let text = std::fs::read_to_string(&ini)?;
    let new = set_keys(&text, &[("Spoofing", "Dxgi", "false"), ("Spoofing", "Vulkan", "false")]);
    if new == text {
        return Ok(false);
    }
    std::fs::write(&ini, new)?;
    Ok(true)
}

impl Hub {
    fn new() -> Hub {
        let config = config::load();
        util::set_en(config.english.unwrap_or_else(util::system_is_english));
        let mut hub = Hub {
            page: Page::Ports,
            config,
            task: None,
            picking: None,
            messages: Vec::new(),
            latest: Arc::default(),
            dll: None,
            neuralhub_setup: None,
            runs: Vec::new(),
            copy_from: 0,
            copy_to: 1,
            heavy: Vec::new(),
            keep: Default::default(),
            asked: Default::default(),
            rescan_at: None,
            mapv: Default::default(),
            brand: Gpu::Amd,
            pick_card: advice::Card::Unknown,
            pick_vram: 8.0,
            pick_ram: 16.0,
        };
        hub.use_this_pc();
        hub.read_runs();
        hub
    }

    /// Fills the first page's filter with this PC: its card, video memory and RAM.
    fn use_this_pc(&mut self) {
        if let Some((name, vram)) = advice::cards().first().cloned() {
            self.pick_card = advice::classify(&name);
            if vram > 0.0 {
                self.pick_vram = vram.round();
            }
        }
        let (ram, _) = pc::memory_gb();
        if ram > 0.0 {
            self.pick_ram = ram.round();
        }
        if let Some(b) = self.pick_card.brand() {
            self.brand = b;
        }
    }

    fn places(&self) -> Vec<Place> {
        let mut out: Vec<Place> =
            PORTS.iter().filter_map(|p| self.config.ports.get(p.id).map(|dir| Place::known(p, dir.clone()))).collect();
        out.extend(self.config.custom.iter().map(|(name, dir)| Place::custom(name.clone(), dir.clone())));
        out
    }

    fn say(&mut self, ok: bool, text: impl Into<String>) {
        self.messages.push((ok, text.into()));
        if self.messages.len() > 30 {
            self.messages.remove(0);
        }
    }

    /// Português / English, kept in buildhub.ini.
    fn language(&mut self, ui: &mut egui::Ui) {
        let mut en = util::en();
        let before = en;
        ui.selectable_value(&mut en, false, "Português");
        ui.selectable_value(&mut en, true, "English");
        if en != before {
            util::set_en(en);
            self.config.english = Some(en);
            self.save_config();
        }
    }

    fn save_config(&mut self) {
        if let Err(e) = config::save(&self.config) {
            self.say(false, trf!("Não deu para salvar buildhub.ini: {e}", "Could not save buildhub.ini: {e}"));
        }
    }

    fn run(&mut self, label: &str, work: impl FnOnce(&Progress) -> anyhow::Result<Vec<String>> + Send + 'static) {
        if self.task.is_some() {
            return;
        }
        let progress: Progress = Arc::new(Mutex::new(format!("{label}…")));
        let (tx, rx) = channel();
        let p = progress.clone();
        std::thread::spawn(move || {
            let _ = tx.send(work(&p).map_err(|e| format!("{e:#}")));
        });
        self.task = Some(Task { label: label.to_owned(), progress, done: rx });
    }

    fn pick(&mut self, what: Pick, title: &str) {
        if self.picking.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let title = title.to_owned();
        std::thread::spawn(move || {
            let path = match what {
                Pick::Dll => dialogs::pick_file(&title, "nvngx_dlssnr.dll", "nvngx_dlssnr.dll;*.dll"),
                Pick::Picture => dialogs::pick_file(&title, "PNG / JPG / WebP", "*.png;*.jpg;*.jpeg;*.webp"),
                Pick::ImportList => dialogs::pick_file(&title, "TSV", "*.tsv;*.txt"),
                Pick::SaveBefore | Pick::SaveAfter => {
                    dialogs::pick_folder(&title, &config::data_dir().join("backups").display().to_string(), false)
                }
                Pick::Install(..) => dialogs::pick_folder(&title, "", true),
                _ => dialogs::pick_folder(&title, "", false),
            };
            let _ = tx.send((what, path));
        });
        self.picking = Some(rx);
    }

    fn picked(&mut self, what: Pick, path: PathBuf) {
        match what {
            Pick::Picture | Pick::ImportList | Pick::SaveBefore | Pick::SaveAfter => self.picked_map(what, path),
            Pick::Folder(id) => {
                self.config.ports.insert(id.to_owned(), path);
                self.save_config();
            }
            Pick::Custom => {
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("Build").to_owned();
                self.config.custom.insert(name, path);
                self.save_config();
            }
            Pick::Install(release, id) => {
                if !releases::empty(&path) {
                    self.say(false, trf!("{} não está vazia: escolha uma pasta nova (o hub não mistura instalações).", "{} is not empty: choose a new folder (the hub does not mix installations).", path.display()));
                    return;
                }
                self.config.ports.insert(id.to_owned(), path.clone());
                self.save_config();
                let tag = release.tag.clone();
                self.run(&trf!("Instalando {tag}", "Installing {tag}"), move |p| {
                    let dir = releases::install(&release, &path, p)?;
                    Ok(vec![trf!("{tag} instalado e conferido (SHA-256) em {}", "{tag} installed and checked (SHA-256) in {}", dir.display())])
                });
            }
            Pick::Dll => {
                self.dll = Some(neural::check_dlssnr(&path).map_err(|e| format!("{e:#}")));
            }
        }
    }

    fn read_runs(&mut self) {
        self.runs = self
            .places()
            .iter()
            .map(|place| {
                let log = place.newest_log();
                let run = log.as_ref().and_then(|l| std::fs::read(l).ok()).map(|b| logs::last_run(&String::from_utf8_lossy(&b))).unwrap_or_default();
                (place.name.clone(), log, run)
            })
            .collect();
        self.heavy = pc::heavy_running();
    }

    fn launch(&mut self, place: &Place) {
        if let Some(dir) = place.game_dir() {
            match fix_dxgi(&dir) {
                Ok(true) => self.say(true, trf!("{}: AMDNR ajustado para AMD.", "{}: AMDNR adjusted for AMD.", place.name)),
                Ok(false) => {}
                Err(e) => self.say(false, trf!("{}: não deu para corrigir o OptiScaler.ini: {e}", "{}: could not fix OptiScaler.ini: {e}", place.name)),
            }
        }
        let Some(launcher) = place.launcher().or_else(|| place.game()) else {
            self.say(false, trf!("{}: nenhum launcher encontrado em {}", "{}: no launcher found in {}", place.name, place.root.display()));
            return;
        };
        let dir = launcher.parent().map(Path::to_owned).unwrap_or_default();
        match std::process::Command::new(&launcher).current_dir(dir).spawn() {
            Ok(_) => self.say(true, trf!("{} aberto.", "{} opened.", place.name)),
            Err(e) => self.say(false, trf!("{}: não abriu ({e})", "{}: did not open ({e})", place.name)),
        }
    }

    // -----------------------------------------------------------------------------------------
    // Pages.

    fn page_ports(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new(egui::RichText::new(tr!("⚠ Aviso: as builds são de outros autores, não temos responsabilidade por elas e nem todas foram testadas", "⚠ Notice: the builds are by other authors, we take no responsibility for them and not all of them were tested")).color(egui::Color32::from_rgb(230, 170, 40)))
            .id_salt("aviso")
            .show(ui, |ui| {
                for line in notice() {
                    ui.label(format!("•  {line}"));
                }
                ui.strong(tr!("Use por sua conta e risco.", "Use at your own risk."));
            });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button(tr!("🔍 Procurar builds instaladas", "🔍 Find installed builds")).on_hover_text(tr!("Área de Trabalho, Downloads, Documentos e C:\\Games", "Desktop, Downloads, Documents and C:\\Games")).clicked() {
                let found = ports::scan();
                let mut added = 0;
                for dir in found {
                    let known = ports::identify(&dir);
                    let already = self.config.ports.values().chain(self.config.custom.values()).any(|d| d == &dir);
                    if already {
                        continue;
                    }
                    match known {
                        Some(p) if !self.config.ports.contains_key(p.id) => {
                            self.config.ports.insert(p.id.to_owned(), dir);
                        }
                        _ => {
                            let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or("Build").to_owned();
                            self.config.custom.insert(name, dir);
                        }
                    }
                    added += 1;
                }
                self.save_config();
                self.say(true, trf!("Procura terminada: {added} build(s) nova(s) na lista.", "Search done: {added} new build(s) on the list."));
            }
            if ui.button(tr!("➕ Adicionar build pela pasta", "➕ Add a build by its folder")).clicked() {
                self.pick(Pick::Custom, tr!("A pasta da build (onde estão o launcher e o jogo)", "The build's folder (where the launcher and the game are)"));
            }
            if ui.button(tr!("⟳ Ver versões novas", "⟳ Check for new versions")).on_hover_text(tr!("Das builds da lista abaixo (AMD ou NVIDIA)", "Of the builds on the list below (AMD or NVIDIA)")).clicked() {
                let latest = self.latest.clone();
                let brand = self.brand;
                self.run(tr!("Perguntando ao GitHub", "Asking GitHub"), move |_| {
                    let mut said = Vec::new();
                    for p in PORTS.iter().filter(|p| p.gpu.listed_for(brand)) {
                        let r = releases::latest(p).map_err(|e| format!("{e:#}"));
                        said.push(match &r {
                            Ok(rel) => trf!("{}: versão mais nova {}", "{}: newest version {}", p.name, rel.tag),
                            Err(e) => format!("{}: {e}", p.name),
                        });
                        latest.lock().map_err(|_| anyhow::anyhow!("lock"))?.insert(p.id, r);
                    }
                    Ok(said)
                });
            }
        });
        ui.add_space(6.0);
        let picks = self.filter_card(ui);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(tr!("Builds para:", "Builds for:")).strong());
            for (b, label) in [(Gpu::Amd, "  AMD Radeon  "), (Gpu::Nvidia, "  NVIDIA GeForce  ")] {
                if ui.selectable_label(self.brand == b, egui::RichText::new(label).heading()).clicked() {
                    self.brand = b;
                }
            }
        });
        ui.label(egui::RichText::new(tr!("As builds que rodam nas duas aparecem nas duas listas.", "Builds that run on both appear on both lists.")).weak());
        ui.add_space(4.0);
        let brand = self.brand;
        let rank = |p: &ports::Port| picks.iter().position(|n| *n == p.name).unwrap_or(usize::MAX);
        let mut shown: Vec<&'static ports::Port> = PORTS.iter().filter(|p| p.gpu.listed_for(brand)).collect();
        shown.sort_by_key(|p| rank(p));
        let installed: Vec<&'static ports::Port> = shown.iter().copied().filter(|p| self.config.ports.contains_key(p.id)).collect();
        let missing: Vec<&'static ports::Port> = shown.iter().copied().filter(|p| !self.config.ports.contains_key(p.id)).collect();
        let customs: Vec<(String, PathBuf)> = self.config.custom.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        if !installed.is_empty() || !customs.is_empty() {
            ui.heading(tr!("Instaladas neste PC", "Installed on this PC"));
        }
        for port in installed {
            self.known_card(ui, port, rank(port));
        }
        for (name, dir) in customs {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.heading(&name);
                ui.label(egui::RichText::new(tr!("Adicionada pela pasta. O hub não baixa esta build: atualize pelo launcher dela.", "Added by folder. The hub does not download this build: update it with its own launcher.")).weak());
                let place = Place::custom(name.clone(), dir);
                self.place_lines(ui, &place, None);
                if ui.button(tr!("Tirar da lista", "Remove from list")).clicked() {
                    self.config.custom.remove(&name);
                    self.save_config();
                }
            });
        }
        if !missing.is_empty() {
            ui.add_space(10.0);
            ui.heading(tr!("Não instaladas", "Not installed"));
        }
        for port in missing {
            self.known_card(ui, port, rank(port));
        }
    }

    /// The filter at the top of the first page: the person says (or the hub reads) the PC, and
    /// the builds recommended for it are listed. Returns their names, best first.
    fn filter_card(&mut self, ui: &mut egui::Ui) -> Vec<&'static str> {
        let mut picks = Vec::new();
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.heading(tr!("Qual build para o seu PC?", "Which build for your PC?"));
                if ui.button(tr!("Usar a deste PC", "Use this PC's")).on_hover_text(tr!("Lê a placa, a memória de vídeo e a RAM deste computador", "Reads this computer's graphics card, video memory and RAM")).clicked() {
                    self.use_this_pc();
                }
            });
            ui.label(egui::RichText::new(tr!("Escolha a configuração (a de outro PC também serve) e veja as builds indicadas.", "Choose the configuration (another PC's works too) and see the suggested builds.")).weak());
            egui::Grid::new("filtro").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                ui.label(tr!("Placa de vídeo", "Graphics card"));
                egui::ComboBox::from_id_salt("placa").width(320.0).selected_text(self.pick_card.label()).show_ui(ui, |ui| {
                    for (card, _, _) in advice::CHOICES {
                        if ui.selectable_value(&mut self.pick_card, card, card.label()).clicked()
                            && let Some(b) = card.brand()
                        {
                            self.brand = b;
                        }
                    }
                });
                ui.end_row();
                ui.label(tr!("Memória de vídeo", "Video memory"));
                egui::ComboBox::from_id_salt("vram").selected_text(format!("{:.0} GB", self.pick_vram)).show_ui(ui, |ui| {
                    for gb in [4.0, 6.0, 8.0, 10.0, 12.0, 16.0, 20.0, 24.0, 32.0] {
                        ui.selectable_value(&mut self.pick_vram, gb, format!("{gb:.0} GB"));
                    }
                });
                ui.end_row();
                ui.label("RAM");
                egui::ComboBox::from_id_salt("ram").selected_text(format!("{:.0} GB", self.pick_ram)).show_ui(ui, |ui| {
                    for gb in [8.0, 12.0, 16.0, 24.0, 32.0, 48.0, 64.0] {
                        ui.selectable_value(&mut self.pick_ram, gb, format!("{gb:.0} GB"));
                    }
                });
                ui.end_row();
            });
            let (list, notes) = advice::for_card(self.pick_card, self.pick_vram, self.pick_ram);
            ui.add_space(4.0);
            match list.first() {
                Some((name, why)) => {
                    ui.colored_label(egui::Color32::from_rgb(90, 190, 110), egui::RichText::new(trf!("★ Recomendada: {name}", "★ Recommended: {name}")).heading());
                    ui.label(*why);
                }
                None => {
                    ui.label(tr!("Nenhuma build da lista diz suportar esta placa.", "No build on the list says it supports this card."));
                }
            }
            if list.len() > 1 {
                let rest: Vec<String> = list.iter().skip(1).map(|(n, _)| (*n).to_owned()).collect();
                ui.label(trf!("Também indicadas, nesta ordem: {}", "Also suggested, in this order: {}", rest.join(", ")));
            }
            for n in notes {
                ui.colored_label(egui::Color32::from_rgb(230, 170, 40), n);
            }
            picks = list.iter().map(|(n, _)| *n).collect();
        });
        picks
    }

    /// The card of a build the hub knows: its folder when it is installed, the newest version,
    /// and the buttons.
    fn known_card(&mut self, ui: &mut egui::Ui, port: &'static ports::Port, rank: usize) {
        let folder = self.config.ports.get(port.id).cloned();
        let latest = self.latest.lock().ok().and_then(|l| l.get(port.id).cloned());
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.heading(port.name);
                match rank {
                    0 => {
                        ui.colored_label(egui::Color32::from_rgb(90, 190, 110), tr!("★ Recomendada", "★ Recommended"));
                    }
                    usize::MAX => {}
                    n => {
                        ui.label(egui::RichText::new(trf!("indicada nº {}", "suggestion #{}", n + 1)).weak());
                    }
                }
                if ports::tested(port) {
                    ui.colored_label(egui::Color32::from_rgb(90, 190, 110), tr!("✔ testada", "✔ tested")).on_hover_text(tr!("Usada num PC de verdade (RX 9070 XT) durante o desenvolvimento do hub", "Used on a real PC (RX 9070 XT) while the hub was developed"));
                } else {
                    ui.label(egui::RichText::new(tr!("não testada", "not tested")).weak()).on_hover_text(tr!("Entrou na lista pela leitura do código e da página dela; ninguém do hub rodou", "Added after reading its code and its page; nobody from the hub has run it"));
                }
                if port.gpu == Gpu::Both {
                    ui.label(egui::RichText::new(tr!("AMD e NVIDIA", "AMD and NVIDIA")).weak());
                }
                link(ui, "GitHub", &format!("https://github.com/{}", port.repo));
                if let Some(Ok(rel)) = &latest
                    && rel.downloads > 0
                {
                    ui.label(format!("⬇ {} downloads", thousands(rel.downloads))).on_hover_text(tr!("Do pacote do Windows, todas as versões somadas (contado pelo GitHub)", "The Windows package, all versions added up (counted by GitHub)"));
                }
            });
            ui.label(egui::RichText::new(port.note()).weak());
            match &folder {
                Some(dir) => {
                    let place = Place::known(port, dir.clone());
                    self.place_lines(ui, &place, latest.as_ref());
                }
                None => {
                    if let Some(Ok(rel)) = &latest {
                        ui.label(trf!("Versão mais nova: {}", "Newest version: {}", rel.tag));
                    } else if let Some(Err(e)) = &latest {
                        ui.colored_label(egui::Color32::from_rgb(220, 90, 80), e);
                    }
                }
            }
            ui.horizontal(|ui| {
                if ui.button(tr!("Escolher pasta…", "Choose folder…")).on_hover_text(tr!("Uma instalação que você já tem", "An installation you already have")).clicked() {
                    self.pick(Pick::Folder(port.id), &trf!("A pasta do {}", "The {} folder", port.name));
                }
                if let Some(Ok(rel)) = &latest
                    && ui.button(trf!("⬇ Baixar {} numa pasta nova…", "⬇ Download {} to a new folder…", rel.tag)).on_hover_text(trf!("{}: baixa do GitHub e confere o SHA-256", "{}: downloads from GitHub and checks the SHA-256", rel.asset)).clicked()
                {
                    self.pick(Pick::Install(rel.clone(), port.id), &trf!("Uma pasta NOVA e vazia para o {} {}", "A NEW, empty folder for {} {}", port.name, rel.tag));
                }
                if latest.is_none() && folder.is_none() {
                    ui.label(egui::RichText::new(tr!("Clique em \"Ver versões novas\" para poder baixar.", "Click \"Check for new versions\" to be able to download.")).weak());
                }
                if folder.is_some() && ui.button(tr!("Tirar da lista", "Remove from list")).clicked() {
                    self.config.ports.remove(port.id);
                    self.save_config();
                }
            });
        });
    }

    /// A build's folder, version and buttons.
    fn place_lines(&mut self, ui: &mut egui::Ui, place: &Place, latest: Option<&Result<releases::Release, String>>) {
        ui.label(trf!("Pasta: {}", "Folder: {}", place.root.display()));
        if let Some(tag) = releases::installed_tag(&place.root) {
            let newer = latest.and_then(|l| l.as_ref().ok()).filter(|r| r.tag != tag);
            match newer {
                Some(r) => ui.colored_label(egui::Color32::from_rgb(230, 170, 40), trf!("Instalado pelo hub: {tag}. Versão nova: {} (atualize pelo launcher da build).", "Installed by the hub: {tag}. New version: {} (update with the build's launcher).", r.tag)),
                None => ui.label(trf!("Instalado pelo hub: {tag}", "Installed by the hub: {tag}")),
            };
        }
        if let Some(Err(e)) = latest {
            ui.colored_label(egui::Color32::from_rgb(220, 90, 80), e);
        }
        if place.port.is_some_and(|p| p.id.starts_with("aura")) && place.root.join("configure.cmd").is_file() {
            ui.horizontal(|ui| {
                ui.label(tr!("AURA: rode o configure.cmd uma vez e informe a pasta do game_scarlett_master.exe.", "AURA: run configure.cmd once and give it the folder of game_scarlett_master.exe."));
                if ui.small_button(tr!("Abrir configure.cmd", "Open configure.cmd")).clicked() {
                    let _ = std::process::Command::new(place.root.join("configure.cmd")).current_dir(&place.root).spawn();
                }
            });
        }
        let game_dir = place.game_dir();
        // An OptiScaler that tells the game the card is NVIDIA's hangs AMD cards in VODKA and
        // its forks; the hub sets it back quietly when it opens the build.
        if game_dir.is_none() {
            ui.colored_label(egui::Color32::from_rgb(220, 90, 80), tr!("Jogo não encontrado nessa pasta (vodka.exe, whiskey.exe, clancy.exe…).", "Game not found in this folder (vodka.exe, whiskey.exe, clancy.exe…)."));
        }
        ui.horizontal(|ui| {
            if ui.button(tr!("▶ Abrir", "▶ Open")).on_hover_text(tr!("Abre o launcher da build", "Opens the build's launcher")).clicked() {
                self.launch(place);
            }
            if ui.button(tr!("📁 Pasta", "📁 Folder")).clicked() {
                open(&place.root.to_string_lossy());
            }
        });
    }

    /// A build's AMDNR on the neural rendering page: its state and the buttons.
    fn amdnr_row(&mut self, ui: &mut egui::Ui, place: &Place) {
        let Some(dir) = place.game_dir() else { return };
        let state = dxgi_of(&dir);
        ui.horizontal(|ui| {
            match state.as_deref() {
                None => ui.label(trf!("• {}: sem AMDNR", "• {}: no AMDNR", place.name)),
                Some(v) if v.eq_ignore_ascii_case("false") => ui.colored_label(egui::Color32::from_rgb(90, 190, 110), trf!("• {}: AMDNR instalado", "• {}: AMDNR installed", place.name)),
                Some(_) => ui.colored_label(egui::Color32::from_rgb(220, 90, 80), trf!("• {}: AMDNR instalado (precisa de ajuste)", "• {}: AMDNR installed (needs adjusting)", place.name)),
            };
            if state.is_none() {
                if place.port.is_some_and(|p| p.id != "clancy" && p.id != "aura") && ui.small_button(tr!("Instalar AMDNR", "Install AMDNR")).on_hover_text(tr!("Da release oficial (3zwr1), com SHA-256 conferido e já ajustado para AMD", "From the official release (3zwr1), SHA-256 checked and already adjusted for AMD")).clicked() {
                    self.run(tr!("Instalando o AMDNR", "Installing AMDNR"), move |p| amdnr::install(&dir, p));
                }
                if place.port.is_some_and(|p| p.id == "clancy") {
                    ui.label(egui::RichText::new(tr!("(no Clancy, instale pela página Mods do launcher dele)", "(for Clancy, install it from the Mods page of its launcher)")).weak());
                }
                return;
            }
            if state.as_deref().is_some_and(|v| !v.eq_ignore_ascii_case("false")) && ui.small_button(tr!("Ajustar", "Adjust")).on_hover_text(tr!("Ajusta o AMDNR para não travar placas AMD", "Adjusts AMDNR so it does not crash AMD cards")).clicked() {
                match fix_dxgi(&dir) {
                    Ok(_) => self.say(true, trf!("{}: AMDNR ajustado.", "{}: AMDNR adjusted.", place.name)),
                    Err(e) => self.say(false, format!("{}: {e}", place.name)),
                }
            }
            if amdnr::state(&dir).manifest.version.is_some() && ui.small_button(tr!("Remover AMDNR", "Remove AMDNR")).clicked() {
                match amdnr::remove(&dir) {
                    Ok(r) => self.say(true, trf!("AMDNR removido: {} arquivos; mantidos (alterados): {}", "AMDNR removed: {} files; kept (changed): {}", r.removed.len(), r.kept.join(", "))),
                    Err(e) => self.say(false, format!("{e:#}")),
                }
            }
        });
    }

    fn page_neural(&mut self, ui: &mut egui::Ui) {
        ui.label(tr!("A renderização neural precisa de três coisas. O hub cuida das duas primeiras e confere a terceira.", "Neural rendering needs three things. The hub takes care of the first two and checks the third."));
        ui.add_space(6.0);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.heading(tr!("1. AMDNR ao lado do jogo", "1. AMDNR next to the game"));
            ui.label(tr!("O hub instala o AMDNR da release oficial, já ajustado para não travar placas AMD, e confere esse ajuste sempre que abre uma build.", "The hub installs AMDNR from the official release, already adjusted so it does not crash AMD cards, and checks that setting every time it opens a build."));
            let places = self.places();
            if places.is_empty() {
                ui.label(tr!("Nenhuma build na lista: adicione na página Builds.", "No build on the list: add one on the Builds page."));
            }
            for place in &places {
                self.amdnr_row(ui, place);
            }
        });
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.heading(tr!("2. NeuralHub (o runtime Daniel 0.9)", "2. NeuralHub (the Daniel 0.9 runtime)"));
            match neural::neuralhub_dir() {
                Some(dir) => {
                    let rts = neural::runtimes(&dir);
                    ui.colored_label(egui::Color32::from_rgb(90, 190, 110), trf!("Instalado em {}", "Installed in {}", dir.display()));
                    if !rts.is_empty() {
                        ui.label(trf!("Runtimes: {}", "Runtimes: {}", rts.join(", ")));
                    }
                }
                None => {
                    ui.label(tr!("Não encontrado neste PC.", "Not found on this PC."));
                }
            }
            ui.horizontal(|ui| {
                if ui.button(tr!("⬇ Baixar o instalador do NeuralHub", "⬇ Download the NeuralHub installer")).on_hover_text(tr!("Da release oficial (danielblnc), só com o SHA-256 publicado", "From the official release (danielblnc), only with the published SHA-256")).clicked() {
                    let dir = config::data_dir().join("downloads");
                    self.run(tr!("Baixando o NeuralHub", "Downloading NeuralHub"), move |p| {
                        let path = neural::fetch_neuralhub(&dir, p)?;
                        Ok(vec![trf!("Instalador baixado e conferido: {}", "Installer downloaded and checked: {}", path.display())])
                    });
                    self.neuralhub_setup = None;
                }
                if let Some(setup) = self.neuralhub_setup.clone()
                    && ui.button(tr!("Abrir o instalador", "Open the installer")).clicked()
                {
                    open(&setup.to_string_lossy());
                }
                link(ui, tr!("Página oficial", "Official page"), neural::NEURALHUB_PAGE);
            });
        });
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.heading(tr!("3. nvngx_dlssnr.dll (da NVIDIA)", "3. nvngx_dlssnr.dll (from NVIDIA)"));
            ui.label(tr!("O hub não baixa este arquivo: ele é da NVIDIA e vem de um jogo com DLSS 5. Cópias de sites de DLL já vieram alteradas.", "The hub does not download this file: it belongs to NVIDIA and comes with a game that has DLSS 5. Copies from DLL sites have come altered before."));
            ui.label(tr!("Escolha o arquivo: o hub confere a assinatura digital da NVIDIA e a versão (310.8 ou mais nova). Depois, importe no NeuralHub.", "Choose the file: the hub checks NVIDIA's digital signature and the version (310.8 or newer). Then import it in NeuralHub."));
            if ui.button(tr!("Conferir um nvngx_dlssnr.dll…", "Check an nvngx_dlssnr.dll…")).clicked() {
                self.pick(Pick::Dll, tr!("Escolha o nvngx_dlssnr.dll", "Choose the nvngx_dlssnr.dll"));
            }
            match &self.dll {
                Some(Ok(c)) => {
                    ui.colored_label(egui::Color32::from_rgb(90, 190, 110), trf!("✔ Assinado pela NVIDIA, versão {}. Pode importar no NeuralHub.", "✔ Signed by NVIDIA, version {}. You can import it in NeuralHub.", c.version));
                    ui.label(egui::RichText::new(trf!("Assinante: {}\nSHA-256: {}", "Signer: {}\nSHA-256: {}", c.signer, c.sha)).small().weak());
                }
                Some(Err(e)) => {
                    ui.colored_label(egui::Color32::from_rgb(220, 90, 80), format!("✖ {e}"));
                }
                None => {}
            }
            ui.add_space(4.0);
            ui.label(tr!("Opcionais (o NeuralHub também importa estes, no TechPowerUp):", "Optional (NeuralHub imports these too, on TechPowerUp):"));
            for (file, what, url) in neural::OPTIONAL_DLLS {
                ui.horizontal(|ui| {
                    link(ui, &format!("{what} ({file})"), url);
                });
            }
        });
    }

    fn page_saves(&mut self, ui: &mut egui::Ui) {
        let backups = config::data_dir().join("backups");
        let mut all: Vec<(String, PathBuf)> = Vec::new();
        for place in self.places() {
            for s in place.saves() {
                all.push((place.name.clone(), s));
            }
        }
        ui.label(tr!("Cada build guarda o save numa pasta própria. Aqui dá para fazer backup, copiar o progresso de um para outro, ou deixar todos com o mesmo save.", "Each build keeps its save in its own folder. Here you can back it up, copy progress from one to another, or give them all the same save."));
        ui.horizontal(|ui| {
            if ui.button(tr!("📁 Pasta dos backups", "📁 Backups folder")).clicked() {
                let _ = std::fs::create_dir_all(&backups);
                open(&backups.to_string_lossy());
            }
            if all.len() >= 2
                && ui.button(tr!("🔗 Unificar saves", "🔗 Unify saves")).on_hover_text(tr!("O save mudado por último vai para todas as outras builds; o de cada um fica antes num backup", "The save changed last goes to every other build; each one's own save is backed up first")).clicked()
            {
                let saves = all.clone();
                let to = backups.clone();
                self.run(tr!("Unificando os saves", "Unifying saves"), move |_| saves::unify(&saves, &to));
            }
        });
        ui.label(egui::RichText::new(tr!("Feche todos os jogos antes de copiar ou unificar.", "Close all games before copying or unifying.")).weak());
        ui.add_space(6.0);
        if all.is_empty() {
            ui.label(tr!("Nenhum save encontrado nas builds da lista (eles aparecem depois da primeira vez que você joga).", "No save found in the builds on the list (they appear after the first time you play)."));
            return;
        }
        egui::Grid::new("saves").striped(true).show(ui, |ui| {
            for (name, dir) in &all {
                ui.label(name);
                let when = saves::last_change(dir).and_then(|t| t.elapsed().ok()).map_or("—".to_owned(), |e| trf!("mudado há {}", "changed {} ago", ago(e.as_secs())));
                ui.label(when);
                if ui.button("Backup").clicked() {
                    match saves::backup(dir, &backups, &name.to_ascii_lowercase().replace(' ', "-")) {
                        Ok(b) => self.say(true, trf!("Backup de {name} em {}", "Backup of {name} in {}", b.display())),
                        Err(e) => self.say(false, format!("{e:#}")),
                    }
                }
                if ui.button(tr!("Abrir", "Open")).clicked() {
                    open(&dir.to_string_lossy());
                }
                ui.end_row();
            }
        });
        ui.add_space(8.0);
        let labels: Vec<String> = all.iter().map(|(n, d)| format!("{n} ({})", d.parent().and_then(|p| p.file_name()).and_then(|f| f.to_str()).unwrap_or(""))).collect();
        self.copy_from = self.copy_from.min(all.len() - 1);
        self.copy_to = self.copy_to.min(all.len() - 1);
        ui.horizontal(|ui| {
            ui.label(tr!("Copiar o save de", "Copy the save from"));
            egui::ComboBox::from_id_salt("from").selected_text(&labels[self.copy_from]).show_index(ui, &mut self.copy_from, labels.len(), |i| labels[i].clone());
            ui.label(tr!("para", "to"));
            egui::ComboBox::from_id_salt("to").selected_text(&labels[self.copy_to]).show_index(ui, &mut self.copy_to, labels.len(), |i| labels[i].clone());
            if ui.add_enabled(self.copy_from != self.copy_to, egui::Button::new(tr!("Copiar", "Copy"))).clicked() {
                let (from, (to_name, to)) = (all[self.copy_from].1.clone(), all[self.copy_to].clone());
                let to_b = backups.clone();
                self.run(tr!("Copiando o save", "Copying the save"), move |_| {
                    let (kept, n) = saves::transfer(&from, &to, &to_b, &to_name)?;
                    Ok(vec![trf!("{n} arquivos copiados para {to_name}; o save antigo dele ficou em {}", "{n} files copied to {to_name}; its old save was kept in {}", kept.display())])
                });
            }
        });
    }

    fn page_performance(&mut self, ui: &mut egui::Ui) {
        self.which_port(ui);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button(tr!("⟳ Ler os logs de novo", "⟳ Read the logs again")).clicked() {
                self.read_runs();
            }
            ui.label(egui::RichText::new(tr!("A última vez que cada build rodou, só o tempo no mundo do jogo (menus e carregamento ficam de fora).", "The last time each build ran, counting only time in the game world (menus and loading are left out).")).weak());
        });
        if !self.heavy.is_empty() {
            ui.colored_label(
                egui::Color32::from_rgb(230, 170, 40),
                trf!("Abertos agora: {}. Navegador com stream pesa no processador; para comparar builds, feche antes de testar.", "Open now: {}. A browser with a stream weighs on the processor; to compare builds, close it before testing.", self.heavy.join(", ")),
            );
        }
        ui.add_space(6.0);
        egui::Grid::new("runs").striped(true).min_col_width(70.0).show(ui, |ui| {
            for h in ["Build", tr!("Placa vista pelo jogo", "Card seen by the game"), tr!("Minutos", "Minutes"), tr!("FPS médio", "Average FPS"), tr!("10% piores", "Worst 10%"), tr!("Travadas > 250 ms", "Hitches > 250 ms"), tr!("Pior", "Worst"), ""] {
                ui.strong(h);
            }
            ui.end_row();
            let runs = self.runs.clone();
            for (name, log, run) in &runs {
                ui.label(name);
                let card = run.card.clone().unwrap_or_else(|| "—".to_owned());
                if run.sees_nvidia() {
                    ui.colored_label(egui::Color32::from_rgb(220, 90, 80), format!("{card} ⚠")).on_hover_text(tr!("Numa placa AMD, o jogo viu uma NVIDIA: o AMDNR desta build precisa de ajuste. Abra a build pelo hub ou use Ajustar na página Renderização neural.", "On an AMD card, the game saw an NVIDIA one: this build's AMDNR needs adjusting. Open the build through the hub or use Adjust on the Neural rendering page."));
                } else {
                    ui.label(card);
                }
                let f = |v: Option<f64>| v.map_or("—".to_owned(), |x| format!("{x:.1}"));
                ui.label(format!("{:.1}", run.minutes()));
                ui.label(f(run.average()));
                ui.label(f(run.low()));
                ui.label(run.hitches.len().to_string());
                ui.label(run.worst_hitch().map_or("—".to_owned(), |w| format!("{:.1} s", w / 1000.0)));
                match log {
                    Some(l) => {
                        if ui.small_button(tr!("Abrir log", "Open log")).clicked() {
                            open(&l.to_string_lossy());
                        }
                    }
                    None => {
                        ui.label(tr!("sem log", "no log"));
                    }
                }
                ui.end_row();
            }
        });
    }

    /// "Qual port usar?": the card against what each port supports, and the best run measured.
    fn which_port(&mut self, ui: &mut egui::Ui) {
        let cards = advice::cards();
        let (name, vram) = cards.first().cloned().unwrap_or_else(|| (tr!("placa não identificada", "unknown card").to_owned(), 0.0));
        let card = advice::classify(&name);
        let amd_pc = cards.iter().any(|(n, _)| n.to_ascii_uppercase().contains("RADEON") || n.to_ascii_uppercase().contains("AMD"));
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.heading(tr!("Qual build usar neste PC?", "Which build to use on this PC?"));
            ui.label(trf!("Placa: {name}{}", "Card: {name}{}", if vram > 0.0 { format!(" ({vram:.0} GB)") } else { String::new() }));
            let (ports, notes) = advice::for_card(card, vram, pc::memory_gb().0);
            if ports.is_empty() {
                ui.label(tr!("Nenhuma build da lista diz suportar esta placa.", "No build on the list says it supports this card."));
            }
            for (i, (port, why)) in ports.iter().enumerate() {
                let line = format!("{}. {port}: {why}", i + 1);
                if i == 0 {
                    ui.strong(line);
                } else {
                    ui.label(line);
                }
            }
            for n in notes {
                ui.colored_label(egui::Color32::from_rgb(230, 170, 40), n);
            }
            match advice::best_measured(&self.runs, amd_pc) {
                Some((port, fps)) => {
                    ui.colored_label(egui::Color32::from_rgb(90, 190, 110), trf!("Medido neste PC: {port} rodou melhor ({fps:.1} fps de média no mundo do jogo).", "Measured on this PC: {port} ran best ({fps:.1} fps on average in the game world)."));
                    ui.label(egui::RichText::new(tr!("Compare com as mesmas configurações e na mesma cena; com navegador ou stream aberto, os números caem.", "Compare with the same settings and in the same scene; with a browser or stream open, the numbers drop.")).weak());
                }
                None => {
                    ui.label(egui::RichText::new(tr!("Jogue uns 5 minutos em cada build que quiser comparar: o hub lê os logs e mostra qual rodou melhor aqui.", "Play about 5 minutes in each build you want to compare: the hub reads the logs and shows which ran best here.")).weak());
                }
            }
        });
    }

    fn page_pc(&mut self, ui: &mut egui::Ui) {
        let (ram, limit) = pc::memory_gb();
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.heading(tr!("Arquivo de paginação", "Page file"));
            ui.label(trf!("RAM: {ram:.0} GB. Limite de memória do Windows (RAM + arquivo de paginação): {limit:.0} GB.", "RAM: {ram:.0} GB. Windows memory limit (RAM + page file): {limit:.0} GB."));
            ui.label(egui::RichText::new(tr!("O hub só lê esses números; não muda nada no Windows.", "The hub only reads these numbers; it changes nothing in Windows.")).weak());
            let advice = pc::page_file_advice(ram, limit);
            // The size to set: what the check asks for, or, where there is room already, what it
            // would ask for on this RAM (for someone who wants to check by hand).
            let mb = advice.or_else(|| pc::page_file_advice(ram, 0.0)).unwrap_or(32768);
            match advice {
                Some(_) => {
                    ui.colored_label(
                        egui::Color32::from_rgb(230, 170, 40),
                        trf!("Pouco para as builds. Coloque um arquivo de paginação fixo de {mb} MB ({} GB): veja o porquê e o passo a passo abaixo.", "Too little for the builds. Set a fixed page file of {mb} MB ({} GB): see why and the steps below.", mb / 1024),
                    );
                }
                None => {
                    ui.colored_label(egui::Color32::from_rgb(90, 190, 110), tr!("OK: há folga de memória para as builds. Não precisa mudar nada.", "OK: there is spare memory for the builds. Nothing to change."));
                }
            }
            egui::CollapsingHeader::new(tr!("Por que isso importa?", "Why does this matter?")).default_open(advice.is_some()).show(ui, |ui| {
                ui.label(tr!("• Enquanto você joga, a build guarda na memória os shaders que já traduziu para a sua placa, para não precisar traduzir de novo.", "• While you play, the build keeps in memory the shaders it already translated for your card, so it does not have to translate them again."));
                ui.label(tr!("• O Windows só deixa os programas usarem, ao todo, a RAM mais o arquivo de paginação. No automático, o Windows costuma deixar esse arquivo pequeno (5 GB num PC de 32 GB) e só aumenta quando a memória já acabou.", "• Windows only lets programs use, in total, the RAM plus the page file. On automatic, Windows tends to keep that file small (5 GB on a 32 GB PC) and only grows it once memory has already run out."));
                ui.label(tr!("• Quando a memória está acabando, a build para de guardar shaders e precisa refazê-los: cada vez, o jogo trava de 1 a 3 segundos. Num PC com pouca RAM, o jogo pode até fechar sozinho por falta de memória.", "• When memory is running out, the build stops keeping shaders and has to redo them: each time, the game freezes for 1 to 3 seconds. On a PC with little RAM, the game can even close by itself for lack of memory."));
                ui.label(tr!("• Num PC de teste (32 GB de RAM): com o arquivo automático de 5 GB, travadas de até 3,8 s; com um arquivo fixo de 32 GB, as travadas de segundos sumiram.", "• On a test PC (32 GB of RAM): with the automatic 5 GB file, freezes of up to 3.8 s; with a fixed 32 GB file, the freezes of several seconds were gone."));
                ui.label(tr!("• Não deixa o PC mais lento: o Windows só usa o arquivo quando a RAM aperta. Também não aumenta o FPS; ele evita as travadas longas.", "• It does not make the PC slower: Windows only uses the file when RAM gets tight. It does not raise FPS either; it prevents the long freezes."));
            });
            egui::CollapsingHeader::new(tr!("Como fazer (passo a passo)", "How to do it (step by step)")).default_open(advice.is_some()).show(ui, |ui| {
                ui.label(trf!("Você vai precisar de {} GB livres no disco escolhido.", "You will need {} GB free on the chosen disk.", mb / 1024));
                if ui.button(tr!("1. Abrir as Opções de desempenho do Windows", "1. Open Windows Performance Options")).clicked() {
                    let _ = std::process::Command::new("SystemPropertiesPerformance.exe").spawn();
                }
                ui.label(tr!("2. Na aba Avançado, em Memória virtual, clique em Alterar…", "2. On the Advanced tab, under Virtual memory, click Change…"));
                ui.label(tr!("3. Desmarque \"Gerenciar automaticamente o tamanho do arquivo de paginação de todas as unidades\".", "3. Untick \"Automatically manage paging file size for all drives\"."));
                ui.label(tr!("4. Selecione o disco C: (ou o SSD/NVMe mais rápido que tiver espaço livre).", "4. Select drive C: (or the fastest SSD/NVMe with free space)."));
                ui.label(tr!("5. Marque \"Tamanho personalizado\" e digite o mesmo número nos dois campos:", "5. Tick \"Custom size\" and type the same number in both fields:"));
                ui.horizontal(|ui| {
                    ui.label(trf!("    Tamanho inicial (MB): {mb}    Tamanho máximo (MB): {mb}", "    Initial size (MB): {mb}    Maximum size (MB): {mb}"));
                    if ui.small_button(tr!("Copiar número", "Copy number")).clicked() {
                        ui.ctx().copy_text(mb.to_string());
                        self.say(true, trf!("{mb} copiado.", "{mb} copied."));
                    }
                });
                ui.label(tr!("6. Clique em Definir e depois em OK.", "6. Click Set and then OK."));
                ui.label(tr!("7. Reinicie o PC quando o Windows pedir.", "7. Restart the PC when Windows asks."));
                ui.label(trf!("8. Volte aqui: o limite deve aparecer perto de {:.0} GB.", "8. Come back here: the limit should show close to {:.0} GB.", ram + mb as f64 / 1024.0));
                ui.label(egui::RichText::new(tr!("Prefira SSD ou NVMe. Num HD mecânico também funciona e evita o jogo fechar, mas quando o Windows usar o arquivo de verdade, pode travar bastante.", "Prefer an SSD or NVMe. A hard disk works too and keeps the game from closing, but when Windows really uses the file, it can stutter a lot.")).weak());
            });
        });
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.heading(tr!("Antes de jogar ou testar", "Before playing or testing"));
            ui.label(tr!("• Feche o navegador (principalmente streams), o OBS e launchers que não estiver usando.", "• Close the browser (streams above all), OBS and launchers you are not using."));
            ui.label(tr!("• No AMD Adrenalin, deixe Desempenho → Ajuste em Padrão: o \"Favor Efficiency\" ou undervolt podem travar a placa.", "• In AMD Adrenalin, leave Performance → Tuning on Default: \"Favor Efficiency\" or an undervolt can crash the card."));
            ui.label(tr!("• Use o mesmo save e a mesma cena para comparar builds (página Saves).", "• Use the same save and the same scene to compare builds (Saves page)."));
        });
        self.open_programs(ui);
    }
}

impl Hub {
    /// The programs of [`pc::HEAVY`] running now, each with a box and a button to close it.
    fn open_programs(&mut self, ui: &mut egui::Ui) {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.heading(tr!("Programas abertos", "Open programs"));
                if ui.button(tr!("⟳ Ver de novo", "⟳ Check again")).clicked() {
                    self.heavy = pc::heavy_running();
                    self.asked.retain(|p| self.heavy.contains(p));
                }
            });
            ui.label(egui::RichText::new(
                tr!("Só programas que pesam no jogo (navegadores, OBS, Discord, launchers…). Nada do Windows nem do driver da placa entra nesta lista.", "Only programs that weigh on the game (browsers, OBS, Discord, launchers…). Nothing from Windows or the graphics driver goes on this list."),
            ).weak());
            if self.heavy.is_empty() {
                ui.label(tr!("Nenhum desses programas está aberto agora.", "None of these programs is open now."));
                return;
            }
            ui.colored_label(
                egui::Color32::from_rgb(230, 170, 40),
                tr!("Salve o que estiver fazendo antes: fechar o navegador fecha todas as abas, e o que não foi salvo pode se perder.", "Save what you are doing first: closing the browser closes all its tabs, and anything unsaved can be lost."),
            );
            let heavy = self.heavy.clone();
            let mut close: Vec<(&'static str, bool)> = Vec::new();
            egui::Grid::new("abertos").num_columns(3).spacing([12.0, 4.0]).show(ui, |ui| {
                for name in &heavy {
                    let mut marked = !self.keep.contains(name);
                    if ui.checkbox(&mut marked, *name).changed() {
                        if marked {
                            self.keep.remove(name);
                        } else {
                            self.keep.insert(name);
                        }
                    }
                    if ui.button(tr!("Fechar", "Close")).on_hover_text(tr!("Pede para o programa fechar, como clicar no X", "Asks the program to close, like clicking the X")).clicked() {
                        close.push((name, false));
                    }
                    if self.asked.contains(name) {
                        if ui.button(tr!("Forçar", "Force")).on_hover_text(tr!("Ainda aberto: encerra na hora, sem salvar", "Still open: ends it right away, without saving")).clicked() {
                            close.push((name, true));
                        }
                    } else {
                        ui.label("");
                    }
                    ui.end_row();
                }
            });
            ui.add_space(4.0);
            let marked: Vec<&'static str> = heavy.iter().copied().filter(|n| !self.keep.contains(n)).collect();
            if ui.add_enabled(!marked.is_empty(), egui::Button::new(trf!("Fechar os marcados ({})", "Close the ticked ones ({})", marked.len()))).clicked() {
                close.extend(marked.into_iter().map(|n| (n, false)));
            }
            for (name, force) in close {
                match pc::close(name, force) {
                    Ok(()) => {
                        self.asked.insert(name);
                        self.say(true, format!("{name}: {}", if force { "encerrado." } else { tr!("pedido para fechar.", "asked to close.") }));
                    }
                    Err(e) => self.say(false, trf!("{name}: não deu para fechar ({e})", "{name}: could not close ({e})")),
                }
                self.rescan_at = Some(std::time::Instant::now() + std::time::Duration::from_secs(4));
            }
        });
    }
}

/// A link: blue underlined text that opens `url` in the default browser.
fn link(ui: &mut egui::Ui, text: &str, url: &str) {
    let label = egui::RichText::new(text).underline().color(ui.visuals().hyperlink_color);
    if ui.add(egui::Label::new(label).sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(url).clicked() {
        util::open_url(url);
    }
}

fn ago(secs: u64) -> String {
    match secs {
        0..120 => tr!("instantes", "moments").to_owned(),
        120..7200 => format!("{} min", secs / 60),
        7200..172_800 => format!("{} h", secs / 3600),
        _ => trf!("{} dias", "{} days", secs / 86_400),
    }
}

impl eframe::App for Hub {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let ctx = &ctx;
        if !self.config.accepted {
            egui::CentralPanel::default().show(ui, |ui| {
                ui.horizontal(|ui| self.language(ui));
                ui.add_space(20.0);
                ui.heading(egui::RichText::new(tr!("Build Hub: leia antes de usar", "Build Hub: read before using")).size(26.0));
                ui.add_space(10.0);
                for line in notice() {
                    ui.label(egui::RichText::new(format!("•  {line}")).size(16.0));
                    ui.add_space(4.0);
                }
                ui.add_space(8.0);
                ui.strong(egui::RichText::new(tr!("Use por sua conta e risco.", "Use at your own risk.")).size(16.0));
                ui.add_space(14.0);
                if ui.button(egui::RichText::new(tr!("  Entendi e aceito  ", "  I understand and accept  ")).size(18.0)).clicked() {
                    self.config.accepted = true;
                    self.save_config();
                }
            });
            return;
        }
        if let Some(rx) = &self.picking
            && let Ok((what, path)) = rx.try_recv()
        {
            self.picking = None;
            if let Some(path) = path {
                self.picked(what, path);
            }
        }
        if let Some(task) = &self.task
            && let Ok(result) = task.done.try_recv()
        {
            let label = task.label.clone();
            self.task = None;
            match result {
                Ok(lines) => {
                    for l in &lines {
                        if let Some(p) = l.strip_prefix(tr!("Instalador baixado e conferido: ", "Installer downloaded and checked: ")).or_else(|| l.strip_prefix("Installer downloaded and checked: ")) {
                            self.neuralhub_setup = Some(PathBuf::from(p));
                        }
                    }
                    lines.into_iter().for_each(|l| self.say(true, l));
                }
                Err(e) => self.say(false, format!("{label}: {e}")),
            }
            self.read_runs();
        }
        if let Some(at) = self.rescan_at
            && std::time::Instant::now() >= at
        {
            self.rescan_at = None;
            self.heavy = pc::heavy_running();
            self.asked.retain(|p| self.heavy.contains(p));
        }
        if self.task.is_some() || self.picking.is_some() || self.rescan_at.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }

        egui::Panel::top("tabs").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Build Hub");
                ui.separator();
                for (page, name) in [(Page::Ports, "Builds"), (Page::Neural, tr!("Renderização neural", "Neural rendering")), (Page::Saves, "Saves"), (Page::Map, tr!("Mapa", "Map")), (Page::Performance, tr!("Desempenho", "Performance")), (Page::Pc, "PC")] {
                    ui.selectable_value(&mut self.page, page, name);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| self.language(ui));
            });
        });
        egui::Panel::bottom("status").resizable(true).default_size(110.0).show(ui, |ui| {
            if let Some(task) = &self.task {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(task.progress.lock().map(|p| p.clone()).unwrap_or_default());
                });
            }
            egui::ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
                for (ok, m) in &self.messages {
                    if *ok {
                        ui.label(m);
                    } else {
                        ui.colored_label(egui::Color32::from_rgb(220, 90, 80), m);
                    }
                }
            });
        });
        egui::CentralPanel::default().show(ui, |ui| {
            if self.page == Page::Map {
                self.page_map(ui);
                return;
            }
            egui::ScrollArea::vertical().show(ui, |ui| match self.page {
                Page::Ports => self.page_ports(ui),
                Page::Neural => self.page_neural(ui),
                Page::Saves => self.page_saves(ui),
                Page::Performance => self.page_performance(ui),
                Page::Pc => self.page_pc(ui),
                Page::Map => {}
            });
        });
    }
}
