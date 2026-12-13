#!/bin/sh
# Build and install the native Rust desktop application as the desktop user.
set -eu
cd "$(dirname "$0")/.."
cargo build --release --locked --features gui --bin a15kb-gui --jobs 2
GUI_BIN_DIR="$HOME/.local/bin"
GUI_DESKTOP_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
# Replace atomically even if the previous native executable is running.
install -Dm755 target/release/a15kb-gui "$GUI_BIN_DIR/a15kb-gui.new"
mv -f "$GUI_BIN_DIR/a15kb-gui.new" "$GUI_BIN_DIR/a15kb-gui"
install -Dm644 assets/aero-control.svg "${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/scalable/apps/aero-control.svg"
mkdir -p "$GUI_DESKTOP_DIR"
GUI_EXEC=$(printf '%s' "$GUI_BIN_DIR/a15kb-gui" | sed 's/\\/\\\\/g; s/"/\\"/g; s/%/%%/g; s/`/\\`/g; s/\$/\\$/g')
cat > "$GUI_DESKTOP_DIR/a15kb-fans.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Aero Control
GenericName=Controle de ventilação
Comment=Perfis de ventilação e monitoramento do Aero 16
Exec="$GUI_EXEC"
Icon=aero-control
Terminal=false
Categories=System;
StartupNotify=true
StartupWMClass=a15kb-fans
DESKTOP
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$GUI_DESKTOP_DIR"
fi
printf '%s\n' "Interface instalada: $GUI_BIN_DIR/a15kb-gui"
