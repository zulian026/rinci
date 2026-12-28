# Changelog

All notable changes to Rinci are documented here.
Format follows [Keep a Changelog](https://keepachangelog.com/); versions
follow [Semantic Versioning](https://semver.org/).

## [1.0.0] - 2026-12-21

Initial public release.

### Added
- Scan installed applications from Pacman, AUR (foreign packages), Flatpak,
  AppImage, and local user installs, with real icons, versions, install
  dates, and application/cache/user-data size breakdown.
- Detail panel with dependencies, "required by", and local files.
- Safe removal with review → confirm flow: Pacman/AUR and orphan packages
  via a terminal running `sudo pacman -R` (password only in the terminal,
  result watched and recorded), Flatpak via `flatpak uninstall`, and
  AppImage/local/cache/leftover files moved to the system Trash.
- Bulk removal including mixed sources.
- Orphan package page (`pacman -Qdtq`) and leftover-file detection with
  conservative heuristics.
- Persistent removal history, search + `Ctrl+K` palette, five sort orders,
  list/grid views, pagination, per-source filters.
- Dark/light theme and settings (show orphans, protect configuration),
  persisted in `~/.config/rinci/config.json`.
- User-local `install.sh` (build + install without sudo).
