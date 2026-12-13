//! What a port's log says about its last game run: the card the game saw, the frame rate in the
//! world, and the hitches. VODKA, its forks and Clancy write the same lines (they share larp's
//! host layer):
//!
//! - every 5 s, `<n> fps, <ms> ms/frame (...), <draws> draws/frame; ...`; the samples with over
//!   1000 draws a frame are in the world (menus and loading screens draw a few);
//! - `hitch: frame interval exceeded threshold dt_ms=<ms> ...` (VODKA and its forks);
//! - the card: `host GPU: <name> vendor=...`, `selected hardware adapter name="<name>" ...` or
//!   `selected high-performance adapter adapter=<name> vendor=...`.
//!
//! VODKA's `launcher.log` keeps every run; the last starts at its last `[launcher] Play` line.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub card: Option<String>,
    /// The 5-second averages in the world, in order.
    pub samples: Vec<f64>,
    /// Frame intervals over 250 ms, in ms.
    pub hitches: Vec<f64>,
}

/// The number written just before `word` on `line` (`30.0 fps,` → 30.0).
fn before(line: &str, word: &str) -> Option<f64> {
    let at = line.find(word)?;
    line[..at].split_whitespace().last()?.parse().ok()
}

fn card_of(line: &str) -> Option<String> {
    if !line.contains("vendor=0x") {
        return None;
    }
    if let Some(rest) = line.split("name=\"").nth(1) {
        return rest.split('"').next().map(str::to_owned);
    }
    let rest = line.split("host GPU: ").nth(1).or_else(|| line.split("adapter=").nth(1))?;
    rest.split(" vendor=").next().map(|n| n.trim().to_owned()).filter(|n| !n.is_empty())
}

/// The last run in a log's text.
pub fn last_run(text: &str) -> Run {
    let start = text.rfind("[launcher] Play").unwrap_or(0);
    let mut run = Run::default();
    for line in text[start..].lines() {
        if run.card.is_none()
            && let Some(card) = card_of(line)
        {
            run.card = Some(card);
        }
        if line.contains(" fps, ") && line.contains("draws/frame") {
            if let (Some(fps), Some(draws)) = (before(line, " fps,"), before(line, " draws/frame"))
                && draws > 1000.0
            {
                run.samples.push(fps);
            }
        } else if line.contains("hitch: frame interval")
            && let Some(ms) = line.split("dt_ms=").nth(1).and_then(|r| r.split_whitespace().next()).and_then(|v| v.parse::<f64>().ok())
            && ms > 250.0
        {
            run.hitches.push(ms);
        }
    }
    run
}

impl Run {
    pub fn minutes(&self) -> f64 {
        self.samples.len() as f64 * 5.0 / 60.0
    }

    pub fn average(&self) -> Option<f64> {
        (!self.samples.is_empty()).then(|| self.samples.iter().sum::<f64>() / self.samples.len() as f64)
    }

    /// The 5-second average that 10% of the run fell to or below.
    pub fn low(&self) -> Option<f64> {
        let mut s = self.samples.clone();
        s.sort_by(f64::total_cmp);
        s.get(s.len() / 10).copied()
    }

    pub fn worst_hitch(&self) -> Option<f64> {
        self.hitches.iter().copied().max_by(f64::total_cmp)
    }

    /// Whether the game saw an NVIDIA card's name: on an AMD PC, OptiScaler's `Dxgi` spoofing.
    pub fn sees_nvidia(&self) -> bool {
        self.card.as_deref().is_some_and(|c| c.to_ascii_uppercase().contains("NVIDIA"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_run_is_read_with_its_card_and_world_samples() {
        let log = "\
[launcher] Play • C:\\a\\vodka.exe
[stderr] 2026-12-13T20:15:20Z  INFO larp_gpu::host: host GPU: NVIDIA GeForce RTX 5090 vendor=0x10de device=0x2b85
[stderr] x INFO larp_gpu::host: 25.0 fps, 40.0 ms/frame (1 ms), 9000 draws/frame; dropped
[launcher] Play • C:\\a\\vodka.exe
[stderr] x INFO larp_gpu::host: host device: selected hardware adapter name=\"AMD Radeon RX 9070 XT\" vendor=0x1002 device=0x7550
[stderr] x INFO larp_gpu::host: 60.0 fps, 16.6 ms/frame (0.1 ms preparing), 1 draws/frame; dropped
[stderr] x INFO larp_gpu::host: 30.0 fps, 33.3 ms/frame (1.3 ms preparing), 12175 draws/frame; dropped
[stderr] x INFO larp_gpu::host: 28.0 fps, 35.7 ms/frame (1.3 ms preparing), 11000 draws/frame; dropped
[stderr] x WARN larp_gpu::host: hitch: frame interval exceeded threshold dt_ms=1434.6 present_ms=0.3
[stderr] x WARN larp_gpu::host: hitch: frame interval exceeded threshold dt_ms=120.0 present_ms=0.3
";
        let run = last_run(log);
        assert_eq!(run.card.as_deref(), Some("AMD Radeon RX 9070 XT"));
        assert!(!run.sees_nvidia());
        assert_eq!(run.samples, vec![30.0, 28.0]);
        assert_eq!(run.average(), Some(29.0));
        assert_eq!(run.hitches, vec![1434.6]);
    }

    #[test]
    fn clancy_s_card_line_is_read_too() {
        let line = "2026 INFO clancy_gpu::host: host device: selected high-performance adapter adapter=AMD Radeon RX 9070 XT vendor=0x1002 vram_mb=16191";
        assert_eq!(card_of(line).as_deref(), Some("AMD Radeon RX 9070 XT"));
        assert!(last_run("x: host GPU: NVIDIA GeForce RTX 5090 vendor=0x10de").sees_nvidia());
    }
}
