#!/bin/sh
# Rinci user-local installer — no sudo required.
# Usage: ./install.sh [--skip-build]
# In a release tarball the prebuilt ./rinci binary is used as-is;
# from a source checkout it builds with cargo tauri first.
set -eu

cd "$(dirname "$0")"

if [ -x "./rinci" ]; then
    BIN="./rinci"
else
    BIN="src-tauri/target/release/rinci"
fi

if [ "$BIN" != "./rinci" ] && [ "${1:-}" != "--skip-build" ]; then
    export PATH="$HOME/.cargo/bin:$PATH"
    if ! command -v cargo-tauri >/dev/null 2>&1; then
        echo "cargo-tauri not found. Install it with:" >&2
        echo '  cargo install tauri-cli --version "^2"' >&2
        exit 1
    fi
    (cd src-tauri && cargo tauri build --no-bundle)
fi

if [ ! -x "$BIN" ]; then
    echo "Binary not found at $BIN — build first (run without --skip-build)." >&2
    exit 1
fi

mkdir -p "$HOME/.local/bin" \
         "$HOME/.local/share/applications" \
         "$HOME/.local/share/icons/hicolor/128x128/apps" \
         "$HOME/.local/share/icons/hicolor/scalable/apps"

install -m 0755 "$BIN" "$HOME/.local/bin/rinci"
install -m 0644 assets/rinci.png \
    "$HOME/.local/share/icons/hicolor/128x128/apps/rinci.png"
install -m 0644 assets/rinci.svg \
    "$HOME/.local/share/icons/hicolor/scalable/apps/rinci.svg"

# Desktop entry with an absolute Exec so launchers find the binary even
# when ~/.local/bin is not on the session PATH.
sed "s|^Exec=rinci$|Exec=$HOME/.local/bin/rinci|" assets/rinci.desktop \
    > "$HOME/.local/share/applications/rinci.desktop"
chmod 0644 "$HOME/.local/share/applications/rinci.desktop"

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$HOME/.local/share/applications" || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q "$HOME/.local/share/icons/hicolor" || true
fi

echo "Rinci installed: $HOME/.local/bin/rinci"
echo "Launch it from your application launcher (search: Rinci) or run: rinci"
