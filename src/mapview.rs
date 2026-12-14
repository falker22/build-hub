//! The Map page: the map of Leonida and its points from Open GTA 6 Map ([`atlas`]), ready on
//! first open: tiles that stay sharp at any zoom (wheel, drag, double click), the points in groups
//! with their pins, grouped into bubbles when zoomed out, a card with the description and photo
//! of the one clicked, what was found ticked and counted; plus points the person adds, with
//! chapters, and the test that will link the map to the game.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};

use eframe::egui;
use egui::{Color32, Pos2, Rect, Vec2, pos2, vec2};

use crate::atlas::{self, Asset, Atlas, Loc};
use crate::map::{self, Map, Point, When};
use crate::{Hub, Pick, config};

/// The sea of the project's day tiles.
const WATER: Color32 = Color32::from_rgb(1, 90, 144);
/// The land's bounds in map units, for the first view.
const LAND: Rect = Rect { min: pos2(170.0, 210.0), max: pos2(640.0, 780.0) };
const MAX_SCALE: f32 = 96.0;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Sel {
    Loc(String),
    Point(String),
}

type Loaded = (Asset, Option<egui::ColorImage>);

pub struct State {
    pub map: Map,
    loaded: bool,
    atlas: Option<Arc<Atlas>>,
    data: Option<mpsc::Receiver<Result<Atlas, String>>>,
    data_error: Option<String>,
    ask: Option<mpsc::Sender<Asset>>,
    got: Option<mpsc::Receiver<Loaded>>,
    pending: HashSet<Asset>,
    textures: HashMap<Asset, (Option<egui::TextureHandle>, u64)>,
    frame: u64,
    center: Pos2,
    scale: f32,
    fit: f32,
    selected: Option<Sel>,
    adding: bool,
    new_category: String,
    hide_taken: bool,
    search: String,
    only_last_chance: bool,
    hide_later: bool,
    pub before: Option<PathBuf>,
    pub after: Option<PathBuf>,
    changes: Option<Vec<map::FileChange>>,
}

impl Default for State {
    fn default() -> Self {
        State {
            map: Map::default(),
            loaded: false,
            atlas: None,
            data: None,
            data_error: None,
            ask: None,
            got: None,
            pending: HashSet::new(),
            textures: HashMap::new(),
            frame: 0,
            center: LAND.center(),
            scale: 0.0,
            fit: 1.0,
            selected: None,
            adding: false,
            new_category: String::new(),
            hide_taken: false,
            search: String::new(),
            only_last_chance: false,
            hide_later: false,
            before: None,
            after: None,
            changes: None,
        }
    }
}

fn color(category: &str) -> Color32 {
    let h = category.bytes().fold(2166136261u32, |h, b| (h ^ u32::from(b)).wrapping_mul(16777619));
    egui::ecolor::Hsva::new((h % 360) as f32 / 360.0, 0.75, 0.95, 1.0).into()
}

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// An asset's picture, made small enough to keep many on the card.
fn decode(asset: &Asset, bytes: &[u8]) -> Option<egui::ColorImage> {
    let img = image::load_from_memory(bytes).ok()?;
    let most = match asset {
        Asset::Tile(..) => 512,
        Asset::Pin(_) => 128,
        Asset::Shot(_) => 900,
    };
    let img = if img.width() > most || img.height() > most { img.resize(most, most, image::imageops::FilterType::Triangle) } else { img };
    let rgba = img.to_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()))
}

/// Something drawn at a place on the map, for clicks and the tooltip.
#[derive(Clone)]
enum Mark {
    Loc(usize),
    Point(usize),
    /// Several points close together: where, and how many.
    Bubble(Pos2, usize),
}

impl Hub {
    fn save_map(&mut self) {
        if let Err(e) = map::save(&self.mapv.map) {
            self.say(false, trf!("Não deu para salvar o mapa: {e}", "Could not save the map: {e}"));
        }
    }

    pub(crate) fn picked_map(&mut self, what: Pick, path: PathBuf) {
        match what {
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

    /// The map's data fetched in the background: the copy kept, else (or `fresh`) the site's.
    fn fetch_data(&mut self, ctx: &egui::Context, fresh: bool) {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let got = if fresh { None } else { atlas::cached() };
            let got = match got {
                Some(a) => Ok(a),
                None => atlas::download().map_err(|e| format!("{e:#}")),
            };
            let _ = tx.send(got);
            ctx.request_repaint();
        });
        self.mapv.data = Some(rx);
        self.mapv.data_error = None;
    }

    /// Workers that fetch and decode tiles, pins and photos, so the window never waits on them.
    fn start_workers(&mut self, ctx: &egui::Context) {
        let (ask, asked) = mpsc::channel::<Asset>();
        let (give, got) = mpsc::channel::<Loaded>();
        let asked = Arc::new(Mutex::new(asked));
        for _ in 0..6 {
            let asked = Arc::clone(&asked);
            let give = give.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                loop {
                    let Ok(asset) = asked.lock().map_err(|_| ()).and_then(|r| r.recv().map_err(|_| ())) else { return };
                    let image = asset.bytes().and_then(|b| decode(&asset, &b));
                    if give.send((asset, image)).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            });
        }
        self.mapv.ask = Some(ask);
        self.mapv.got = Some(got);
    }

    fn take_loaded(&mut self, ctx: &egui::Context) {
        let mut done = Vec::new();
        if let Some(got) = &self.mapv.got {
            while let Ok(x) = got.try_recv() {
                done.push(x);
            }
        }
        let frame = self.mapv.frame;
        for (asset, image) in done {
            self.mapv.pending.remove(&asset);
            let options = egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
            let tex = image.map(|i| ctx.load_texture(format!("mapa-{asset:?}"), i, options));
            self.mapv.textures.insert(asset, (tex, frame));
        }
        // Tiles not drawn for a while go, so the card's memory stays small.
        if self.mapv.textures.len() > 500 {
            self.mapv.textures.retain(|a, (_, used)| !matches!(a, Asset::Tile(..)) || *used + 30 > frame);
        }
    }

    /// The asset's texture when it is ready; asked for when it is not.
    fn texture(&mut self, asset: &Asset) -> Option<egui::TextureHandle> {
        let frame = self.mapv.frame;
        if let Some((tex, used)) = self.mapv.textures.get_mut(asset) {
            *used = frame;
            return tex.clone();
        }
        if self.mapv.pending.insert(asset.clone())
            && let Some(ask) = &self.mapv.ask
        {
            let _ = ask.send(asset.clone());
        }
        None
    }

    /// The texture only if it is already there (for a coarser tile under a missing one).
    fn texture_if_ready(&mut self, asset: &Asset) -> Option<egui::TextureHandle> {
        let frame = self.mapv.frame;
        let (tex, used) = self.mapv.textures.get_mut(asset)?;
        *used = frame;
        tex.clone()
    }

    fn loc_shown(&self, a: &Atlas, l: &Loc) -> bool {
        let m = &self.mapv.map;
        !m.hidden.contains(&l.kind)
            && !(self.mapv.hide_taken && m.taken.contains(&l.id))
            && !(m.standard && l.ultimate)
            && a.kind(&l.kind).is_some()
    }

    fn point_shown(&self, p: &Point) -> bool {
        let m = &self.mapv.map;
        let when = p.when(m.chapter);
        !m.hidden.contains(&format!("meus:{}", p.category))
            && !(self.mapv.hide_taken && m.taken.contains(&p.id))
            && !(self.mapv.only_last_chance && when != When::LastChance)
            && !(self.mapv.hide_later && when == When::Later)
    }

    pub(crate) fn page_map(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if !self.mapv.loaded {
            self.mapv.map = map::load();
            self.mapv.loaded = true;
        }
        if self.mapv.ask.is_none() {
            self.start_workers(&ctx);
        }
        if self.mapv.atlas.is_none() && self.mapv.data.is_none() && self.mapv.data_error.is_none() {
            self.fetch_data(&ctx, false);
        }
        if let Some(rx) = &self.mapv.data
            && let Ok(got) = rx.try_recv()
        {
            self.mapv.data = None;
            match got {
                Ok(a) => self.mapv.atlas = Some(Arc::new(a)),
                Err(e) => self.mapv.data_error = Some(e),
            }
        }
        self.mapv.frame += 1;
        self.take_loaded(&ctx);

        ui.horizontal_wrapped(|ui| {
            match (&self.mapv.atlas, &self.mapv.data) {
                (_, Some(_)) => {
                    ui.spinner();
                    ui.label(tr!("Baixando os pontos do Open GTA 6 Map…", "Downloading the Open GTA 6 Map points…"));
                }
                (Some(a), None) => {
                    ui.strong(trf!("{} locais", "{} places", a.locs.len()));
                }
                (None, None) => {}
            }
            if ui
                .add_enabled(self.mapv.data.is_none(), egui::Button::new(tr!("🔄 Atualizar pontos", "🔄 Update points")))
                .on_hover_text(tr!("Baixa de novo a lista do Open GTA 6 Map (ela cresce toda semana)", "Downloads the Open GTA 6 Map list again (it grows every week)"))
                .clicked()
            {
                self.fetch_data(&ctx, true);
            }
            ui.separator();
            if ui.button(tr!("📥 Importar lista…", "📥 Import list…")).on_hover_text(tr!("Pontos que alguém compartilhou (.tsv)", "Points someone shared (.tsv)")).clicked() {
                self.pick(Pick::ImportList, tr!("Lista de pontos do mapa (.tsv)", "List of map points (.tsv)"));
            }
            if ui.add_enabled(!self.mapv.map.points.is_empty(), egui::Button::new(tr!("📤 Exportar meus pontos", "📤 Export my points"))).clicked() {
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
        if let Some(e) = self.mapv.data_error.clone() {
            ui.colored_label(Color32::from_rgb(220, 90, 80), trf!("Não deu para baixar os pontos: {e}", "Could not download the points: {e}"));
            if ui.button(tr!("Tentar de novo", "Try again")).clicked() {
                self.fetch_data(&ctx, true);
            }
        }
        ui.separator();

        let height = ui.available_height().max(320.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui(vec2(300.0, height), |ui| {
                ui.set_width(300.0);
                egui::ScrollArea::vertical().id_salt("filtros-mapa").show(ui, |ui| self.side_panel(ui));
            });
            let width = ui.available_width().max(300.0);
            let (rect, resp) = ui.allocate_exact_size(vec2(width, height), egui::Sense::click_and_drag());
            self.map_canvas(ui, rect, resp);
        });
    }

    fn to_screen(&self, rect: Rect, u: Pos2) -> Pos2 {
        rect.center() + (u - self.mapv.center) * self.mapv.scale
    }

    fn to_units(&self, rect: Rect, s: Pos2) -> Pos2 {
        self.mapv.center + (s - rect.center()) / self.mapv.scale
    }

    fn zoom_at(&mut self, rect: Rect, at: Pos2, by: f32) {
        let u = self.to_units(rect, at);
        self.mapv.scale = (self.mapv.scale * by).clamp(self.mapv.fit * 0.5, MAX_SCALE);
        self.mapv.center = u - (at - rect.center()) / self.mapv.scale;
    }

    fn go_to(&mut self, u: Pos2) {
        self.mapv.center = u;
        self.mapv.scale = self.mapv.scale.max(10.0);
    }

    fn map_canvas(&mut self, ui: &mut egui::Ui, rect: Rect, resp: egui::Response) {
        self.mapv.fit = (rect.width() / LAND.width()).min(rect.height() / LAND.height()) * 0.97;
        if self.mapv.scale <= 0.0 {
            self.mapv.scale = self.mapv.fit;
            self.mapv.center = LAND.center();
        }
        // Moving and zooming.
        if resp.dragged() {
            self.mapv.center -= resp.drag_delta() / self.mapv.scale;
        }
        if resp.hovered()
            && let Some(at) = resp.hover_pos()
        {
            let (scroll, pinch, plus, minus) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta(), i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals), i.key_pressed(egui::Key::Minus)));
            let mut by = pinch * (scroll * 0.0025).exp();
            if plus {
                by *= 1.5;
            }
            if minus {
                by /= 1.5;
            }
            if (by - 1.0).abs() > 1e-4 {
                self.zoom_at(rect, at, by);
            }
        }
        if resp.double_clicked()
            && let Some(at) = resp.interact_pointer_pos()
        {
            self.zoom_at(rect, at, 2.0);
        }
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 4.0, WATER);
        self.draw_tiles(&painter, rect);
        let marks = self.draw_marks(ui, &painter, rect);

        // Clicks and the tooltip: the nearest thing drawn under the pointer.
        let near = |p: Option<Pos2>| -> Option<Mark> {
            let p = p?;
            marks.iter().filter(|(at, _)| at.distance(p) < 18.0).min_by(|a, b| a.0.distance(p).total_cmp(&b.0.distance(p))).map(|(_, m)| m.clone())
        };
        let hover = near(resp.hover_pos());
        let clicked = resp.clicked() && !resp.double_clicked();
        if clicked {
            match near(resp.interact_pointer_pos()) {
                Some(Mark::Bubble(at, _)) => self.zoom_at(rect, at, 2.5),
                Some(Mark::Loc(i)) => {
                    if let Some(a) = &self.mapv.atlas {
                        self.mapv.selected = Some(Sel::Loc(a.locs[i].id.clone()));
                    }
                }
                Some(Mark::Point(i)) => self.mapv.selected = Some(Sel::Point(self.mapv.map.points[i].id.clone())),
                None => {
                    if self.mapv.adding
                        && let Some(at) = resp.interact_pointer_pos()
                    {
                        let u = self.to_units(rect, at);
                        if (0.0..1024.0).contains(&u.x) && (0.0..1024.0).contains(&u.y) {
                            self.add_point(u);
                        }
                    } else {
                        self.mapv.selected = None;
                    }
                }
            }
        }
        if let Some(m) = hover {
            let text = match m {
                Mark::Bubble(_, n) => trf!("{n} locais aqui: clique para aproximar", "{n} places here: click to zoom in"),
                Mark::Loc(i) => self.mapv.atlas.as_ref().map(|a| {
                    let l = &a.locs[i];
                    if l.what.is_empty() { l.name.clone() } else { format!("{}\n{}", l.name, l.what) }
                }).unwrap_or_default(),
                Mark::Point(i) => self.mapv.map.points[i].name.clone(),
            };
            resp.clone().on_hover_text_at_pointer(text);
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        self.map_buttons(ui, rect);
        self.card(ui, rect);
        // The credit CC BY 4.0 asks for, always in sight.
        let credit = tr!("Mapa e pontos: Open GTA 6 Map (fbritoferreira), CC BY 4.0", "Map and points: Open GTA 6 Map (fbritoferreira), CC BY 4.0");
        let at = Rect::from_min_max(rect.right_bottom() - vec2(430.0, 22.0), rect.right_bottom() - vec2(6.0, 4.0));
        let link = ui.put(at, egui::Label::new(egui::RichText::new(credit).small().color(Color32::WHITE).background_color(Color32::from_black_alpha(150))).sense(egui::Sense::click()));
        if link.on_hover_text(atlas::REPO).clicked() {
            crate::util::open(atlas::REPO);
        }
        if self.mapv.data.is_none() && self.mapv.atlas.is_none() && self.mapv.data_error.is_none() {
            ui.ctx().request_repaint();
        }
        if self.mapv.map.points.iter().any(|p| p.when(self.mapv.map.chapter) == When::LastChance && !self.mapv.map.taken.contains(&p.id)) {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
        }
    }

    fn draw_tiles(&mut self, painter: &egui::Painter, rect: Rect) {
        let scale = self.mapv.scale;
        let z = (scale / 2.0).log2().ceil().clamp(0.0, atlas::MAX_Z as f32) as u32;
        let n = 4u32 << z;
        let span = 1024.0 / n as f32;
        let lo = self.to_units(rect, rect.min);
        let hi = self.to_units(rect, rect.max);
        let range = |a: f32, b: f32| ((a / span).floor().max(0.0) as u32)..((b / span).ceil().clamp(0.0, n as f32) as u32);
        for y in range(lo.y, hi.y) {
            for x in range(lo.x, hi.x) {
                let u = Rect::from_min_size(pos2(x as f32 * span, y as f32 * span), vec2(span, span));
                let screen = Rect::from_min_max(self.to_screen(rect, u.min), self.to_screen(rect, u.max)).expand(0.5);
                if let Some(t) = self.texture(&Asset::Tile(z, x, y)) {
                    painter.image(t.id(), screen, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
                    continue;
                }
                // Not there yet: a coarser tile already loaded, stretched, until it comes.
                for pz in (0..z).rev() {
                    let d = z - pz;
                    let (px, py) = (x >> d, y >> d);
                    if let Some(t) = self.texture_if_ready(&Asset::Tile(pz, px, py)) {
                        let k = 1.0 / (1u32 << d) as f32;
                        let uv0 = pos2((x - (px << d)) as f32 * k, (y - (py << d)) as f32 * k);
                        painter.image(t.id(), screen, Rect::from_min_size(uv0, vec2(k, k)), Color32::WHITE);
                        break;
                    }
                }
            }
        }
    }

    /// The labels, pins, bubbles and the person's points; where each was drawn, for clicks.
    fn draw_marks(&mut self, ui: &egui::Ui, painter: &egui::Painter, rect: Rect) -> Vec<(Pos2, Mark)> {
        let mut marks = Vec::new();
        let inside = rect.expand(30.0);
        let atlas = self.mapv.atlas.clone();
        if let Some(a) = &atlas {
            for l in &a.labels {
                let at = self.to_screen(rect, pos2(l.x, l.y));
                if inside.contains(at) {
                    outlined(painter, at, &l.name.to_uppercase(), 16.0, Color32::WHITE);
                }
            }
            // Bubbles while zoomed out: the pins in a cell of the screen counted as one.
            let cell = if self.mapv.scale < 14.0 { 34.0 } else { 0.0 };
            let mut cells: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
            let mut order = Vec::new();
            for (i, l) in a.locs.iter().enumerate() {
                if !self.loc_shown(a, l) {
                    continue;
                }
                let at = self.to_screen(rect, pos2(l.x, l.y));
                if !inside.contains(at) {
                    continue;
                }
                let key = if cell > 0.0 { ((at.x / cell).floor() as i32, (at.y / cell).floor() as i32) } else { (i as i32, -1) };
                let e = cells.entry(key).or_default();
                if e.is_empty() {
                    order.push(key);
                }
                e.push(i);
            }
            let selected = match &self.mapv.selected {
                Some(Sel::Loc(id)) => Some(id.clone()),
                _ => None,
            };
            for key in order {
                let list = &cells[&key];
                if list.len() > 1 {
                    let mid = list.iter().fold(Vec2::ZERO, |s, i| s + self.to_screen(rect, pos2(a.locs[*i].x, a.locs[*i].y)).to_vec2()) / list.len() as f32;
                    let at = mid.to_pos2();
                    let mut counts: HashMap<&str, usize> = HashMap::new();
                    for i in list {
                        *counts.entry(a.locs[*i].kind.as_str()).or_default() += 1;
                    }
                    let top = counts.into_iter().max_by_key(|(_, n)| *n).map(|(k, _)| k).unwrap_or_default();
                    let fill = a.kind(top).map_or(Color32::GRAY, |k| rgb(k.colour));
                    let r = 11.0 + (list.len() as f32).log2() * 2.2;
                    painter.circle(at, r + 3.0, fill.gamma_multiply(0.35), egui::Stroke::NONE);
                    painter.circle(at, r, fill, egui::Stroke::new(2.0, Color32::WHITE));
                    painter.text(at, egui::Align2::CENTER_CENTER, list.len().to_string(), egui::FontId::proportional(12.0), Color32::BLACK);
                    marks.push((at, Mark::Bubble(at, list.len())));
                } else {
                    let i = list[0];
                    let l = &a.locs[i];
                    let tip = self.to_screen(rect, pos2(l.x, l.y));
                    let found = self.mapv.map.taken.contains(&l.id);
                    let kind = a.kind(&l.kind);
                    let pin = a.pins.iter().any(|p| p == l.pin()).then(|| Asset::Pin(l.pin().to_owned()));
                    let tex = pin.and_then(|p| self.texture(&p));
                    let head = tip - vec2(0.0, 18.0);
                    if selected.as_deref() == Some(l.id.as_str()) {
                        painter.circle_stroke(head, 20.0, egui::Stroke::new(3.0, Color32::WHITE));
                    }
                    let tint = if found { Color32::from_white_alpha(110) } else { Color32::WHITE };
                    if let Some(t) = tex {
                        painter.image(t.id(), Rect::from_min_max(tip - vec2(16.0, 36.0), tip + vec2(16.0, 0.0)), Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), tint);
                    } else {
                        let fill = kind.map_or(Color32::GRAY, |k| rgb(k.colour));
                        let fill = if found { fill.gamma_multiply(0.45) } else { fill };
                        painter.add(egui::Shape::convex_polygon(vec![tip, head + vec2(7.0, 8.0), head + vec2(-7.0, 8.0)], fill, egui::Stroke::new(1.5, Color32::WHITE)));
                        painter.circle(head, 12.0, fill, egui::Stroke::new(2.0, Color32::WHITE));
                        let icon = kind.map_or("•", |k| k.icon.as_str());
                        painter.text(head, egui::Align2::CENTER_CENTER, icon, egui::FontId::proportional(13.0), Color32::BLACK);
                    }
                    if found {
                        painter.circle(head + vec2(11.0, -11.0), 7.0, Color32::from_rgb(60, 180, 90), egui::Stroke::new(1.5, Color32::WHITE));
                        painter.text(head + vec2(11.0, -11.0), egui::Align2::CENTER_CENTER, "✔", egui::FontId::proportional(10.0), Color32::WHITE);
                    }
                    marks.push((head, Mark::Loc(i)));
                }
            }
        }

        // The person's own points, as round markers with the category's first letter.
        let pulse = (ui.input(|i| i.time) * 4.0).sin() as f32 * 0.5 + 0.5;
        let chapter = self.mapv.map.chapter;
        for (i, p) in self.mapv.map.points.iter().enumerate() {
            if !self.point_shown(p) {
                continue;
            }
            let at = self.to_screen(rect, pos2(p.x * 1024.0, p.y * 1024.0));
            if !inside.contains(at) {
                continue;
            }
            let taken = self.mapv.map.taken.contains(&p.id);
            let when = p.when(chapter);
            let fill = if taken {
                Color32::from_gray(120)
            } else {
                match when {
                    When::Lost => Color32::from_rgb(90, 60, 60),
                    When::Later => color(&p.category).gamma_multiply(0.45),
                    _ => color(&p.category),
                }
            };
            if when == When::LastChance && !taken {
                painter.circle_stroke(at, 14.0 + 5.0 * pulse, egui::Stroke::new(3.0, Color32::from_rgb(255, 150, 40)));
            }
            let chosen = self.mapv.selected == Some(Sel::Point(p.id.clone()));
            painter.circle(at, 10.0, fill, egui::Stroke::new(if chosen { 3.0 } else { 2.0 }, Color32::WHITE));
            let mark = if taken {
                "✔".to_owned()
            } else if when == When::Lost {
                "✖".to_owned()
            } else if when == When::LastChance {
                "!".to_owned()
            } else {
                p.category.chars().next().map_or_else(|| "•".to_owned(), |c| c.to_uppercase().collect())
            };
            painter.text(at, egui::Align2::CENTER_CENTER, mark, egui::FontId::proportional(12.0), Color32::WHITE);
            marks.push((at, Mark::Point(i)));
        }
        marks
    }

    fn add_point(&mut self, u: Pos2) {
        let id = map::new_id(&self.mapv.map.points);
        let n = self.mapv.map.points.len() + 1;
        self.mapv.map.points.push(Point {
            id: id.clone(),
            category: self.mapv.new_category.trim().to_owned(),
            name: trf!("Ponto {n}", "Point {n}"),
            x: u.x / 1024.0,
            y: u.y / 1024.0,
            note: String::new(),
            game: String::new(),
            from: 0,
            until: 0,
        });
        self.mapv.selected = Some(Sel::Point(id));
        self.save_map();
    }

    /// Zoom buttons over the map's top left corner.
    fn map_buttons(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let mut at = rect.left_top() + vec2(8.0, 8.0);
        for (text, tip, what) in [("➕", tr!("Aproximar", "Zoom in"), 1), ("➖", tr!("Afastar", "Zoom out"), 2), ("⟲", tr!("Mapa inteiro", "Whole map"), 3)] {
            let b = ui.put(Rect::from_min_size(at, vec2(30.0, 28.0)), egui::Button::new(egui::RichText::new(text).size(16.0)));
            if b.on_hover_text(tip).clicked() {
                match what {
                    1 => self.zoom_at(rect, rect.center(), 1.6),
                    2 => self.zoom_at(rect, rect.center(), 1.0 / 1.6),
                    _ => {
                        self.mapv.scale = self.mapv.fit;
                        self.mapv.center = LAND.center();
                    }
                }
            }
            at.y += 32.0;
        }
        let tip = tr!("Roda: zoom · arrastar: mover · duplo clique: aproximar · clique num pino: detalhes", "Wheel: zoom · drag: move · double click: zoom in · click a pin: details");
        ui.put(Rect::from_min_size(at + vec2(0.0, 4.0), vec2(30.0, 24.0)), egui::Label::new(egui::RichText::new("❓").size(15.0).color(Color32::WHITE))).on_hover_text(tip);
    }

    /// The card of the place or point clicked, over the map's top right corner.
    fn card(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let Some(sel) = self.mapv.selected.clone() else { return };
        let width = 320.0_f32.min(rect.width() - 60.0);
        let area = egui::Area::new(egui::Id::unique("cartao-mapa")).order(egui::Order::Foreground).fixed_pos(rect.right_top() + vec2(-width - 12.0, 10.0));
        let mut close = false;
        let mut changed = false;
        area.show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_width(width);
                ui.set_max_height(rect.height() - 30.0);
                egui::ScrollArea::vertical().id_salt("cartao").show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                            if ui.small_button("✖").clicked() {
                                close = true;
                            }
                        });
                    });
                    match &sel {
                        Sel::Loc(id) => changed |= self.loc_card(ui, id),
                        Sel::Point(id) => changed |= self.point_card(ui, id),
                    }
                });
            });
        });
        if close {
            self.mapv.selected = None;
        }
        if changed {
            self.save_map();
        }
    }

    fn found_box(&mut self, ui: &mut egui::Ui, id: &str) -> bool {
        let mut found = self.mapv.map.taken.contains(id);
        let text = egui::RichText::new(tr!("✔ Já peguei / encontrei", "✔ Found it")).strong();
        if ui.checkbox(&mut found, text).changed() {
            if found {
                self.mapv.map.taken.insert(id.to_owned());
            } else {
                self.mapv.map.taken.remove(id);
            }
            return true;
        }
        false
    }

    fn loc_card(&mut self, ui: &mut egui::Ui, id: &str) -> bool {
        let Some(a) = self.mapv.atlas.clone() else { return false };
        let Some(l) = a.locs.iter().find(|l| l.id == id) else { return false };
        let kind = a.kind(&l.kind);
        let mut changed = false;
        ui.heading(&l.name);
        ui.horizontal_wrapped(|ui| {
            if let Some(k) = kind {
                ui.label(egui::RichText::new(format!("{} {}", k.icon, k.name)).color(rgb(k.colour)));
            }
            if !l.what.is_empty() {
                ui.weak(&l.what);
            }
        });
        if !l.area.is_empty() {
            ui.label(format!("📍 {}", l.area));
        }
        if l.ultimate {
            ui.colored_label(Color32::from_rgb(230, 190, 60), tr!("⭐ Só na Ultimate Edition", "⭐ Ultimate Edition only"));
        }
        if kind.is_some_and(|k| k.found) {
            changed |= self.found_box(ui, &l.id);
        }
        if let Some(shot) = &l.screenshot {
            match self.texture(&Asset::Shot(shot.clone())) {
                Some(t) => {
                    let [w, h] = t.resolution();
                    let size = vec2(ui.available_width(), ui.available_width() * h as f32 / w.max(1) as f32);
                    ui.add(egui::Image::new(&t).fit_to_exact_size(size).corner_radius(4.0));
                }
                None if self.mapv.pending.contains(&Asset::Shot(shot.clone())) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.weak(tr!("carregando a foto…", "loading the photo…"));
                    });
                }
                None => {}
            }
        }
        let (text, rows) = atlas::facts(&l.description);
        if !text.is_empty() {
            ui.label(text);
        }
        if !rows.is_empty() {
            egui::Grid::new("fatos").num_columns(2).striped(true).show(ui, |ui| {
                for (k, v) in rows {
                    ui.strong(k);
                    ui.label(v);
                    ui.end_row();
                }
            });
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if ui.small_button(tr!("📋 Copiar nome", "📋 Copy name")).clicked() {
                ui.ctx().copy_text(l.name.clone());
            }
            if ui.small_button(tr!("🌐 Ver no site", "🌐 See on the site")).clicked() {
                crate::util::open(&format!("{}/?id={}", atlas::SITE, l.id));
            }
        });
        changed
    }

    fn point_card(&mut self, ui: &mut egui::Ui, id: &str) -> bool {
        let Some(i) = self.mapv.map.points.iter().position(|p| p.id == id) else { return false };
        let mut changed = false;
        let cats: Vec<String> = map::categories(&self.mapv.map.points);
        ui.strong(tr!("Meu ponto", "My point"));
        {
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
                ui.label(tr!("Capítulos: de", "Chapters: from"))
                    .on_hover_text(tr!("Em que capítulo o item aparece e até qual dá para pegar. 0 = sem limite. Depois do último, o item some (perdível).", "In which chapter the item shows up and up to which one it can be had. 0 = no limit. After the last one the item is gone (missable)."));
                changed |= ui.add(egui::DragValue::new(&mut p.from).range(0..=99)).changed();
                ui.label(tr!("até", "to"));
                changed |= ui.add(egui::DragValue::new(&mut p.until).range(0..=99)).changed();
            });
            ui.horizontal(|ui| {
                ui.label(tr!("Id no jogo", "Game id"))
                    .on_hover_text(tr!("Como o save do jogo chama este item, para a ligação com o jogo quando ela existir. Pode deixar vazio.", "What the game's save calls this item, for the link to the game once it exists. Can stay empty."));
                changed |= ui.text_edit_singleline(&mut p.game).changed();
            });
        }
        changed |= self.found_box(ui, id);
        if ui.button(tr!("🗑 Apagar ponto", "🗑 Delete point")).clicked() {
            self.mapv.map.points.retain(|p| p.id != id);
            self.mapv.map.taken.remove(id);
            self.mapv.selected = None;
            changed = true;
        }
        changed
    }

    fn side_panel(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        ui.add(egui::TextEdit::singleline(&mut self.mapv.search).hint_text(tr!("🔍 Procurar (nome, tipo, lugar)", "🔍 Search (name, type, place)")).desired_width(f32::INFINITY));
        let atlas = self.mapv.atlas.clone();
        let search = self.mapv.search.trim().to_lowercase();
        if !search.is_empty() {
            let mut go = None;
            let mut shown = 0;
            if let Some(a) = &atlas {
                for l in a.locs.iter().filter(|l| self.loc_shown(a, l)) {
                    if shown >= 80 {
                        break;
                    }
                    if l.name.to_lowercase().contains(&search) || l.what.to_lowercase().contains(&search) || l.area.to_lowercase().contains(&search) {
                        shown += 1;
                        let icon = a.kind(&l.kind).map_or("", |k| k.icon.as_str());
                        let found = self.mapv.map.taken.contains(&l.id);
                        let text = egui::RichText::new(format!("{icon} {}", l.name)).color(if found { Color32::GRAY } else { ui.visuals().text_color() });
                        if ui.selectable_label(false, text).on_hover_text(&l.area).clicked() {
                            go = Some((Sel::Loc(l.id.clone()), pos2(l.x, l.y)));
                        }
                    }
                }
            }
            for p in &self.mapv.map.points {
                if p.name.to_lowercase().contains(&search) || p.note.to_lowercase().contains(&search) {
                    shown += 1;
                    if ui.selectable_label(false, format!("📌 {}", p.name)).clicked() {
                        go = Some((Sel::Point(p.id.clone()), pos2(p.x * 1024.0, p.y * 1024.0)));
                    }
                }
            }
            if shown == 0 {
                ui.weak(tr!("Nada encontrado (ou escondido pelos filtros).", "Nothing found (or hidden by the filters)."));
            }
            if let Some((sel, at)) = go {
                self.mapv.selected = Some(sel);
                self.go_to(at);
            }
            ui.separator();
        }

        ui.checkbox(&mut self.mapv.hide_taken, tr!("Esconder os que já peguei", "Hide what I found"));
        changed |= ui.checkbox(&mut self.mapv.map.standard, tr!("Tenho a edição padrão (esconder Ultimate)", "I have the standard edition (hide Ultimate)")).changed();
        if let Some(a) = &atlas {
            ui.horizontal(|ui| {
                if ui.small_button(tr!("Mostrar tudo", "Show all")).clicked() {
                    self.mapv.map.hidden.retain(|k| k.starts_with("meus:"));
                    changed = true;
                }
                if ui.small_button(tr!("Esconder tudo", "Hide all")).clicked() {
                    self.mapv.map.hidden.extend(a.kinds.iter().map(|k| k.key.clone()));
                    changed = true;
                }
            });
            let mut counts: HashMap<&str, (usize, usize)> = HashMap::new();
            for l in a.locs.iter().filter(|l| !(self.mapv.map.standard && l.ultimate)) {
                let e = counts.entry(l.kind.as_str()).or_default();
                e.1 += 1;
                if self.mapv.map.taken.contains(&l.id) {
                    e.0 += 1;
                }
            }
            for g in &a.groups {
                let kinds: Vec<&atlas::Kind> = a.kinds.iter().filter(|k| &k.group == g && counts.get(k.key.as_str()).is_some_and(|c| c.1 > 0)).collect();
                if kinds.is_empty() {
                    continue;
                }
                let (gf, gt) = kinds.iter().filter(|k| k.found).fold((0, 0), |s, k| {
                    let c = counts[k.key.as_str()];
                    (s.0 + c.0, s.1 + c.1)
                });
                let title = if gt > 0 { format!("{} · {gf}/{gt}", group_name(g)) } else { group_name(g).to_owned() };
                egui::CollapsingHeader::new(egui::RichText::new(title).strong()).id_salt(("grupo", g)).default_open(g == "Collectibles").show(ui, |ui| {
                    if gt > 0 {
                        ui.add(egui::ProgressBar::new(gf as f32 / gt as f32).desired_height(6.0));
                    }
                    ui.horizontal(|ui| {
                        if ui.small_button(tr!("todos", "all")).clicked() {
                            for k in &kinds {
                                self.mapv.map.hidden.remove(&k.key);
                            }
                            changed = true;
                        }
                        if ui.small_button(tr!("nenhum", "none")).clicked() {
                            for k in &kinds {
                                self.mapv.map.hidden.insert(k.key.clone());
                            }
                            changed = true;
                        }
                    });
                    for k in kinds {
                        let (f, t) = counts[k.key.as_str()];
                        let mut shown = !self.mapv.map.hidden.contains(&k.key);
                        ui.horizontal(|ui| {
                            if ui.checkbox(&mut shown, egui::RichText::new(format!("{} {}", k.icon, k.name)).color(rgb(k.colour))).changed() {
                                if shown {
                                    self.mapv.map.hidden.remove(&k.key);
                                } else {
                                    self.mapv.map.hidden.insert(k.key.clone());
                                }
                                changed = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if k.found {
                                    ui.weak(format!("{f}/{t}"));
                                } else {
                                    ui.weak(t.to_string());
                                }
                            });
                        });
                        if k.found && f > 0 {
                            ui.add(egui::ProgressBar::new(f as f32 / t as f32).desired_height(3.0).fill(rgb(k.colour)));
                        }
                    }
                });
            }
        }

        // The person's own points, with chapters.
        egui::CollapsingHeader::new(egui::RichText::new(trf!("📌 Meus pontos · {}", "📌 My points · {}", self.mapv.map.points.len())).strong()).id_salt("meus").show(ui, |ui| {
            ui.toggle_value(&mut self.mapv.adding, tr!("➕ Adicionar pontos no mapa", "➕ Add points on the map"))
                .on_hover_text(tr!("Ligado: cada clique no mapa cria um ponto ali", "On: each click on the map makes a point there"));
            ui.add(egui::TextEdit::singleline(&mut self.mapv.new_category).hint_text(tr!("Categoria dos novos", "Category of new ones")).desired_width(f32::INFINITY));
            for c in map::categories(&self.mapv.map.points) {
                let key = format!("meus:{c}");
                let mut shown = !self.mapv.map.hidden.contains(&key);
                let name = if c.is_empty() { tr!("(sem categoria)", "(no category)").to_owned() } else { c.clone() };
                if ui.checkbox(&mut shown, egui::RichText::new(name).color(color(&c))).changed() {
                    if shown {
                        self.mapv.map.hidden.remove(&key);
                    } else {
                        self.mapv.map.hidden.insert(key);
                    }
                    changed = true;
                }
            }
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(tr!("📖 Capítulo atual:", "📖 Current chapter:"));
                let mut ch = self.mapv.map.chapter.max(1);
                ui.add(egui::DragValue::new(&mut ch).range(1..=99));
                if ch != self.mapv.map.chapter {
                    self.mapv.map.chapter = ch;
                    changed = true;
                }
            });
            let ch = self.mapv.map.chapter;
            let left = self.mapv.map.points.iter().filter(|p| p.when(ch) == When::LastChance && !self.mapv.map.taken.contains(&p.id)).count();
            if left > 0 {
                ui.colored_label(Color32::from_rgb(255, 150, 40), trf!("⚠ {left} somem depois deste capítulo", "⚠ {left} go away after this chapter"));
            }
            ui.checkbox(&mut self.mapv.only_last_chance, tr!("Só os que somem", "Only the ones that go"));
            ui.checkbox(&mut self.mapv.hide_later, tr!("Esconder os de capítulos futuros", "Hide later chapters"));
            ui.weak(tr!(
                "Os capítulos valem para os seus pontos: a lista do Open GTA 6 Map ainda não diz o que é perdível.",
                "Chapters apply to your points: the Open GTA 6 Map list does not say what is missable yet."
            ));
        });
        self.game_link(ui);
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

/// White words with a dark edge, centred on `at`.
fn outlined(painter: &egui::Painter, at: Pos2, text: &str, size: f32, colour: Color32) {
    let galley = painter.layout_no_wrap(text.to_owned(), egui::FontId::proportional(size), Color32::PLACEHOLDER);
    let pos = (at - galley.size() / 2.0).round();
    for (dx, dy) in [(-1.5, -1.5), (1.5, -1.5), (-1.5, 1.5), (1.5, 1.5), (0.0, -2.0), (0.0, 2.0), (-2.0, 0.0), (2.0, 0.0)] {
        painter.galley(pos + vec2(dx, dy), galley.clone(), Color32::from_black_alpha(200));
    }
    painter.galley(pos, galley, colour);
}

/// The project's group names, in the window's language.
fn group_name(g: &str) -> &str {
    match g {
        "Collectibles" => tr!("🎁 Colecionáveis", "🎁 Collectibles"),
        "Activities" => tr!("🏁 Atividades", "🏁 Activities"),
        "Crime" => tr!("💀 Crime", "💀 Crime"),
        "Places" => tr!("🏙 Lugares", "🏙 Places"),
        "Other" => tr!("❓ Outros", "❓ Other"),
        _ => g,
    }
}
