# Contributing

Thanks for your interest in Rinci.

## Setup

You need an Arch-based system (CachyOS/Arch) with:

```sh
sudo pacman -S --needed base-devel rust webkit2gtk-4.1 gtk3 librsvg
cargo install tauri-cli --version "^2"
```

Build and run:

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cd src-tauri && cargo tauri build --no-bundle
./target/release/rinci
```

## Before opening a pull request

- Backend: `cd src-tauri && cargo test`
- Frontend: `node tests/ui-harness.mjs` (needs Chrome/Chromium, or set
  `$CHROME` to its path)
- Keep the UI vanilla — no npm dependencies, no CDN assets.
- Removal paths are safety-critical: never bypass the review → confirm
  flow, never ask for or store passwords, and keep Trash (not permanent
  deletion) for anything under the user's home.

## Reporting bugs

Use the bug report template and include your distro, session
(Wayland/X11, compositor), and the source of the application involved
(Pacman/AUR/Flatpak/AppImage/local).
