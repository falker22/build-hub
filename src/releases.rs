//! A port's newest release on GitHub, and its install into a new folder.
//!
//! The hub asks GitHub's API for the repository's releases and takes the newest one, not a
//! draft nor a pre-release, that has the port's Windows package ([`Port::asset`]). The download
//! is checked against its size and a SHA-256 the same release publishes: the asset's `digest`
//! (GitHub's own), a line of its `SHA256SUMS.txt`, or a `<name>.sha256` beside it. A package
//! with none of these is not installed. Updates of an installed port are left to its own
//! launcher, which knows what to keep (settings, caches, shader folders).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};

use crate::amdnr::{Json, parse_json};
use crate::ports::Port;
use crate::util::Progress;

/// What the hub writes in a folder it installed a port in: the release's tag.
pub const MARK: &str = "buildhub-installed.txt";
/// The same, from the first test versions (called Port Hub).
const OLD_MARK: &str = "porthub-installed.txt";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub asset: String,
    pub url: String,
    pub size: u64,
    pub sha: Sha,
    /// How many times this build's Windows package was downloaded, all its versions together
    /// (GitHub counts each file; the page does not show it).
    pub downloads: u64,
}

/// Where the package's SHA-256 comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sha {
    /// Upper-case hex, as GitHub lists it.
    Known(String),
    /// A `SHA256SUMS.txt` of the release (its address), with a line for the package.
    Sums(String),
    /// A `<name>.sha256` of the release (its address).
    Single(String),
}

fn hex(s: &str) -> Option<String> {
    (s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())).then(|| s.to_ascii_uppercase())
}

fn num(v: Option<&Json>) -> u64 {
    match v {
        Some(Json::Num(n)) if *n > 0.0 => *n as u64,
        _ => 0,
    }
}

/// The newest release of the list GitHub gave (`text`, newest first) with `port`'s package.
/// Pre-releases count only for a port that publishes nothing else ([`Port::pre`]).
pub fn release_in(text: &str, port: &Port) -> Option<Release> {
    let json = parse_json(text)?;
    let ours = |r: &&Json| r.get("tag_name").and_then(Json::str).is_some_and(port.tag) && !r.get("draft").is_some_and(Json::truth);
    let downloads: u64 = json
        .arr()
        .iter()
        .filter(ours)
        .flat_map(|r| r.get("assets").map_or(&[][..], Json::arr))
        .filter(|a| a.get("name").and_then(Json::str).is_some_and(port.asset))
        .map(|a| num(a.get("download_count")))
        .sum();
    json.arr().iter().filter(ours).filter(|r| port.pre || !r.get("prerelease").is_some_and(Json::truth)).find_map(|rel| {
        if !rel.get("tag_name").and_then(Json::str).is_some_and(port.tag) {
            return None;
        }
        let assets = rel.get("assets").map_or(&[][..], Json::arr);
        let field = |a: &Json, k: &str| a.get(k).and_then(Json::str).unwrap_or_default().to_owned();
        let pkg = assets.iter().find(|a| a.get("name").and_then(Json::str).is_some_and(port.asset))?;
        let name = field(pkg, "name");
        let by_name = |n: &str| assets.iter().find(|a| a.get("name").and_then(Json::str).is_some_and(|x| x.eq_ignore_ascii_case(n))).map(|a| field(a, "browser_download_url"));
        let sha = pkg
            .get("digest")
            .and_then(Json::str)
            .and_then(|d| d.strip_prefix("sha256:"))
            .and_then(hex)
            .map(Sha::Known)
            .or_else(|| by_name("SHA256SUMS.txt").map(Sha::Sums))
            .or_else(|| by_name(&format!("{name}.sha256")).map(Sha::Single))?;
        let size = num(pkg.get("size"));
        Some(Release { tag: field(rel, "tag_name"), asset: name, url: field(pkg, "browser_download_url"), size, sha, downloads })
    })
}

/// The newest release of `port`.
pub fn latest(port: &Port) -> Result<Release> {
    let url = format!("https://api.github.com/repos/{}/releases?per_page=30", port.repo);
    let text = clancy_net::text(&url).with_context(|| trf!("perguntando ao GitHub pelas versões de {}", "asking GitHub for the versions of {}", port.name))?;
    release_in(&text, port).with_context(|| trf!("nenhuma versão de {} com o pacote do Windows e um SHA-256 publicado", "no version of {} with the Windows package and a published SHA-256", port.name))
}

/// The SHA-256 a `SHA256SUMS.txt` lists for `name` (`<hex>  <name>` or `<hex> *<name>`).
fn sum_for(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|l| {
        let mut parts = l.split_whitespace();
        let (h, n) = (parts.next()?, parts.next()?);
        n.trim_start_matches('*').eq_ignore_ascii_case(name).then(|| hex(h)).flatten()
    })
}

impl Release {
    /// The SHA-256 the release publishes for the package.
    pub fn expected_sha(&self) -> Result<String> {
        match &self.sha {
            Sha::Known(h) => Ok(h.clone()),
            Sha::Sums(url) => sum_for(&clancy_net::text(url)?, &self.asset).with_context(|| trf!("SHA256SUMS.txt não lista {}", "SHA256SUMS.txt does not list {}", self.asset)),
            Sha::Single(url) => clancy_net::text(url)?.split_whitespace().next().and_then(hex).with_context(|| trf!("{}.sha256 sem um SHA-256", "{}.sha256 without a SHA-256", self.asset)),
        }
    }
}

/// Whether `dir` is missing or empty: the hub installs only into such a folder.
pub fn empty(dir: &Path) -> bool {
    std::fs::read_dir(dir).map_or(true, |mut d| d.next().is_none())
}

/// Downloads `release`, checks it, and unpacks it into `dir` (missing or empty).
pub fn install(release: &Release, dir: &Path, progress: &Progress) -> Result<PathBuf> {
    let say = |s: String| {
        if let Ok(mut p) = progress.lock() {
            *p = s;
        }
    };
    ensure!(empty(dir), "{}", trf!("a pasta {} não está vazia: escolha uma pasta nova", "the folder {} is not empty: choose a new folder", dir.display()));
    std::fs::create_dir_all(dir).with_context(|| trf!("criando {}", "creating {}", dir.display()))?;
    say(trf!("{}: conferindo o SHA-256 publicado", "{}: checking the published SHA-256", release.asset));
    let expected = release.expected_sha()?;
    let zip = dir.join(format!(".buildhub-{}", release.asset));
    let result = (|| -> Result<()> {
        clancy_net::download(&release.url, &zip, |done, total| {
            let total = total.unwrap_or(release.size).max(1);
            say(trf!("Baixando {}: {} de {} MB", "Downloading {}: {} of {} MB", release.asset, done >> 20, total >> 20));
        })?;
        let size = std::fs::metadata(&zip)?.len();
        if release.size > 0 && size != release.size {
            bail!("{}", trf!("{}: tamanho {size}, o GitHub diz {}", "{}: size {size}, GitHub says {}", release.asset, release.size));
        }
        say(trf!("{}: conferindo o arquivo baixado", "{}: checking the downloaded file", release.asset));
        let got = clancy_net::sha256_file(&zip)?;
        if !got.eq_ignore_ascii_case(&expected) {
            bail!("{}", trf!("{}: SHA-256 diferente do publicado ({got} em vez de {expected}); nada foi instalado", "{}: SHA-256 differs from the published one ({got} instead of {expected}); nothing was installed", release.asset));
        }
        say(trf!("{}: extraindo", "{}: unpacking", release.asset));
        clancy_net::unzip(&zip, dir, &[])?;
        Ok(())
    })();
    let _ = std::fs::remove_file(&zip);
    result?;
    std::fs::write(dir.join(MARK), format!("{}\r\n{}\r\n{}\r\n", release.tag, release.asset, expected))?;
    say(trf!("{} instalado em {}", "{} installed in {}", release.tag, dir.display()));
    Ok(dir.to_owned())
}

/// The tag the hub installed in `dir`, if it did.
pub fn installed_tag(dir: &Path) -> Option<String> {
    [MARK, OLD_MARK].iter().find_map(|m| std::fs::read_to_string(dir.join(m)).ok())?.lines().next().map(str::to_owned).filter(|t| !t.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::by_id;

    const LIST: &str = r#"[
      {"tag_name":"v0.8.0-rc1","draft":false,"prerelease":true,"assets":[{"name":"vodka-win64.zip","size":1,"browser_download_url":"https://x/rc","download_count":5}]},
      {"tag_name":"v0.7.0","draft":false,"prerelease":false,"assets":[
        {"name":"vodka-win64.zip","size":123,"browser_download_url":"https://x/v","digest":null,"download_count":100},
        {"name":"SHA256SUMS.txt","size":9,"browser_download_url":"https://x/sums"}]},
      {"tag_name":"rdna-1.13.28","draft":false,"prerelease":false,"assets":[
        {"name":"Sherex-RDNA-1.13.28-win64.zip","size":5,"browser_download_url":"https://x/r","digest":"sha256:aa"}]},
      {"tag_name":"v1.15.28","draft":false,"prerelease":false,"assets":[
        {"name":"Sherex-AMD-1.15.28-win64.zip","size":7,"browser_download_url":"https://x/s","digest":"sha256:0fcc0d50bca39a522c2d0baf2d7551d56680827b1914edeaab642fac0acdc675"}]},
      {"tag_name":"v1.8.0","draft":false,"prerelease":false,"assets":[
        {"name":"Clancy-1.8.0.zip","size":8,"browser_download_url":"https://x/c"},
        {"name":"Clancy-1.8.0.zip.sha256","size":64,"browser_download_url":"https://x/c.sha256"}]}
    ]"#;

    #[test]
    fn the_newest_release_with_the_package_and_a_sha_is_taken() {
        let v = release_in(LIST, by_id("vodka").unwrap()).unwrap();
        assert_eq!((v.tag.as_str(), v.size, &v.sha), ("v0.7.0", 123, &Sha::Sums("https://x/sums".into())));
        assert_eq!(v.downloads, 105, "every version's package counts, the test one too");
        let s = release_in(LIST, by_id("sherex").unwrap()).unwrap();
        assert_eq!(s.tag, "v1.15.28");
        assert_eq!(s.sha, Sha::Known("0FCC0D50BCA39A522C2D0BAF2D7551D56680827B1914EDEAAB642FAC0ACDC675".into()));
        let c = release_in(LIST, by_id("clancy").unwrap()).unwrap();
        assert_eq!(c.sha, Sha::Single("https://x/c.sha256".into()));
        assert!(release_in(LIST, by_id("whiskey").unwrap()).is_none());
    }

    #[test]
    fn a_sums_file_gives_the_line_of_the_package() {
        let h = "a".repeat(64);
        let sums = format!("{}  other.zip\n{h} *vodka-win64.zip\n", "b".repeat(64));
        assert_eq!(sum_for(&sums, "VODKA-win64.zip"), Some(h.to_ascii_uppercase()));
        assert_eq!(sum_for(&sums, "missing.zip"), None);
    }
}
