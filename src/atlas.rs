//! The points and the base map of the Map page, from Open GTA 6 Map
//! (<https://github.com/fbritoferreira/gta6>): its data, tiles, pins and screenshots are under
//! CC BY 4.0, so the hub can show them with the credit in the corner of the map. Nothing of it is
//! in the hub's own files: it is fetched from the project's site on first use and kept in
//! `BuildHub-dados\mapa\opengta6\`, so it stays up to date and the hub stays small.
//!
//! Positions are the project's map units: the map is a square 1024 units wide, (0, 0) at the top
//! left; at tile zoom `z` it is `4 << z` tiles of `256 >> z` units across.

use std::path::PathBuf;

use anyhow::{Context, Result};

use crate::amdnr::{Json, parse_json};

pub const SITE: &str = "https://fbritoferreira.github.io/gta6";
pub const REPO: &str = "https://github.com/fbritoferreira/gta6";
/// The deepest tile zoom the project has.
pub const MAX_Z: u32 = 5;

#[derive(Clone, Debug, PartialEq)]
pub struct Kind {
    pub key: String,
    pub name: String,
    pub colour: [u8; 3],
    pub icon: String,
    pub group: String,
    /// Whether it can be marked as found (collectibles and activities; not shops).
    pub found: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Loc {
    pub id: String,
    pub kind: String,
    pub x: f32,
    pub y: f32,
    pub name: String,
    pub what: String,
    pub description: String,
    pub screenshot: Option<String>,
    pub area: String,
    /// Only in the Ultimate Edition.
    pub ultimate: bool,
}

impl Loc {
    /// The pin's name: the id without its number (`bank-001` → `bank`).
    pub fn pin(&self) -> &str {
        match self.id.rsplit_once('-') {
            Some((a, n)) if n.chars().all(|c| c.is_ascii_digit()) => a,
            _ => &self.id,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub name: String,
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Atlas {
    pub groups: Vec<String>,
    pub kinds: Vec<Kind>,
    pub locs: Vec<Loc>,
    pub labels: Vec<Label>,
    /// The pins the project draws, by name.
    pub pins: Vec<String>,
}

impl Atlas {
    pub fn kind(&self, key: &str) -> Option<&Kind> {
        self.kinds.iter().find(|k| k.key == key)
    }
}

fn hex(s: &str) -> [u8; 3] {
    let s = s.trim_start_matches('#');
    let b = |i: usize| s.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()).unwrap_or(128);
    [b(0), b(2), b(4)]
}

fn num(j: &Json, key: &str) -> Option<f32> {
    match j.get(key)? {
        Json::Num(n) => Some(*n as f32),
        _ => None,
    }
}

fn text(j: &Json, key: &str) -> String {
    j.get(key).and_then(Json::str).unwrap_or_default().trim().to_owned()
}

/// The project's `categories.json`, `locations.json`, `labels.json` and `icons/pins/index.json`.
pub fn parse(categories: &str, locations: &str, labels: &str, pins: &str) -> Option<Atlas> {
    let c = parse_json(categories)?;
    let groups = c.get("groups")?.arr().iter().filter_map(|g| g.str().map(str::to_owned)).collect();
    let kinds = c
        .get("kinds")?
        .arr()
        .iter()
        .filter_map(|k| {
            Some(Kind {
                key: k.get("key")?.str()?.to_owned(),
                name: text(k, "name"),
                colour: hex(&text(k, "colour")),
                icon: text(k, "icon"),
                group: text(k, "group"),
                found: k.get("pinnable").is_some_and(Json::truth),
            })
        })
        .collect();
    let locs = parse_json(locations)?
        .arr()
        .iter()
        .filter_map(|l| {
            Some(Loc {
                id: l.get("id")?.str()?.to_owned(),
                kind: text(l, "kind"),
                x: num(l, "x")?,
                y: num(l, "y")?,
                name: text(l, "name"),
                what: text(l, "type"),
                description: text(l, "description"),
                screenshot: l.get("screenshot").and_then(Json::str).filter(|s| !s.is_empty()).map(str::to_owned),
                area: text(l, "area"),
                ultimate: l.get("edition").and_then(Json::str) == Some("ultimate"),
            })
        })
        .collect();
    let labels = parse_json(labels)?.arr().iter().filter_map(|l| Some(Label { name: text(l, "name"), x: num(l, "x")?, y: num(l, "y")? })).collect();
    let pins = parse_json(pins).map(|p| p.arr().iter().filter_map(|s| s.str().map(str::to_owned)).collect()).unwrap_or_default();
    Some(Atlas { groups, kinds, locs, labels, pins })
}

/// A description's "; Label: value" parts as rows, after the text before them.
pub fn facts(description: &str) -> (String, Vec<(String, String)>) {
    let mut parts = description.split("; ");
    let first = parts.next().unwrap_or_default().to_owned();
    let mut text = first;
    let mut rows = Vec::new();
    for p in parts {
        match p.split_once(": ") {
            Some((k, v)) if k.len() <= 24 && !k.contains('.') => rows.push((k.trim().to_owned(), v.trim().to_owned())),
            _ => {
                text.push_str("; ");
                text.push_str(p);
            }
        }
    }
    (text, rows)
}

pub fn dir() -> PathBuf {
    crate::map::dir().join("opengta6")
}

const FILES: [(&str, &str); 4] = [
    ("categories.json", "data/categories.json"),
    ("locations.json", "data/locations.json"),
    ("labels.json", "data/labels.json"),
    ("pins.json", "icons/pins/index.json"),
];

/// The copy kept from the last download, if there is one.
pub fn cached() -> Option<Atlas> {
    let d = dir();
    let read = |n: &str| std::fs::read_to_string(d.join(n)).ok();
    parse(&read(FILES[0].0)?, &read(FILES[1].0)?, &read(FILES[2].0)?, &read(FILES[3].0).unwrap_or_default())
}

/// The data fetched again from the project's site and kept.
pub fn download() -> Result<Atlas> {
    let d = dir();
    std::fs::create_dir_all(&d)?;
    let mut got = Vec::new();
    for (name, path) in FILES {
        let url = format!("{SITE}/{path}");
        let body = clancy_net::text(&url).with_context(|| trf!("baixando {url}", "downloading {url}"))?;
        got.push((name, body));
    }
    let atlas = parse(&got[0].1, &got[1].1, &got[2].1, &got[3].1).context(tr!("os dados do Open GTA 6 Map vieram num formato que o hub não conhece", "the Open GTA 6 Map data came in a shape the hub does not know"))?;
    for (name, body) in got {
        std::fs::write(d.join(name), body)?;
    }
    Ok(atlas)
}

/// Something of the project's that the map shows: a tile, a pin or a screenshot.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Asset {
    Tile(u32, u32, u32),
    Pin(String),
    Shot(String),
}

impl Asset {
    fn path(&self) -> (String, PathBuf) {
        let d = dir();
        match self {
            Asset::Tile(z, x, y) => (format!("{SITE}/tiles/day/{z}/{z},{y},{x}.webp"), d.join("tiles").join(format!("{z}-{y}-{x}.webp"))),
            Asset::Pin(p) => (format!("{SITE}/icons/pins/{p}.webp"), d.join("pins").join(format!("{p}.webp"))),
            Asset::Shot(s) => {
                let s = s.trim_start_matches('/');
                let file = s.rsplit('/').next().unwrap_or(s).to_owned();
                (format!("{SITE}/{s}"), d.join("fotos").join(file))
            }
        }
    }

    /// Its bytes: from the copy kept, else from the site (and kept). None when the site has
    /// none (open sea has no tile) or cannot be reached.
    pub fn bytes(&self) -> Option<Vec<u8>> {
        let (url, path) = self.path();
        if let Ok(b) = std::fs::read(&path) {
            return Some(b);
        }
        let none = path.with_extension("none");
        if none.exists() {
            return None;
        }
        std::fs::create_dir_all(path.parent()?).ok()?;
        match clancy_net::download(&url, &path, |_, _| {}) {
            Ok(()) => std::fs::read(&path).ok(),
            Err(e) => {
                // Not there (open sea): remembered; other failures are tried again next time.
                if !clancy_net::unreachable(&e) {
                    let _ = std::fs::write(&none, b"");
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_project_data_reads() {
        let c = r##"{"groups":["Collectibles","Places"],"kinds":[{"key":"card","name":"Collectible cards","colour":"#ffd166","icon":"🃏","group":"Collectibles","pinnable":true},{"key":"shop","name":"Shops","colour":"#00ff00","icon":"🛍","group":"Places","pinnable":false}]}"##;
        let l = r#"[{"id":"card-012","kind":"card","x":501.5,"y":456.8,"name":"Card","type":"Collectible card","description":"On a bench; Take value: $100","screenshot":"screenshots/card-012.jpg","area":"Vice City","edition":"ultimate"},{"id":"shop-1x","kind":"shop","x":1,"y":2,"name":"S","type":"Shop","description":"","screenshot":null}]"#;
        let a = parse(c, l, r#"[{"name":"Vice City","x":503.9,"y":489.7}]"#, r#"["collectible-card"]"#).unwrap();
        assert_eq!(a.kinds[0].colour, [0xff, 0xd1, 0x66]);
        assert!(a.kinds[0].found && !a.kinds[1].found);
        assert_eq!(a.locs.len(), 2);
        assert!(a.locs[0].ultimate && a.locs[1].screenshot.is_none());
        assert_eq!(a.locs[0].pin(), "card");
        assert_eq!(a.locs[1].pin(), "shop-1x");
        assert_eq!(a.labels[0].name, "Vice City");
        let (t, rows) = facts(&a.locs[0].description);
        assert_eq!(t, "On a bench");
        assert_eq!(rows, vec![("Take value".to_owned(), "$100".to_owned())]);
    }
}
