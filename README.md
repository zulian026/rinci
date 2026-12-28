# Rinci

[![CI](https://github.com/zulian026/rinci/actions/workflows/ci.yml/badge.svg)](https://github.com/zulian026/rinci/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

**Manage and uninstall applications on CachyOS / Arch Linux — with real data, not a simulation.**

Rinci scans the applications actually installed on your system (Pacman, AUR,
Flatpak, AppImage, and local user installs), shows how much space each one
really uses — application files, cache, and user data — and removes them
safely, with a review step before anything is touched.

Built with Rust + [Tauri 2](https://tauri.app); the UI is vanilla
HTML/CSS/JS with no npm dependencies and no CDN. The interface is in
Indonesian. ([README bahasa Indonesia](README.id.md))

![Rinci dark theme](docs/screenshots/rinci-dark.png)

![Rinci light theme](docs/screenshots/rinci-light.png)

*Screenshots use sample data from the UI test harness.*

## Features

### See everything that's installed
- Scans desktop entries and maps them to their real packages: **Pacman**,
  **AUR** (foreign packages), **Flatpak**, **AppImage**, and **local**
  user installs that belong to no package.
- Real icons, versions, install dates, and sizes per application, split
  into **application / cache / user data** in the detail panel.
- Dependencies and "required by" for Pacman/AUR packages, plus the local
  files (cache/config/data folders) each app owns.
- Search (top bar and a `Ctrl+K` command palette), five sort orders,
  list/grid views, pagination, and per-source filters.

### Remove safely
- Every removal goes through **review → confirm**: you see exactly what
  will be removed, whether cache goes too, and the estimated space freed.
  User data and dependencies are always kept.
- **Pacman/AUR packages and orphan packages**: Rinci opens a terminal
  running `sudo pacman -R -- <packages>`. Your password is typed only in
  that terminal — Rinci never asks for or stores it. Rinci watches the
  result and records it in the history; a cancelled or failed removal is
  recorded as such, never as a fake success.
- **Flatpak**: `flatpak uninstall`. **AppImage, local apps, cache, and
  leftover files**: moved to the system Trash (freedesktop), so they can
  be restored. Paths are validated to live under your home directory.
- Bulk removal, including mixed sources, in one review flow.
- **Orphan packages** (`pacman -Qdtq`) and **leftover files** — cache and
  config folders of apps that are no longer installed — each with their
  own review step.
- Persistent **removal history**, dark/light theme, and settings for
  showing orphans and protecting configuration folders from deletion.

## Honest limitations

- Cache/data attribution and leftover detection are **heuristics** based on
  folder names under `~/.cache`, `~/.config`, and `~/.local/share`. They
  can occasionally guess wrong — that's why every removal is reviewed
  first and leftovers go to the Trash, not permanent deletion.
- Freed-space figures are estimates (installed size + cache). Very large
  folders are scanned with an entry budget, so a size can read slightly
  below the true value.
- Pacman removal needs a terminal emulator (kitty preferred) for the
  `sudo` prompt; there is no polkit integration.
- Designed for CachyOS/Arch with a Wayland session; other Arch-based
  systems should work, other distros are untested.

## Download

Prebuilt binaries are on the
[releases page](https://github.com/zulian026/rinci/releases) — currently
[v1.0.0](https://github.com/zulian026/rinci/releases/tag/v1.0.0):

```sh
# download rinci-v1.0.0-linux-x86_64.tar.gz and its .sha256 file, then:
sha256sum -c rinci-v1.0.0-linux-x86_64.tar.gz.sha256
tar -xzf rinci-v1.0.0-linux-x86_64.tar.gz
cd rinci-v1.0.0-linux-x86_64
./install.sh   # user-local install, no sudo
```

The binary was built on CachyOS (glibc 2.44; highest required symbol
GLIBC_2.39) and links dynamically against `webkit2gtk-4.1` and `gtk3`.
On older distributions, install from source instead.

## Install from source

Prerequisites (Arch/CachyOS):

```sh
sudo pacman -S --needed base-devel rust webkit2gtk-4.1 gtk3 librsvg
# plus the Tauri CLI:
cargo install tauri-cli --version "^2"
```

Then clone and run the user-local installer (no sudo needed for the
install itself):

```sh
git clone https://github.com/zulian026/rinci.git
cd rinci
./install.sh
```

`install.sh` builds with `cargo tauri build --no-bundle` and installs the
binary to `~/.local/bin/rinci`, a desktop entry to
`~/.local/share/applications/`, and the icon to the hicolor theme.
Use `./install.sh --skip-build` to install an already-built binary.

Manual build:

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cd src-tauri && cargo tauri build --no-bundle
# binary: src-tauri/target/release/rinci
```

## Keyboard shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+K` | Open the search palette |
| `Esc` | Close palette / dialog |

## Data

- Configuration: `~/.config/rinci/config.json`
- Removal history: `~/.local/share/rinci/history.json`

## Architecture

- `src-tauri/src/lib.rs` — Rust backend: package/desktop-entry scanning
  (parses the local pacman database directly), size accounting, orphan
  and leftover detection, removal (terminal `sudo pacman -R`, flatpak,
  Trash), config/history persistence.
- `ui/index.html` — the entire vanilla frontend in one file.
- `tests/ui-harness.mjs` — headless-Chrome click harness with a mocked
  Tauri `invoke` layer.

## Tests

```sh
cd src-tauri && cargo test
node tests/ui-harness.mjs   # needs Chrome/Chromium (or $CHROME)
```

## License

[MIT](LICENSE) © 2026 Zulian Alhisyam
