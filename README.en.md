# Build Hub

> 🇺🇸 **English** · 🇧🇷 **[Ler em português](README.md)**

**[⬇ Download the newest version](../../releases)** · Windows 10/11 · English and Portuguese · **[Português](README.md)**

One window for the PC builds made on larp: 28 known builds, split into **AMD** and **NVIDIA**, plus any other you add by its folder.

Every build on the list publishes its source code under the GPL on GitHub, ships no program without that source, and sends you to no download outside GitHub (checked in December 2026). That does not mean each one is good: only that there is no sign of a scam.

Build Hub ships nothing from the game, from any build or from NVIDIA. It downloads each build from its official GitHub page and checks the published SHA-256. It does not download NVIDIA's files: it only checks the signature of a file you already have.

## Notice

- Build Hub owns none of the builds on the list. Each one belongs to its own author; the hub only downloads from its official GitHub page.
- **We take no responsibility for the builds**: not for what they do on your PC, nor for crashes, lost saves, broken files or any other problem.
- **Not every build has been tested.** Only the ones marked "tested" (VODKA, Whiskey, Sherex AMD and Clancy) were used on a real PC, an RX 9070 XT. The others were added after reading their code and their page.
- We checked that each build publishes its source code and sends you to no download outside GitHub, but that does not guarantee it is safe or that it works.
- The hub ships no game files and no NVIDIA files: you need your own copy of the game.
- Back up your saves before trying a new build.

The language (English or Portuguese) is chosen at the top of the window; the first time, the hub follows the language of Windows.

**Use at your own risk.** This notice shows the first time the hub opens and goes away only after "I understand and accept"; it stays at the top of the Builds page.

## Pages

| Page | What it does |
|---|---|
| **Builds** | At the top, the **"Which build for your PC?"** filter: choose the graphics card, video memory and RAM (or click **Use this PC's**) and the hub shows the recommended build and the other suggested ones, in order. Below, the list of builds for **AMD Radeon** or **NVIDIA GeForce** (the ones that run on both appear on both), with each one's download count. Installed builds are at the top, the ones not on the PC below. The hub finds builds already installed (Desktop, Downloads, Documents, `C:\Games`) and adds a build by its folder. It shows each one's newest version and downloads it to a new, empty folder (updates are left to each build's own launcher). |
| **Neural rendering** | Installs, fixes and removes AMDNR for each build, finds NeuralHub and downloads its official installer (only with the published SHA-256). Checks the `nvngx_dlssnr.dll` you choose: it needs NVIDIA's valid digital signature and version 310.8 or newer. Has optional links to DLSS, Ray Reconstruction and frame generation on TechPowerUp. |
| **Saves** | Backs up each save and copies progress from one build to another. Also has **Unify saves**: the save changed last goes to the other builds of the same format, always with a backup first. larp 1.3 and AURA use the `saves` format; VODKA, forks and Clancy use `storage`. |
| **Map** | The map of Leonida ready made, with **over 8,700 places** from [Open GTA 6 Map](https://github.com/fbritoferreira/gta6) (CC BY 4.0): collectibles, activities, crime and places, in groups with icons and counts. The map stays sharp at any zoom (mouse wheel, drag, double click); zoomed out, pins become bubbles with how many there are. Clicking a pin opens a card with the description, photo and **"Found it"**; progress is kept on the PC. Has search, filters (hide what was found, standard edition without the Ultimate items), **my points** and lists to import and export. The data is downloaded from the project's site the first time and kept in `BuildHub-dados\mapa\opengta6`. Under **Link to the game**, the test that compares two save backups so the map can one day tick items by itself. |
| **Performance** | **Which build to use on this PC:** by the graphics card and by what the logs measured. Shows the last time each build ran: card seen by the game, average FPS, worst 10% and hitches. Warns when the game saw an NVIDIA card on an AMD PC. |
| **PC** | Checks the page file, with the reason and the steps. Under **Open programs**, lists the ones that weigh on the game (browsers, OBS, Discord, Spotify, Steam, Epic and other launchers) and closes each one or all the ticked ones: first it asks the program to close, like clicking the X; if it stays open, **Force** appears. Nothing from Windows or the graphics driver goes on the list. |

## Where things are

- `buildhub.ini`, next to `BuildHub.exe`: the builds' folders and the language.
- `BuildHub-dados\backups`: the save backups.
- `BuildHub-dados\downloads`: the NeuralHub installer.
- `BuildHub-dados\mapa`: what you found (`pegos.txt`), the filters (`filtros.txt`), your own points (`pontos.tsv`) and the exported lists.
- `BuildHub-dados\mapa\opengta6`: the copy of the Open GTA 6 Map data, map tiles, pins and photos (can be deleted: the hub downloads it again).

## Building

Needs Rust (the version is in `rust-toolchain.toml`) on Windows:

```
cargo build --release
```

The program ends up in `target\release\BuildHub.exe`. To publish a test version: **Actions** page → **release** → **Run workflow**, with the version name (for example `teste5`).

## License

GPL-3.0-or-later (see `LICENSE`). Where the code comes from is in `NOTICE`.
