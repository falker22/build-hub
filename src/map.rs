//! The map page's data: points the person (or a list someone shared) put on a picture of the
//! game's map, each in a category, and which of them were picked up.
//!
//! Kept in `BuildHub-dados\mapa\`:
//! - `pontos.tsv`: the points, one a line (`id`, category, name, x, y, note, game id), x and y
//!   as parts of the picture's width and height (0 to 1), so the same list fits any size of the
//!   same picture. This file is what people share (Exportar / Importar).
//! - `pegos.txt`: the ids of the points picked up, one a line: the person's own progress, never
//!   in an exported list.
//! - `fundo.txt`: the path of the picture chosen as the map.
//! - `regioes.tsv`: the names of regions shown over the map (name, x, y), moved by hand.
//! - `capitulo.txt`: the chapter of the story the person is in.
//!
//! A point can say from which chapter it can be had and up to which one: past that chapter it is
//! lost (missable), so the page warns about what is left in the current chapter.
//!
//! The game id of a point is for the link to the game: once the save's format is known, what the
//! save says was picked up is matched to the points by it ([`from_game`]). Until then it stays
//! empty and the points are ticked by hand.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub id: String,
    pub category: String,
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub note: String,
    /// What the game's save calls this item, when that is known.
    pub game: String,
    /// The chapter from which it can be had (0: from the start).
    pub from: u32,
    /// The last chapter in which it can be had (0: always).
    pub until: u32,
}

/// What a point is, in the chapter the person is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// Can be had now and later too.
    Open,
    /// Can be had now, and this is the last chapter for it.
    LastChance,
    /// Not yet: comes in a later chapter.
    Later,
    /// The chapter for it went by.
    Lost,
}

impl Point {
    pub fn when(&self, chapter: u32) -> When {
        if self.from > 0 && chapter < self.from {
            When::Later
        } else if self.until > 0 && chapter > self.until {
            When::Lost
        } else if self.until > 0 && chapter == self.until {
            When::LastChance
        } else {
            When::Open
        }
    }
}

/// A region's name over the map, at x, y (parts of the picture's width and height).
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    pub name: String,
    pub x: f32,
    pub y: f32,
}

/// The regions put on a new map: the names the game's trailers gave, at about where they are on
/// the usual community map of Leonida; each can be moved, renamed or deleted.
pub fn default_regions() -> Vec<Region> {
    [
        ("VICE CITY", 0.74, 0.56),
        ("LEONIDA KEYS", 0.50, 0.93),
        ("GRASSRIVERS", 0.52, 0.76),
        ("PORT GELLHORN", 0.22, 0.17),
        ("AMBROSIA", 0.66, 0.40),
        ("MOUNT KALAGA", 0.52, 0.17),
    ]
    .into_iter()
    .map(|(n, x, y)| Region { name: n.to_owned(), x, y })
    .collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Map {
    pub points: Vec<Point>,
    pub taken: BTreeSet<String>,
    pub picture: Option<PathBuf>,
    pub regions: Vec<Region>,
    pub chapter: u32,
}

const HEADER: &str = "# Build Hub, mapa v1: id\tcategoria\tnome\tx\ty\tnota\tjogo\tdesde\tate";

/// A field as one cell: no tabs or line breaks.
fn cell(s: &str) -> String {
    s.replace(['\t', '\r', '\n'], " ").trim().to_owned()
}

pub fn points_text(points: &[Point]) -> String {
    let mut out = String::from(HEADER);
    out.push_str("\r\n");
    for p in points {
        out.push_str(&format!(
            "{}\t{}\t{}\t{:.5}\t{:.5}\t{}\t{}\t{}\t{}\r\n",
            cell(&p.id),
            cell(&p.category),
            cell(&p.name),
            p.x,
            p.y,
            cell(&p.note),
            cell(&p.game),
            p.from,
            p.until
        ));
    }
    out
}

/// The points of a list; lines that are not one (the header, comments, broken lines) skipped.
pub fn parse_points(text: &str) -> Vec<Point> {
    text.lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            let num = |i: usize| f.get(i)?.trim().replace(',', ".").parse::<f32>().ok().filter(|v| (0.0..=1.0).contains(v));
            let id = f.first()?.trim();
            if id.is_empty() {
                return None;
            }
            Some(Point {
                id: id.to_owned(),
                category: f.get(1).map_or("", |s| s.trim()).to_owned(),
                name: f.get(2).map_or("", |s| s.trim()).to_owned(),
                x: num(3)?,
                y: num(4)?,
                note: f.get(5).map_or("", |s| s.trim()).to_owned(),
                game: f.get(6).map_or("", |s| s.trim()).to_owned(),
                from: f.get(7).and_then(|s| s.trim().parse().ok()).unwrap_or(0),
                until: f.get(8).and_then(|s| s.trim().parse().ok()).unwrap_or(0),
            })
        })
        .collect()
}

/// `list` put into `points`: a point with the same id is replaced, a new one added. How many
/// were new and how many replaced.
pub fn merge(points: &mut Vec<Point>, list: Vec<Point>) -> (usize, usize) {
    let (mut added, mut replaced) = (0, 0);
    for p in list {
        match points.iter_mut().find(|q| q.id == p.id) {
            Some(q) => {
                *q = p;
                replaced += 1;
            }
            None => {
                points.push(p);
                added += 1;
            }
        }
    }
    (added, replaced)
}

/// The categories in use, in the order they first appear.
pub fn categories(points: &[Point]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for p in points {
        if !out.contains(&p.category) {
            out.push(p.category.clone());
        }
    }
    out
}

/// A new id no point has.
pub fn new_id(points: &[Point]) -> String {
    let base = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    (0..)
        .map(|n| format!("p{:x}{}", base, if n == 0 { String::new() } else { format!("-{n}") }))
        .find(|id| !points.iter().any(|p| &p.id == id))
        .unwrap_or_default()
}

pub fn regions_text(regions: &[Region]) -> String {
    let mut out = String::from("# Build Hub, regioes v1: nome\tx\ty\r\n");
    for r in regions {
        out.push_str(&format!("{}\t{:.5}\t{:.5}\r\n", cell(&r.name), r.x, r.y));
    }
    out
}

pub fn parse_regions(text: &str) -> Vec<Region> {
    text.lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            let num = |i: usize| f.get(i)?.trim().replace(',', ".").parse::<f32>().ok().filter(|v| (0.0..=1.0).contains(v));
            let name = f.first()?.trim();
            (!name.is_empty()).then(|| Some(Region { name: name.to_owned(), x: num(1)?, y: num(2)? }))?
        })
        .collect()
}

pub fn dir() -> PathBuf {
    crate::config::data_dir().join("mapa")
}

pub fn load() -> Map {
    let d = dir();
    let read = |n: &str| std::fs::read_to_string(d.join(n)).unwrap_or_default();
    Map {
        points: parse_points(&read("pontos.tsv")),
        taken: read("pegos.txt").lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect(),
        picture: Some(read("fundo.txt").trim().to_owned()).filter(|p| !p.is_empty()).map(PathBuf::from),
        regions: if d.join("regioes.tsv").exists() { parse_regions(&read("regioes.tsv")) } else { default_regions() },
        chapter: read("capitulo.txt").trim().parse().unwrap_or(1).max(1),
    }
}

pub fn save(map: &Map) -> Result<()> {
    let d = dir();
    std::fs::create_dir_all(&d).with_context(|| trf!("criando {}", "creating {}", d.display()))?;
    std::fs::write(d.join("pontos.tsv"), points_text(&map.points))?;
    let taken: Vec<&str> = map.taken.iter().filter(|id| map.points.iter().any(|p| &p.id == *id)).map(String::as_str).collect();
    std::fs::write(d.join("pegos.txt"), taken.join("\r\n"))?;
    std::fs::write(d.join("fundo.txt"), map.picture.as_ref().map(|p| p.display().to_string()).unwrap_or_default())?;
    std::fs::write(d.join("regioes.tsv"), regions_text(&map.regions))?;
    std::fs::write(d.join("capitulo.txt"), map.chapter.to_string())?;
    Ok(())
}

/// The points of a shared list, in a file.
pub fn import(path: &Path) -> Result<Vec<Point>> {
    let bytes = std::fs::read(path).with_context(|| trf!("lendo {}", "reading {}", path.display()))?;
    Ok(parse_points(&String::from_utf8_lossy(&bytes)))
}

/// The points written to `mapa\lista-<stamp>.tsv`, to share: without what was picked up.
pub fn export(points: &[Point]) -> Result<PathBuf> {
    let d = dir();
    std::fs::create_dir_all(&d)?;
    let to = d.join(format!("lista-{}.tsv", crate::util::stamp()));
    std::fs::write(&to, points_text(points))?;
    Ok(to)
}

/// What the game's save in `storage` says was picked up, by the game's own ids: not known yet.
/// The save's format has to be found first (two backups, before and after picking one item up,
/// compared with [`compare`]); this is where reading it goes.
pub fn from_game(_storage: &Path) -> Option<BTreeSet<String>> {
    None
}

/// How a file differs between two copies of a save.
#[derive(Clone, Debug, PartialEq)]
pub struct FileChange {
    /// Its path below the save folder.
    pub name: String,
    pub before: Option<u64>,
    pub after: Option<u64>,
    /// Bytes at the same place that differ (over the shorter of the two).
    pub bytes: u64,
    /// Bits per byte of the newer copy (8 means it looks compressed or encrypted).
    pub entropy: f32,
}

fn files(dir: &Path, below: &str, out: &mut Vec<(String, PathBuf)>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let rel = if below.is_empty() { name } else { format!("{below}\\{name}") };
        let p = e.path();
        if p.is_dir() {
            files(&p, &rel, out);
        } else {
            out.push((rel, p));
        }
    }
}

pub fn entropy(b: &[u8]) -> f32 {
    if b.is_empty() {
        return 0.0;
    }
    let mut n = [0u64; 256];
    b.iter().for_each(|&x| n[usize::from(x)] += 1);
    let len = b.len() as f64;
    n.iter().filter(|&&c| c > 0).map(|&c| c as f64 / len).map(|p| -p * p.log2()).sum::<f64>() as f32
}

/// The files that differ between two copies of a save folder (`before`, `after`).
pub fn compare(before: &Path, after: &Path) -> Vec<FileChange> {
    let (mut a, mut b) = (Vec::new(), Vec::new());
    files(before, "", &mut a);
    files(after, "", &mut b);
    let mut names: BTreeSet<String> = a.iter().map(|(n, _)| n.clone()).collect();
    names.extend(b.iter().map(|(n, _)| n.clone()));
    let find = |l: &[(String, PathBuf)], n: &str| l.iter().find(|(m, _)| m == n).and_then(|(_, p)| std::fs::read(p).ok());
    names
        .into_iter()
        .filter_map(|name| {
            let (x, y) = (find(&a, &name), find(&b, &name));
            if x == y {
                return None;
            }
            let bytes = match (&x, &y) {
                (Some(x), Some(y)) => x.iter().zip(y).filter(|(p, q)| p != q).count() as u64,
                _ => 0,
            };
            Some(FileChange {
                name,
                before: x.as_ref().map(|v| v.len() as u64),
                after: y.as_ref().map(|v| v.len() as u64),
                bytes,
                entropy: y.as_deref().or(x.as_deref()).map_or(0.0, entropy),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(id: &str, cat: &str) -> Point {
        Point { id: id.into(), category: cat.into(), name: "Câmera\tvelha".into(), x: 0.25, y: 0.5, note: "perto\ndo cais".into(), game: String::new(), from: 0, until: 0 }
    }

    #[test]
    fn a_list_reads_back_as_written() {
        let ps = vec![pt("a", "Colecionáveis"), pt("b", "Armas")];
        let back = parse_points(&points_text(&ps));
        assert_eq!(back.len(), 2);
        assert_eq!(back[0].name, "Câmera velha");
        assert_eq!(back[0].note, "perto do cais");
        assert_eq!(back[1].category, "Armas");
        assert!((back[1].x - 0.25).abs() < 1e-4);
        assert_eq!(parse_points("lixo\nx\ty\n#a\tb\t\t0.1\t0.2\n"), vec![]);
        assert_eq!(parse_points("c\tArmas\tFaca\t0,1\t0,2\n").len(), 1);
        assert_eq!(parse_points("c\tArmas\tFaca\t1.5\t0.2\n").len(), 0);
    }

    #[test]
    fn a_shared_list_replaces_by_id_and_adds_the_rest() {
        let mut ps = vec![pt("a", "X")];
        let (added, replaced) = merge(&mut ps, vec![pt("a", "Y"), pt("b", "Y")]);
        assert_eq!((added, replaced), (1, 1));
        assert_eq!(ps[0].category, "Y");
        assert_eq!(categories(&ps), vec!["Y".to_owned()]);
        assert!(!ps.iter().any(|p| p.id == new_id(&ps)));
    }

    #[test]
    fn two_copies_of_a_save_show_what_changed() {
        let root = std::env::temp_dir().join(format!("buildhub-map-{}", std::process::id()));
        let (a, b) = (root.join("a"), root.join("b"));
        for d in [&a, &b] {
            std::fs::create_dir_all(d.join("sub")).unwrap();
            std::fs::write(d.join("same.bin"), [1, 2, 3]).unwrap();
        }
        std::fs::write(a.join("sub").join("slot.dat"), [0u8, 0, 0, 0]).unwrap();
        std::fs::write(b.join("sub").join("slot.dat"), [0u8, 1, 0, 1, 9]).unwrap();
        std::fs::write(b.join("new.dat"), [7u8]).unwrap();
        let c = compare(&a, &b);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].name, "new.dat");
        assert_eq!(c[0].before, None);
        assert_eq!(c[1].name, "sub\\slot.dat");
        assert_eq!((c[1].before, c[1].after, c[1].bytes), (Some(4), Some(5), 2));
        assert!(entropy(&(0..=255).collect::<Vec<u8>>()) > 7.99);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_point_knows_its_chapters() {
        let p = Point { from: 2, until: 4, ..pt("a", "x") };
        assert_eq!(p.when(1), When::Later);
        assert_eq!(p.when(2), When::Open);
        assert_eq!(p.when(4), When::LastChance);
        assert_eq!(p.when(5), When::Lost);
        assert_eq!(pt("b", "x").when(9), When::Open);
        let mut q = pt("c", "y");
        q.until = 3;
        let back = parse_points(&points_text(&[q.clone()]));
        assert_eq!(back[0].until, 3);
        let old = parse_points("p1\tCat\tNome\t0.5\t0.5\tnota\t");
        assert_eq!((old[0].from, old[0].until), (0, 0));
    }

    #[test]
    fn regions_read_back_as_written() {
        let r = default_regions();
        assert_eq!(parse_regions(&regions_text(&r)), r);
        assert!(parse_regions("Sem posicao\t2\t0.5").is_empty());
    }
}