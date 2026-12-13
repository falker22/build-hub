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

mod advice;
mod amdnr;
mod config;
mod dialogs;
mod logs;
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
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Ports,
    Neural,
    Saves,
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
}

/// What the person reads, and accepts, the first time the hub opens; also kept on the first page.
const NOTICE: [&str; 6] = [
    "O Build Hub não é dono de nenhuma das builds da lista. Cada uma é do seu próprio autor; o hub só baixa da página oficial dela no GitHub.",
    "Não temos nenhuma responsabilidade pelas builds: nem pelo que fazem no seu PC, nem por travamentos, perda de save, arquivos estragados ou qualquer outro problema.",
    "Nem todas as builds foram testadas. Só as marcadas \"testada\" foram usadas num PC de verdade; as outras entraram na lista pela leitura do código e da página delas.",
    "Conferimos que cada build publica o código-fonte e não manda baixar de fora do GitHub, mas isso não garante que ela seja segura nem que funcione.",
    "O hub não traz nenhum arquivo do jogo nem da NVIDIA: você precisa da sua própria cópia do jogo.",
    "Faça backup dos seus saves antes de testar uma build nova (página Saves).",
];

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
        let mut hub = Hub {
            page: Page::Ports,
            config: config::load(),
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

    fn save_config(&mut self) {
        if let Err(e) = config::save(&self.config) {
            self.say(false, format!("Não deu para salvar buildhub.ini: {e}"));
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
                Pick::Install(..) => dialogs::pick_folder(&title, "", true),
                _ => dialogs::pick_folder(&title, "", false),
            };
            let _ = tx.send((what, path));
        });
        self.picking = Some(rx);
    }

    fn picked(&mut self, what: Pick, path: PathBuf) {
        match what {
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
                    self.say(false, format!("{} não está vazia: escolha uma pasta nova (o hub não mistura instalações).", path.display()));
                    return;
                }
                self.config.ports.insert(id.to_owned(), path.clone());
                self.save_config();
                let tag = release.tag.clone();
                self.run(&format!("Instalando {tag}"), move |p| {
                    let dir = releases::install(&release, &path, p)?;
                    Ok(vec![format!("{tag} instalado e conferido (SHA-256) em {}", dir.display())])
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
                Ok(true) => self.say(true, format!("{}: Dxgi voltou para false no OptiScaler.ini (o disfarce de NVIDIA trava a placa AMD).", place.name)),
                Ok(false) => {}
                Err(e) => self.say(false, format!("{}: não deu para corrigir o OptiScaler.ini: {e}", place.name)),
            }
        }
        let Some(launcher) = place.launcher().or_else(|| place.game()) else {
            self.say(false, format!("{}: nenhum launcher encontrado em {}", place.name, place.root.display()));
            return;
        };
        let dir = launcher.parent().map(Path::to_owned).unwrap_or_default();
        match std::process::Command::new(&launcher).current_dir(dir).spawn() {
            Ok(_) => self.say(true, format!("{} aberto.", place.name)),
            Err(e) => self.say(false, format!("{}: não abriu ({e})", place.name)),
        }
    }

    // -----------------------------------------------------------------------------------------
    // Pages.

    fn page_ports(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new(egui::RichText::new("⚠ Aviso: as builds são de outros autores, não temos responsabilidade por elas e nem todas foram testadas").color(egui::Color32::from_rgb(230, 170, 40)))
            .id_salt("aviso")
            .show(ui, |ui| {
                for line in NOTICE {
                    ui.label(format!("•  {line}"));
                }
                ui.strong("Use por sua conta e risco.");
            });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button("🔍 Procurar builds instaladas").on_hover_text("Área de Trabalho, Downloads, Documentos e C:\\Games").clicked() {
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
                self.say(true, format!("Procura terminada: {added} build(s) nova(s) na lista."));
            }
            if ui.button("➕ Adicionar build pela pasta").clicked() {
                self.pick(Pick::Custom, "A pasta da build (onde estão o launcher e o jogo)");
            }
            if ui.button("⟳ Ver versões novas").on_hover_text("Das builds da lista abaixo (AMD ou NVIDIA)").clicked() {
                let latest = self.latest.clone();
                let brand = self.brand;
                self.run("Perguntando ao GitHub", move |_| {
                    let mut said = Vec::new();
                    for p in PORTS.iter().filter(|p| p.gpu.listed_for(brand)) {
                        let r = releases::latest(p).map_err(|e| format!("{e:#}"));
                        said.push(match &r {
                            Ok(rel) => format!("{}: versão mais nova {}", p.name, rel.tag),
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
            ui.label(egui::RichText::new("Builds para:").strong());
            for (b, label) in [(Gpu::Amd, "  AMD Radeon  "), (Gpu::Nvidia, "  NVIDIA GeForce  ")] {
                if ui.selectable_label(self.brand == b, egui::RichText::new(label).heading()).clicked() {
                    self.brand = b;
                }
            }
        });
        ui.label(egui::RichText::new("As builds que rodam nas duas aparecem nas duas listas.").weak());
        ui.add_space(4.0);
        let brand = self.brand;
        let rank = |p: &ports::Port| picks.iter().position(|n| *n == p.name).unwrap_or(usize::MAX);
        let mut shown: Vec<&'static ports::Port> = PORTS.iter().filter(|p| p.gpu.listed_for(brand)).collect();
        shown.sort_by_key(|p| rank(p));
        let installed: Vec<&'static ports::Port> = shown.iter().copied().filter(|p| self.config.ports.contains_key(p.id)).collect();
        let missing: Vec<&'static ports::Port> = shown.iter().copied().filter(|p| !self.config.ports.contains_key(p.id)).collect();
        let customs: Vec<(String, PathBuf)> = self.config.custom.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        if !installed.is_empty() || !customs.is_empty() {
            ui.heading("Instaladas neste PC");
        }
        for port in installed {
            self.known_card(ui, port, rank(port));
        }
        for (name, dir) in customs {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.heading(&name);
                ui.label(egui::RichText::new("Adicionada pela pasta. O hub não baixa esta build: atualize pelo launcher dela.").weak());
                let place = Place::custom(name.clone(), dir);
                self.place_lines(ui, &place, None);
                if ui.button("Tirar da lista").clicked() {
                    self.config.custom.remove(&name);
                    self.save_config();
                }
            });
        }
        if !missing.is_empty() {
            ui.add_space(10.0);
            ui.heading("Não instaladas");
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
                ui.heading("Qual build para o seu PC?");
                if ui.button("Usar a deste PC").on_hover_text("Lê a placa, a memória de vídeo e a RAM deste computador").clicked() {
                    self.use_this_pc();
                }
            });
            ui.label(egui::RichText::new("Escolha a configuração (a de outro PC também serve) e veja as builds indicadas.").weak());
            egui::Grid::new("filtro").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                ui.label("Placa de vídeo");
                egui::ComboBox::from_id_salt("placa").width(320.0).selected_text(self.pick_card.label()).show_ui(ui, |ui| {
                    for (card, label) in advice::CHOICES {
                        if ui.selectable_value(&mut self.pick_card, card, label).clicked()
                            && let Some(b) = card.brand()
                        {
                            self.brand = b;
                        }
                    }
                });
                ui.end_row();
                ui.label("Memória de vídeo");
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
                    ui.colored_label(egui::Color32::from_rgb(90, 190, 110), egui::RichText::new(format!("★ Recomendada: {name}")).heading());
                    ui.label(*why);
                }
                None => {
                    ui.label("Nenhuma build da lista diz suportar esta placa.");
                }
            }
            if list.len() > 1 {
                let rest: Vec<String> = list.iter().skip(1).map(|(n, _)| (*n).to_owned()).collect();
                ui.label(format!("Também indicadas, nesta ordem: {}", rest.join(", ")));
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
                        ui.colored_label(egui::Color32::from_rgb(90, 190, 110), "★ Recomendada");
                    }
                    usize::MAX => {}
                    n => {
                        ui.label(egui::RichText::new(format!("indicada nº {}", n + 1)).weak());
                    }
                }
                if ports::tested(port) {
                    ui.colored_label(egui::Color32::from_rgb(90, 190, 110), "✔ testada").on_hover_text("Usada num PC de verdade (RX 9070 XT) durante o desenvolvimento do hub");
                } else {
                    ui.label(egui::RichText::new("não testada").weak()).on_hover_text("Entrou na lista pela leitura do código e da página dela; ninguém do hub rodou");
                }
                if port.gpu == Gpu::Both {
                    ui.label(egui::RichText::new("AMD e NVIDIA").weak());
                }
                link(ui, "GitHub", &format!("https://github.com/{}", port.repo));
                if let Some(Ok(rel)) = &latest
                    && rel.downloads > 0
                {
                    ui.label(format!("⬇ {} downloads", thousands(rel.downloads))).on_hover_text("Do pacote do Windows, todas as versões somadas (contado pelo GitHub)");
                }
            });
            ui.label(egui::RichText::new(port.note).weak());
            match &folder {
                Some(dir) => {
                    let place = Place::known(port, dir.clone());
                    self.place_lines(ui, &place, latest.as_ref());
                }
                None => {
                    if let Some(Ok(rel)) = &latest {
                        ui.label(format!("Versão mais nova: {}", rel.tag));
                    } else if let Some(Err(e)) = &latest {
                        ui.colored_label(egui::Color32::from_rgb(220, 90, 80), e);
                    }
                }
            }
            ui.horizontal(|ui| {
                if ui.button("Escolher pasta…").on_hover_text("Uma instalação que você já tem").clicked() {
                    self.pick(Pick::Folder(port.id), &format!("A pasta do {}", port.name));
                }
                if let Some(Ok(rel)) = &latest
                    && ui.button(format!("⬇ Baixar {} numa pasta nova…", rel.tag)).on_hover_text(format!("{}: baixa do GitHub e confere o SHA-256", rel.asset)).clicked()
                {
                    self.pick(Pick::Install(rel.clone(), port.id), &format!("Uma pasta NOVA e vazia para o {} {}", port.name, rel.tag));
                }
                if latest.is_none() && folder.is_none() {
                    ui.label(egui::RichText::new("Clique em \"Ver versões novas\" para poder baixar.").weak());
                }
                if folder.is_some() && ui.button("Tirar da lista").clicked() {
                    self.config.ports.remove(port.id);
                    self.save_config();
                }
            });
        });
    }

    /// A build's folder, version and buttons.
    fn place_lines(&mut self, ui: &mut egui::Ui, place: &Place, latest: Option<&Result<releases::Release, String>>) {
        ui.label(format!("Pasta: {}", place.root.display()));
        if let Some(tag) = releases::installed_tag(&place.root) {
            let newer = latest.and_then(|l| l.as_ref().ok()).filter(|r| r.tag != tag);
            match newer {
                Some(r) => ui.colored_label(egui::Color32::from_rgb(230, 170, 40), format!("Instalado pelo hub: {tag}. Versão nova: {} (atualize pelo launcher da build).", r.tag)),
                None => ui.label(format!("Instalado pelo hub: {tag}")),
            };
        }
        if let Some(Err(e)) = latest {
            ui.colored_label(egui::Color32::from_rgb(220, 90, 80), e);
        }
        if place.port.is_some_and(|p| p.id.starts_with("aura")) && place.root.join("configure.cmd").is_file() {
            ui.horizontal(|ui| {
                ui.label("AURA: rode o configure.cmd uma vez e informe a pasta do game_scarlett_master.exe.");
                if ui.small_button("Abrir configure.cmd").clicked() {
                    let _ = std::process::Command::new(place.root.join("configure.cmd")).current_dir(&place.root).spawn();
                }
            });
        }
        let game_dir = place.game_dir();
        match (&game_dir, game_dir.as_deref().and_then(dxgi_of)) {
            (None, _) => {
                ui.colored_label(egui::Color32::from_rgb(220, 90, 80), "Jogo não encontrado nessa pasta (vodka.exe, whiskey.exe, clancy.exe…).");
            }
            // An OptiScaler that tells the game the card is NVIDIA's: AMD cards hang in VODKA
            // and its forks. Said here only when it is so; the hub sets it back when it opens
            // the build.
            (Some(_), Some(v)) if !v.eq_ignore_ascii_case("false") => {
                ui.colored_label(egui::Color32::from_rgb(220, 90, 80), format!("O OptiScaler/AMDNR desta pasta está com Dxgi = {v}: o jogo vê uma placa NVIDIA e uma AMD trava. O hub corrige ao abrir."));
            }
            _ => {}
        }
        ui.horizontal(|ui| {
            if ui.button("▶ Abrir").on_hover_text("Abre o launcher da build").clicked() {
                self.launch(place);
            }
            if ui.button("📁 Pasta").clicked() {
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
                None => ui.label(format!("• {}: sem AMDNR", place.name)),
                Some(v) if v.eq_ignore_ascii_case("false") => ui.colored_label(egui::Color32::from_rgb(90, 190, 110), format!("• {}: AMDNR ok (Dxgi = false)", place.name)),
                Some(v) => ui.colored_label(egui::Color32::from_rgb(220, 90, 80), format!("• {}: AMDNR com Dxgi = {v}", place.name)),
            };
            if state.is_none() {
                if place.port.is_some_and(|p| p.id != "clancy" && p.id != "aura") && ui.small_button("Instalar AMDNR").on_hover_text("Da release oficial (3zwr1), com SHA-256 conferido e Dxgi = false").clicked() {
                    self.run("Instalando o AMDNR", move |p| amdnr::install(&dir, p));
                }
                if place.port.is_some_and(|p| p.id == "clancy") {
                    ui.label(egui::RichText::new("(no Clancy, instale pela página Mods do launcher dele)").weak());
                }
                return;
            }
            if state.as_deref().is_some_and(|v| !v.eq_ignore_ascii_case("false")) && ui.small_button("Corrigir Dxgi = false").clicked() {
                match fix_dxgi(&dir) {
                    Ok(_) => self.say(true, format!("{}: Dxgi = false salvo.", place.name)),
                    Err(e) => self.say(false, format!("{}: {e}", place.name)),
                }
            }
            if amdnr::state(&dir).manifest.version.is_some() && ui.small_button("Remover AMDNR").clicked() {
                match amdnr::remove(&dir) {
                    Ok(r) => self.say(true, format!("AMDNR removido: {} arquivos; mantidos (alterados): {}", r.removed.len(), r.kept.join(", "))),
                    Err(e) => self.say(false, format!("{e:#}")),
                }
            }
        });
    }

    fn page_neural(&mut self, ui: &mut egui::Ui) {
        ui.label("A renderização neural precisa de três coisas. O hub cuida das duas primeiras e confere a terceira.");
        ui.add_space(6.0);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.heading("1. AMDNR ao lado do jogo, com Dxgi = false");
            ui.label("Com Dxgi = true, o jogo vê uma placa NVIDIA, e a VODKA e as builds feitas sobre ela travam a placa AMD. O hub instala com Dxgi = false e confere de novo sempre que abre uma build.");
            let places = self.places();
            if places.is_empty() {
                ui.label("Nenhuma build na lista: adicione na página Builds.");
            }
            for place in &places {
                self.amdnr_row(ui, place);
            }
        });
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.heading("2. NeuralHub (o runtime Daniel 0.9)");
            match neural::neuralhub_dir() {
                Some(dir) => {
                    let rts = neural::runtimes(&dir);
                    ui.colored_label(egui::Color32::from_rgb(90, 190, 110), format!("Instalado em {}", dir.display()));
                    if !rts.is_empty() {
                        ui.label(format!("Runtimes: {}", rts.join(", ")));
                    }
                }
                None => {
                    ui.label("Não encontrado neste PC.");
                }
            }
            ui.horizontal(|ui| {
                if ui.button("⬇ Baixar o instalador do NeuralHub").on_hover_text("Da release oficial (danielblnc), só com o SHA-256 publicado").clicked() {
                    let dir = config::data_dir().join("downloads");
                    self.run("Baixando o NeuralHub", move |p| {
                        let path = neural::fetch_neuralhub(&dir, p)?;
                        Ok(vec![format!("Instalador baixado e conferido: {}", path.display())])
                    });
                    self.neuralhub_setup = None;
                }
                if let Some(setup) = self.neuralhub_setup.clone()
                    && ui.button("Abrir o instalador").clicked()
                {
                    open(&setup.to_string_lossy());
                }
                link(ui, "Página oficial", neural::NEURALHUB_PAGE);
            });
        });
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.heading("3. nvngx_dlssnr.dll (da NVIDIA)");
            ui.label("O hub não baixa este arquivo: ele é da NVIDIA e vem de um jogo com DLSS 5. Cópias de sites de DLL já vieram alteradas.");
            ui.label("Escolha o arquivo: o hub confere a assinatura digital da NVIDIA e a versão (310.8 ou mais nova). Depois, importe no NeuralHub.");
            if ui.button("Conferir um nvngx_dlssnr.dll…").clicked() {
                self.pick(Pick::Dll, "Escolha o nvngx_dlssnr.dll");
            }
            match &self.dll {
                Some(Ok(c)) => {
                    ui.colored_label(egui::Color32::from_rgb(90, 190, 110), format!("✔ Assinado pela NVIDIA, versão {}. Pode importar no NeuralHub.", c.version));
                    ui.label(egui::RichText::new(format!("Assinante: {}\nSHA-256: {}", c.signer, c.sha)).small().weak());
                }
                Some(Err(e)) => {
                    ui.colored_label(egui::Color32::from_rgb(220, 90, 80), format!("✖ {e}"));
                }
                None => {}
            }
            ui.add_space(4.0);
            ui.label("Opcionais (o NeuralHub também importa estes, no TechPowerUp):");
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
        ui.label("Cada build guarda o save numa pasta própria. Aqui dá para fazer backup, copiar o progresso de um para outro, ou deixar todos com o mesmo save.");
        ui.horizontal(|ui| {
            if ui.button("📁 Pasta dos backups").clicked() {
                let _ = std::fs::create_dir_all(&backups);
                open(&backups.to_string_lossy());
            }
            if all.len() >= 2
                && ui.button("🔗 Unificar saves").on_hover_text("O save mudado por último vai para todas as outras builds; o de cada um fica antes num backup").clicked()
            {
                let saves = all.clone();
                let to = backups.clone();
                self.run("Unificando os saves", move |_| saves::unify(&saves, &to));
            }
        });
        ui.label(egui::RichText::new("Feche todos os jogos antes de copiar ou unificar.").weak());
        ui.add_space(6.0);
        if all.is_empty() {
            ui.label("Nenhum save encontrado nas builds da lista (eles aparecem depois da primeira vez que você joga).");
            return;
        }
        egui::Grid::new("saves").striped(true).show(ui, |ui| {
            for (name, dir) in &all {
                ui.label(name);
                let when = saves::last_change(dir).and_then(|t| t.elapsed().ok()).map_or("—".to_owned(), |e| format!("mudado há {}", ago(e.as_secs())));
                ui.label(when);
                if ui.button("Backup").clicked() {
                    match saves::backup(dir, &backups, &name.to_ascii_lowercase().replace(' ', "-")) {
                        Ok(b) => self.say(true, format!("Backup de {name} em {}", b.display())),
                        Err(e) => self.say(false, format!("{e:#}")),
                    }
                }
                if ui.button("Abrir").clicked() {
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
            ui.label("Copiar o save de");
            egui::ComboBox::from_id_salt("from").selected_text(&labels[self.copy_from]).show_index(ui, &mut self.copy_from, labels.len(), |i| labels[i].clone());
            ui.label("para");
            egui::ComboBox::from_id_salt("to").selected_text(&labels[self.copy_to]).show_index(ui, &mut self.copy_to, labels.len(), |i| labels[i].clone());
            if ui.add_enabled(self.copy_from != self.copy_to, egui::Button::new("Copiar")).clicked() {
                let (from, (to_name, to)) = (all[self.copy_from].1.clone(), all[self.copy_to].clone());
                let to_b = backups.clone();
                self.run("Copiando o save", move |_| {
                    let (kept, n) = saves::transfer(&from, &to, &to_b, &to_name)?;
                    Ok(vec![format!("{n} arquivos copiados para {to_name}; o save antigo dele ficou em {}", kept.display())])
                });
            }
        });
    }

    fn page_performance(&mut self, ui: &mut egui::Ui) {
        self.which_port(ui);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("⟳ Ler os logs de novo").clicked() {
                self.read_runs();
            }
            ui.label(egui::RichText::new("A última vez que cada build rodou, só o tempo no mundo do jogo (menus e carregamento ficam de fora).").weak());
        });
        if !self.heavy.is_empty() {
            ui.colored_label(
                egui::Color32::from_rgb(230, 170, 40),
                format!("Abertos agora: {}. Navegador com stream pesa no processador; para comparar builds, feche antes de testar.", self.heavy.join(", ")),
            );
        }
        ui.add_space(6.0);
        egui::Grid::new("runs").striped(true).min_col_width(70.0).show(ui, |ui| {
            for h in ["Build", "Placa vista pelo jogo", "Minutos", "FPS médio", "10% piores", "Travadas > 250 ms", "Pior", ""] {
                ui.strong(h);
            }
            ui.end_row();
            let runs = self.runs.clone();
            for (name, log, run) in &runs {
                ui.label(name);
                let card = run.card.clone().unwrap_or_else(|| "—".to_owned());
                if run.sees_nvidia() {
                    ui.colored_label(egui::Color32::from_rgb(220, 90, 80), format!("{card} ⚠")).on_hover_text("Numa placa AMD, isso é o disfarce do AMDNR (Dxgi = true). Corrija na página Renderização neural.");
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
                        if ui.small_button("Abrir log").clicked() {
                            open(&l.to_string_lossy());
                        }
                    }
                    None => {
                        ui.label("sem log");
                    }
                }
                ui.end_row();
            }
        });
    }

    /// "Qual port usar?": the card against what each port supports, and the best run measured.
    fn which_port(&mut self, ui: &mut egui::Ui) {
        let cards = advice::cards();
        let (name, vram) = cards.first().cloned().unwrap_or_else(|| ("placa não identificada".to_owned(), 0.0));
        let card = advice::classify(&name);
        let amd_pc = cards.iter().any(|(n, _)| n.to_ascii_uppercase().contains("RADEON") || n.to_ascii_uppercase().contains("AMD"));
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.heading("Qual build usar neste PC?");
            ui.label(format!("Placa: {name}{}", if vram > 0.0 { format!(" ({vram:.0} GB)") } else { String::new() }));
            let (ports, notes) = advice::for_card(card, vram, pc::memory_gb().0);
            if ports.is_empty() {
                ui.label("Nenhuma build da lista diz suportar esta placa.");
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
                    ui.colored_label(egui::Color32::from_rgb(90, 190, 110), format!("Medido neste PC: {port} rodou melhor ({fps:.1} fps de média no mundo do jogo)."));
                    ui.label(egui::RichText::new("Compare com as mesmas configurações e na mesma cena; com navegador ou stream aberto, os números caem.").weak());
                }
                None => {
                    ui.label(egui::RichText::new("Jogue uns 5 minutos em cada build que quiser comparar: o hub lê os logs e mostra qual rodou melhor aqui.").weak());
                }
            }
        });
    }

    fn page_pc(&mut self, ui: &mut egui::Ui) {
        let (ram, limit) = pc::memory_gb();
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.heading("Arquivo de paginação");
            ui.label(format!("RAM: {ram:.0} GB. Limite de memória do Windows (RAM + arquivo de paginação): {limit:.0} GB."));
            ui.label(egui::RichText::new("O hub só lê esses números; não muda nada no Windows.").weak());
            let advice = pc::page_file_advice(ram, limit);
            // The size to set: what the check asks for, or, where there is room already, what it
            // would ask for on this RAM (for someone who wants to check by hand).
            let mb = advice.or_else(|| pc::page_file_advice(ram, 0.0)).unwrap_or(32768);
            match advice {
                Some(_) => {
                    ui.colored_label(
                        egui::Color32::from_rgb(230, 170, 40),
                        format!("Pouco para as builds. Coloque um arquivo de paginação fixo de {mb} MB ({} GB): veja o porquê e o passo a passo abaixo.", mb / 1024),
                    );
                }
                None => {
                    ui.colored_label(egui::Color32::from_rgb(90, 190, 110), "OK: há folga de memória para as builds. Não precisa mudar nada.");
                }
            }
            egui::CollapsingHeader::new("Por que isso importa?").default_open(advice.is_some()).show(ui, |ui| {
                ui.label("• Enquanto você joga, a build guarda na memória os shaders que já traduziu para a sua placa, para não precisar traduzir de novo.");
                ui.label("• O Windows só deixa os programas usarem, ao todo, a RAM mais o arquivo de paginação. No automático, o Windows costuma deixar esse arquivo pequeno (5 GB num PC de 32 GB) e só aumenta quando a memória já acabou.");
                ui.label("• Quando a memória está acabando, a build para de guardar shaders e precisa refazê-los: cada vez, o jogo trava de 1 a 3 segundos. Num PC com pouca RAM, o jogo pode até fechar sozinho por falta de memória.");
                ui.label("• Num PC de teste (32 GB de RAM): com o arquivo automático de 5 GB, travadas de até 3,8 s; com um arquivo fixo de 32 GB, as travadas de segundos sumiram.");
                ui.label("• Não deixa o PC mais lento: o Windows só usa o arquivo quando a RAM aperta. Também não aumenta o FPS; ele evita as travadas longas.");
            });
            egui::CollapsingHeader::new("Como fazer (passo a passo)").default_open(advice.is_some()).show(ui, |ui| {
                ui.label(format!("Você vai precisar de {} GB livres no disco escolhido.", mb / 1024));
                if ui.button("1. Abrir as Opções de desempenho do Windows").clicked() {
                    let _ = std::process::Command::new("SystemPropertiesPerformance.exe").spawn();
                }
                ui.label("2. Na aba Avançado, em Memória virtual, clique em Alterar…");
                ui.label("3. Desmarque \"Gerenciar automaticamente o tamanho do arquivo de paginação de todas as unidades\".");
                ui.label("4. Selecione o disco C: (ou o SSD/NVMe mais rápido que tiver espaço livre).");
                ui.label("5. Marque \"Tamanho personalizado\" e digite o mesmo número nos dois campos:");
                ui.horizontal(|ui| {
                    ui.label(format!("    Tamanho inicial (MB): {mb}    Tamanho máximo (MB): {mb}"));
                    if ui.small_button("Copiar número").clicked() {
                        ui.ctx().copy_text(mb.to_string());
                        self.say(true, format!("{mb} copiado."));
                    }
                });
                ui.label("6. Clique em Definir e depois em OK.");
                ui.label("7. Reinicie o PC quando o Windows pedir.");
                ui.label(format!("8. Volte aqui: o limite deve aparecer perto de {:.0} GB.", ram + mb as f64 / 1024.0));
                ui.label(egui::RichText::new("Prefira SSD ou NVMe. Num HD mecânico também funciona e evita o jogo fechar, mas quando o Windows usar o arquivo de verdade, pode travar bastante.").weak());
            });
        });
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.heading("Antes de jogar ou testar");
            ui.label("• Feche o navegador (principalmente streams), o OBS e launchers que não estiver usando.");
            ui.label("• No AMD Adrenalin, deixe Desempenho → Ajuste em Padrão: o \"Favor Efficiency\" ou undervolt podem travar a placa.");
            ui.label("• Use o mesmo save e a mesma cena para comparar builds (página Saves).");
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
                ui.heading("Programas abertos");
                if ui.button("⟳ Ver de novo").clicked() {
                    self.heavy = pc::heavy_running();
                    self.asked.retain(|p| self.heavy.contains(p));
                }
            });
            ui.label(egui::RichText::new(
                "Só programas que pesam no jogo (navegadores, OBS, Discord, launchers…). Nada do Windows nem do driver da placa entra nesta lista.",
            ).weak());
            if self.heavy.is_empty() {
                ui.label("Nenhum desses programas está aberto agora.");
                return;
            }
            ui.colored_label(
                egui::Color32::from_rgb(230, 170, 40),
                "Salve o que estiver fazendo antes: fechar o navegador fecha todas as abas, e o que não foi salvo pode se perder.",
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
                    if ui.button("Fechar").on_hover_text("Pede para o programa fechar, como clicar no X").clicked() {
                        close.push((name, false));
                    }
                    if self.asked.contains(name) {
                        if ui.button("Forçar").on_hover_text("Ainda aberto: encerra na hora, sem salvar").clicked() {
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
            if ui.add_enabled(!marked.is_empty(), egui::Button::new(format!("Fechar os marcados ({})", marked.len()))).clicked() {
                close.extend(marked.into_iter().map(|n| (n, false)));
            }
            for (name, force) in close {
                match pc::close(name, force) {
                    Ok(()) => {
                        self.asked.insert(name);
                        self.say(true, format!("{name}: {}", if force { "encerrado." } else { "pedido para fechar." }));
                    }
                    Err(e) => self.say(false, format!("{name}: não deu para fechar ({e})")),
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
        0..120 => "instantes".to_owned(),
        120..7200 => format!("{} min", secs / 60),
        7200..172_800 => format!("{} h", secs / 3600),
        _ => format!("{} dias", secs / 86_400),
    }
}

impl eframe::App for Hub {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let ctx = &ctx;
        if !self.config.accepted {
            egui::CentralPanel::default().show(ui, |ui| {
                ui.add_space(20.0);
                ui.heading(egui::RichText::new("Build Hub: leia antes de usar").size(26.0));
                ui.add_space(10.0);
                for line in NOTICE {
                    ui.label(egui::RichText::new(format!("•  {line}")).size(16.0));
                    ui.add_space(4.0);
                }
                ui.add_space(8.0);
                ui.strong(egui::RichText::new("Use por sua conta e risco.").size(16.0));
                ui.add_space(14.0);
                if ui.button(egui::RichText::new("  Entendi e aceito  ").size(18.0)).clicked() {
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
                        if let Some(p) = l.strip_prefix("Instalador baixado e conferido: ") {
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
                for (page, name) in [(Page::Ports, "Builds"), (Page::Neural, "Renderização neural"), (Page::Saves, "Saves"), (Page::Performance, "Desempenho"), (Page::Pc, "PC")] {
                    ui.selectable_value(&mut self.page, page, name);
                }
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
            egui::ScrollArea::vertical().show(ui, |ui| match self.page {
                Page::Ports => self.page_ports(ui),
                Page::Neural => self.page_neural(ui),
                Page::Saves => self.page_saves(ui),
                Page::Performance => self.page_performance(ui),
                Page::Pc => self.page_pc(ui),
            });
        });
    }
}
