//! Saves: a copy of a port's `storage` folder kept by the hub, and a port's progress copied into
//! another's (after a copy of what the other had).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};

fn copy_dir(from: &Path, to: &Path) -> Result<u64> {
    std::fs::create_dir_all(to).with_context(|| format!("criando {}", to.display()))?;
    let mut n = 0;
    for entry in std::fs::read_dir(from).with_context(|| format!("lendo {}", from.display()))?.flatten() {
        let (src, dst) = (entry.path(), to.join(entry.file_name()));
        if src.is_dir() {
            n += copy_dir(&src, &dst)?;
        } else {
            std::fs::copy(&src, &dst).with_context(|| format!("copiando {}", src.display()))?;
            n += 1;
        }
    }
    Ok(n)
}

/// Copies `storage` to `backups\<port>_<stamp>`; the copy's folder.
pub fn backup(storage: &Path, backups: &Path, port: &str) -> Result<PathBuf> {
    let to = backups.join(format!("{port}_{}", crate::util::stamp()));
    copy_dir(storage, &to)?;
    Ok(to)
}

/// Copies the progress in `from` into `to` (both `storage` folders), after a backup of `to`;
/// the backup's folder and the number of files copied.
pub fn transfer(from: &Path, to: &Path, backups: &Path, to_port: &str) -> Result<(PathBuf, u64)> {
    ensure!(from != to, "origem e destino são a mesma pasta");
    ensure!(
        from.file_name() == to.file_name(),
        "os dois saves são de formatos diferentes ({} e {}): o larp 1.3 e o AURA guardam em \"saves\", VODKA, forks e Clancy em \"storage\"",
        from.display(),
        to.display()
    );
    ensure!(from.is_dir(), "a pasta de origem não existe: {}", from.display());
    let kept = backup(to, backups, &format!("{to_port}_antes-da-copia"))?;
    let n = copy_dir(from, to)?;
    Ok((kept, n))
}

/// When anything in `dir` (and below) was last changed.
pub fn last_change(dir: &Path) -> Option<std::time::SystemTime> {
    let mut newest = None;
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let p = entry.path();
        let t = if p.is_dir() { last_change(&p) } else { crate::util::modified(&p) };
        if t > newest {
            newest = t;
        }
    }
    newest
}

/// One save for every port: the folder changed last of `saves` (port name, save folder) is
/// copied into each of the others of the same format (`storage` or `saves`), each kept first
/// in `backups`. What was copied where.
pub fn unify(saves: &[(String, PathBuf)], backups: &Path) -> Result<Vec<String>> {
    let mut done = Vec::new();
    for kind in ["storage", "saves"] {
        let group: Vec<(String, PathBuf)> = saves.iter().filter(|(_, d)| d.file_name().is_some_and(|n| n == kind)).cloned().collect();
        if group.len() >= 2 {
            done.extend(unify_group(&group, backups)?);
        }
    }
    ensure!(!done.is_empty(), "são precisos pelo menos dois ports com save do mesmo formato");
    Ok(done)
}

fn unify_group(saves: &[(String, PathBuf)], backups: &Path) -> Result<Vec<String>> {
    let (from_port, from) = saves
        .iter()
        .max_by_key(|(_, dir)| last_change(dir))
        .context("nenhum save encontrado")?;
    let mut done = vec![format!("Save mais recente: {from_port} ({})", from.display())];
    for (port, dir) in saves.iter().filter(|(_, d)| d != from) {
        let (kept, n) = transfer(from, dir, backups, port)?;
        done.push(format!("{port}: {n} arquivos copiados; o save antigo ficou em {}", kept.display()));
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_transfer_keeps_the_target_first() {
        let root = std::env::temp_dir().join(format!("porthub-saves-{}", std::process::id()));
        let (a, b, k) = (root.join("a").join("storage"), root.join("b").join("storage"), root.join("k"));
        std::fs::create_dir_all(a.join("slot")).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(a.join("slot").join("save.bin"), b"new").unwrap();
        std::fs::write(b.join("old.bin"), b"old").unwrap();
        let (kept, n) = transfer(&a, &b, &k, "vodka").unwrap();
        assert_eq!(n, 1);
        assert_eq!(std::fs::read(b.join("slot").join("save.bin")).unwrap(), b"new");
        assert_eq!(std::fs::read(kept.join("old.bin")).unwrap(), b"old");
        assert!(transfer(&a, &root.join("saves"), &k, "aura").is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
