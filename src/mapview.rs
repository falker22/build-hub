//! The Map page: a picture of the game's map the person chose, with the points of [`map`] on it
//! (zoom with the wheel, drag to move), ticked as picked up by hand; and the test that will link
//! it to the game, two backups of a save compared.

use std::collections::BTreeSet;
use std::path::PathBuf;

use eframe::egui;

use crate::map::{self, Map, Point};
use crate::{Hub, Pick, config};

/// Width of the picture inside the zoomable view, in points (its height follows its shape).
const WIDTH: f32 = 1000.0;

pub struct State {
    pub map: Map,
    loaded: bool,
    texture: Option<(PathBuf, egui::TextureHandle)>,
    texture_error: Option<String>,
    view: egui::Rect,
    selected: Option<String>,
    adding: bool,
    new_category: String,
    hidden: BTreeSet<String>,
    hide_taken: bool,
    search: String,
    pub before: Option<PathBuf>,
    pub after: Option<PathBuf>,
    changes: Option<Vec<map::FileChange>>,
}

impl Default for State {
    fn default() -> Self {
        State {
            map: Map::default(),
            loaded: false,
            texture: None,
            texture_error: None,
            view: egui::Rect::ZERO,
            selected: None,
            adding: false,
            new_category: String::new(),
            hidden: BTreeSet::new(),
            hide_taken: false,
            search: String::new(),
            before: None,
            after: None,
            changes: None,
        }
    }
}

fn color(category: &str) -> egui::Color32 {
    let h = category.bytes().fold(2166136261u32, |h, b| (h ^ u32::from(b)).wrapping_mul(16777619));
    egui::ecolor::Hsva::new((h % 360) as f32 / 360.0, 0.75, 0.95, 1.0).into()
}

fn load_picture(ctx: &egui::Context, path: &std::path::Path) -> Result<egui::TextureHandle, String> {
    let img = image::open(path).map_err(|e| e.to_string())?;
    let most = ctx.input(|i| i.max_texture_side).clamp(1024, 8192) as u32;
    let img = if img.width() > most || img.height() > most { img.resize(most, most, image::imageops::FilterType::Triangle) } else { img };
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let pixels = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    Ok(ctx.load_texture("mapa", pixels, egui::TextureOptions::LINEAR))
}

impl Hub {
    fn save_map(&mut self) {
        if let Err(e) = map::save(&self.mapv.map) {
            self.say(false, trf!("Não deu para salvar o mapa: {e}", "Could not save the map: {e}"));
        }
    }

    pub(crate) fn picked_map(&mut self, what: Pick, path: PathBuf) {
        match what {
            Pick::Picture => {
                self.mapv.map.picture = Some(path);
                self.mapv.texture = None;
                self.mapv.texture_error = None;
                self.mapv.view = egui::Rect::ZERO;
                self.save_map();
            }
            Pick::ImportList => match map::import(&path) {
                Ok(list) if list.is_empty() => self.say(false, tr!("Nenhum ponto nesse arquivo.", "No points in that file.")),
                Ok(list) => {
                    let (added, replaced) = map::merge(&mut self.mapv.map.points, list);
                    self.save_map();
                    self.say(true, trf!("Lista importada: {added} pontos novos, {replaced} atualizados.", "List imported: {added} new points, {replaced} updated."));
                }
                Err(e) => self.say(false, format!("{e:#}")),
            },
            Pick::SaveBefore => {
                self.mapv.before = Some(path);
                self.mapv.changes = None;
            }
            Pick::SaveAfter => {
                self.mapv.after = Some(path);
                self.mapv.changes = None;
            }
            _ => {}
        }
    }

    pub(crate) fn page_map(&mut self, ui: &mut egui::Ui) {
        if !self.mapv.loaded {
            self.mapv.map = map::load();
            self.mapv.loaded = true;
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr!("🖼 Escolher imagem do mapa…", "🖼 Choose the map picture…")).clicked() {
                self.pick(Pick::Picture, tr!("Imagem do mapa do jogo (PNG ou JPG)", "Picture of the game's map (PNG or JPG)"));
            }
            if ui.button(tr!("📥 Importar lista…", "📥 Import list…")).on_hover_text(tr!("Pontos que alguém compartilhou (.tsv); os seus ficam, os de mesmo id são atualizados", "Points someone shared (.tsv); yours stay, those with the same id are updated")).clicked() {
                self.pick(Pick::ImportList, tr!("Lista de pontos do mapa (.tsv)", "List of map points (.tsv)"));
            }
            if ui.add_enabled(!self.mapv.map.points.is_empty(), egui::Button::new(tr!("📤 Exportar lista", "📤 Export list"))).on_hover_text(tr!("Grava os pontos num arquivo para compartilhar, sem o que você já pegou", "Writes the points to a file to share, without what you picked up")).clicked() {
                match map::export(&self.mapv.map.points) {
                    Ok(p) => {
                        self.say(true, trf!("Lista exportada: {}", "List exported: {}", p.display()));
                        crate::util::open(&map::dir().display().to_string());
                    }
                    Err(e) => self.say(false, format!("{e:#}")),
                }
            }
            if ui.button(tr!("📁 Pasta do mapa", "📁 Map folder")).clicked() {
                let _ = std::fs::create_dir_all(map::dir());
                crate::util::open(&map::dir().display().to_string());
            }
        });
        self.game_link(ui);
        ui.separator();

        let Some(picture) = self.mapv.map.picture.clone() else {
            ui.label(tr!(
                "Escolha uma imagem do mapa do jogo (PNG ou JPG), por exemplo uma captura que você tirar do mapa dentro do jogo. O hub não traz o mapa: ele é do jogo.",
                "Choose a picture of the game's map (PNG or JPG), for example a screenshot you take of the map in the game. The hub does not ship the map: it belongs to the game."
            ));
            return;
        };
        if self.mapv.texture.as_ref().is_none_or(|(p, _)| *p != picture) && self.mapv.texture_error.is_none() {
            match load_picture(ui.ctx(), &picture) {
                Ok(t) => self.mapv.texture = Some((picture.clone(), t)),
                Err(e) => self.mapv.texture_error = Some(e),
            }
        }
        if let Some(e) = &self.mapv.texture_error {
            ui.colored_label(egui::Color32::from_rgb(220, 90, 80), trf!("Não deu para abrir {}: {e}", "Could not open {}: {e}", picture.display()));
            return;
        }
        let Some((_, texture)) = self.mapv.texture.clone() else { return };

        self.categories_row(ui);
        let height = ui.available_height().max(300.0);
        let side = 300.0;
        ui.horizontal_top(|ui| {
            let map_width = (ui.available_width() - side - 12.0).max(300.0);
            ui.allocate_ui(egui::vec2(map_width, height), |ui| {
                ui.set_min_size(egui::vec2(map_width, height));
                egui::Frame::canvas(ui.style()).show(ui, |ui| self.map_view(ui, &texture));
            });
            ui.allocate_ui(egui::vec2(side, height), |ui| {
                ui.set_width(side);
                self.side_panel(ui);
            });
        });
    }

    fn categories_row(&mut self, ui: &mut egui::Ui) {
        let points = &self.mapv.map.points;
        let taken = &self.mapv.map.taken;
        let done = points.iter().filter(|p| taken.contains(&p.id)).count();
        ui.horizontal_wrapped(|ui| {
            ui.strong(trf!("Pegos: {done} de {}", "Picked up: {done} of {}", points.len()));
            ui.separator();
            for c in map::categories(points) {
                let total = points.iter().filter(|p| p.category == c).count();
                let got = points.iter().filter(|p| p.category == c && taken.contains(&p.id)).count();
                let mut shown = !self.mapv.hidden.contains(&c);
                let name = if c.is_empty() { tr!("(sem categoria)", "(no category)").to_owned() } else { c.clone() };
                if ui.checkbox(&mut shown, egui::RichText::new(format!("{name} {got}/{total}")).color(color(&c))).changed() {
                    if shown {
                        self.mapv.hidden.remove(&c);
                    } else {
                        self.mapv.hidden.insert(c);
                    }
                }
            }
            ui.separator();
            ui.checkbox(&mut self.mapv.hide_taken, tr!("Esconder os pegos", "Hide picked up"));
        });
        ui.horizontal(|ui| {
            ui.toggle_value(&mut self.mapv.adding, tr!("➕ Adicionar pontos", "➕ Add points"))
                .on_hover_text(tr!("Ligado: cada clique no mapa cria um ponto ali", "On: each click on the map makes a point there"));
            ui.label(tr!("Categoria dos novos:", "Category of new ones:"));
            ui.add(egui::TextEdit::singleline(&mut self.mapv.new_category).desired_width(160.0).hint_text(tr!("ex.: Colecionáveis", "e.g. Collectibles")));
            if ui.button(tr!("⟲ Ver o mapa inteiro", "⟲ Show the whole map")).clicked() {
                self.mapv.view = egui::Rect::ZERO;
            }
            ui.weak(tr!("Roda do mouse: zoom · arrastar: mover", "Mouse wheel: zoom · drag: move"));
        });
    }

    fn visible(&self, p: &Point) -> bool {
        !self.mapv.hidden.contains(&p.category) && !(self.mapv.hide_taken && self.mapv.map.taken.contains(&p.id))
    }

    fn map_view(&mut self, ui: &mut egui::Ui, texture: &egui::TextureHandle) {
        let [w, h] = texture.resolution();
        let size = egui::vec2(WIDTH, WIDTH * h as f32 / w.max(1) as f32);
        let outer = ui.available_width().max(1.0);
        let mut view = self.mapv.view;
        let mut clicked_at = None;
        let mut select = None;
        let scene = egui::Scene::new().zoom_range(0.05..=12.0);
        scene.show(ui, &mut view, |ui| {
            let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
            ui.painter().image(texture.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
            if resp.clicked()
                && let Some(pos) = resp.hover_pos()
            {
                clicked_at = Some(((pos - rect.min) / size).to_pos2());
            }
            let zoom = outer / self.mapv.view.width().max(1.0);
            let r = (7.0 / zoom.max(0.05)).clamp(0.5, 40.0);
            for p in self.mapv.map.points.iter().filter(|p| self.visible(p)) {
                let at = rect.min + egui::vec2(p.x * size.x, p.y * size.y);
                let taken = self.mapv.map.taken.contains(&p.id);
                let chosen = self.mapv.selected.as_deref() == Some(p.id.as_str());
                let fill = if taken { egui::Color32::from_gray(110) } else { color(&p.category) };
                let painter = ui.painter();
                painter.circle(at, r, fill, egui::Stroke::new(r * if chosen { 0.45 } else { 0.2 }, if chosen { egui::Color32::WHITE } else { egui::Color32::BLACK }));
                if taken {
                    painter.text(at, egui::Align2::CENTER_CENTER, "✔", egui::FontId::proportional(r * 1.4), egui::Color32::WHITE);
                }
                let hit = ui.interact(egui::Rect::from_center_size(at, egui::vec2(r * 2.4, r * 2.4)), ui.scope_id().with(("ponto", &p.id)), egui::Sense::click());
                let label = if p.category.is_empty() { p.name.clone() } else { format!("{} · {}", p.name, p.category) };
                if hit.on_hover_text(label).clicked() {
                    select = Some(p.id.clone());
                }
            }
        });
        self.mapv.view = view;
        if let Some(id) = select {
            self.mapv.selected = Some(id);
        } else if let Some(at) = clicked_at {
            if self.mapv.adding && (0.0..=1.0).contains(&at.x) && (0.0..=1.0).contains(&at.y) {
                let id = map::new_id(&self.mapv.map.points);
                let n = self.mapv.map.points.len() + 1;
                self.mapv.map.points.push(Point {
                    id: id.clone(),
                    category: self.mapv.new_category.trim().to_owned(),
                    name: trf!("Ponto {n}", "Point {n}"),
                    x: at.x,
                    y: at.y,
                    note: String::new(),
                    game: String::new(),
                });
                self.mapv.selected = Some(id);
                self.save_map();
            } else {
                self.mapv.selected = None;
            }
        }
    }

    fn side_panel(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        if let Some(id) = self.mapv.selected.clone()
            && let Some(i) = self.mapv.map.points.iter().position(|p| p.id == id)
        {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let cats = map::categories(&self.mapv.map.points);
                let p = &mut self.mapv.map.points[i];
                ui.horizontal(|ui| {
                    ui.label(tr!("Nome", "Name"));
                    changed |= ui.text_edit_singleline(&mut p.name).changed();
                });
                ui.horizontal(|ui| {
                    ui.label(tr!("Categoria", "Category"));
                    changed |= ui.add(egui::TextEdit::singleline(&mut p.category).desired_width(140.0)).changed();
                    egui::ComboBox::from_id_salt("categorias").width(24.0).selected_text("").show_ui(ui, |ui| {
                        for c in cats {
                            if ui.selectable_label(p.category == c, &c).clicked() {
                                p.category = c;
                                changed = true;
                            }
                        }
                    });
                });
                ui.label(tr!("Nota", "Note"));
                changed |= ui.add(egui::TextEdit::multiline(&mut p.note).desired_rows(2).desired_width(f32::INFINITY)).changed();
                ui.horizontal(|ui| {
                    ui.label(tr!("Id no jogo", "Game id"))
                        .on_hover_text(tr!("Como o save do jogo chama este item, para a ligação com o jogo quando ela existir. Pode deixar vazio.", "What the game's save calls this item, for the link to the game once it exists. Can stay empty."));
                    changed |= ui.text_edit_singleline(&mut p.game).changed();
                });
                let mut taken = self.mapv.map.taken.contains(&id);
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut taken, tr!("Pego", "Picked up")).changed() {
                        if taken {
                            self.mapv.map.taken.insert(id.clone());
                        } else {
                            self.mapv.map.taken.remove(&id);
                        }
                        changed = true;
                    }
                    if ui.button(tr!("🗑 Apagar ponto", "🗑 Delete point")).clicked() {
                        self.mapv.map.points.retain(|p| p.id != id);
                        self.mapv.map.taken.remove(&id);
                        self.mapv.selected = None;
                        changed = true;
                    }
                });
            });
        } else {
            ui.weak(tr!("Clique num ponto para ver e editar. Com \"Adicionar pontos\" ligado, clique no mapa para criar um.", "Click a point to see and edit it. With \"Add points\" on, click the map to make one."));
        }
        ui.add_space(6.0);
        ui.add(egui::TextEdit::singleline(&mut self.mapv.search).hint_text(tr!("🔍 Procurar ponto", "🔍 Find a point")).desired_width(f32::INFINITY));
        let search = self.mapv.search.to_lowercase();
        let mut list: Vec<(String, String, String, bool)> = self
            .mapv
            .map
            .points
            .iter()
            .filter(|p| self.visible(p))
            .filter(|p| search.is_empty() || p.name.to_lowercase().contains(&search) || p.category.to_lowercase().contains(&search) || p.note.to_lowercase().contains(&search))
            .map(|p| (p.category.clone(), p.name.clone(), p.id.clone(), self.mapv.map.taken.contains(&p.id)))
            .collect();
        list.sort();
        let mut go = None;
        egui::ScrollArea::vertical().id_salt("pontos").show(ui, |ui| {
            for (cat, name, id, mut taken) in list {
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut taken, "").changed() {
                        if taken {
                            self.mapv.map.taken.insert(id.clone());
                        } else {
                            self.mapv.map.taken.remove(&id);
                        }
                        changed = true;
                    }
                    let text = egui::RichText::new(&name).color(if taken { egui::Color32::GRAY } else { color(&cat) });
                    if ui.selectable_label(self.mapv.selected.as_deref() == Some(id.as_str()), text).clicked() {
                        go = Some(id);
                    }
                });
            }
        });
        if let Some(id) = go {
            if let Some(p) = self.mapv.map.points.iter().find(|p| p.id == id)
                && let Some((_, t)) = &self.mapv.texture
                && self.mapv.view.is_finite()
                && self.mapv.view.width() > 0.0
            {
                let [w, h] = t.resolution();
                let at = egui::pos2(p.x * WIDTH, p.y * WIDTH * h as f32 / w.max(1) as f32);
                self.mapv.view = egui::Rect::from_center_size(at, self.mapv.view.size());
            }
            self.mapv.selected = Some(id);
        }
        if changed {
            self.save_map();
        }
    }

    /// The test that links the map to the game: two backups of a save, before and after picking
    /// one item up, compared.
    fn game_link(&mut self, ui: &mut egui::Ui) {
        // What a build's save says was picked up, by the game's ids, ticked on the map.
        let from_game = self.places().iter().flat_map(|p| p.saves()).find_map(|s| map::from_game(&s));
        if let Some(ids) = from_game {
            let before = self.mapv.map.taken.len();
            let ticks: Vec<String> = self.mapv.map.points.iter().filter(|p| !p.game.is_empty() && ids.contains(&p.game)).map(|p| p.id.clone()).collect();
            self.mapv.map.taken.extend(ticks);
            if self.mapv.map.taken.len() != before {
                self.save_map();
            }
        }
        egui::CollapsingHeader::new(tr!("🔗 Ligar ao jogo (em teste)", "🔗 Link to the game (testing)")).id_salt("ligar").show(ui, |ui| {
            ui.label(tr!(
                "Ainda não dá para o mapa marcar sozinho o que você pegou: falta descobrir como o save do jogo guarda isso. Ajude com o teste:",
                "The map cannot tick what you picked up by itself yet: how the game's save keeps it is still unknown. Help with the test:"
            ));
            for step in [
                tr!("1. Jogue até ficar perto de um item colecionável e salve o jogo.", "1. Play until you are near a collectible item and save the game."),
                tr!("2. Feche o jogo e, na página Saves, clique em Backup na build que você usa.", "2. Close the game and, on the Saves page, click Backup on the build you use."),
                tr!("3. Abra o jogo, pegue só esse item e salve de novo.", "3. Open the game, pick up only that item and save again."),
                tr!("4. Feche o jogo e faça outro Backup.", "4. Close the game and make another Backup."),
                tr!("5. Escolha os dois backups abaixo e clique em Comparar.", "5. Choose the two backups below and click Compare."),
            ] {
                ui.label(step);
            }
            let backups = config::data_dir().join("backups");
            ui.horizontal_wrapped(|ui| {
                let name = |p: &Option<PathBuf>| p.as_ref().and_then(|p| p.file_name()).map_or_else(|| "—".to_owned(), |n| n.to_string_lossy().into_owned());
                if ui.button(tr!("Backup de ANTES…", "Backup BEFORE…")).clicked() {
                    self.pick(Pick::SaveBefore, tr!("O backup de antes de pegar o item", "The backup from before picking up the item"));
                }
                ui.label(name(&self.mapv.before));
                if ui.button(tr!("Backup de DEPOIS…", "Backup AFTER…")).clicked() {
                    self.pick(Pick::SaveAfter, tr!("O backup de depois de pegar o item", "The backup from after picking up the item"));
                }
                ui.label(name(&self.mapv.after));
                if let (Some(a), Some(b)) = (self.mapv.before.clone(), self.mapv.after.clone())
                    && ui.button(tr!("Comparar", "Compare")).clicked()
                {
                    self.mapv.changes = Some(map::compare(&a, &b));
                }
                if ui.button(tr!("📁 Pasta dos backups", "📁 Backups folder")).clicked() {
                    let _ = std::fs::create_dir_all(&backups);
                    crate::util::open(&backups.display().to_string());
                }
            });
            if let Some(changes) = &self.mapv.changes {
                if changes.is_empty() {
                    ui.label(tr!("Os dois backups são iguais: o jogo não tinha salvado entre eles.", "The two backups are the same: the game had not saved between them."));
                } else {
                    let size = |s: Option<u64>| s.map_or_else(|| "—".to_owned(), |b| format!("{b}"));
                    egui::Grid::new("mudancas").striped(true).show(ui, |ui| {
                        for h in [tr!("Arquivo", "File"), tr!("Antes (bytes)", "Before (bytes)"), tr!("Depois (bytes)", "After (bytes)"), tr!("Bytes diferentes", "Bytes that differ"), ""] {
                            ui.strong(h);
                        }
                        ui.end_row();
                        for c in changes {
                            ui.label(&c.name);
                            ui.label(size(c.before));
                            ui.label(size(c.after));
                            ui.label(format!("{}", c.bytes));
                            ui.label(if c.entropy > 7.5 {
                                tr!("parece comprimido ou criptografado", "looks compressed or encrypted")
                            } else {
                                tr!("parece legível", "looks readable")
                            });
                            ui.end_row();
                        }
                    });
                    ui.label(tr!(
                        "Mande um print deste resultado e as duas pastas de backup (num zip): com elas dá para ver onde o save guarda os itens pegos.",
                        "Send a screenshot of this result and the two backup folders (in a zip): with them it can be seen where the save keeps the items picked up."
                    ));
                }
            }
        });
    }
}
