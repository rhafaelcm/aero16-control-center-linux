#!/bin/sh
# User-local Qt 6 interface; does not change the daemon or enable boot startup.
set -eu
cd "$(dirname "$0")/.."
/usr/bin/python3 -c 'from PyQt6.QtWidgets import QApplication'
GUI_BIN_DIR="$HOME/.local/bin"
GUI_DESKTOP_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
install -Dm755 gui/a15kb_gui.py "$GUI_BIN_DIR/a15kb-gui"
mkdir -p "$GUI_DESKTOP_DIR"
/usr/bin/python3 - "$GUI_BIN_DIR/a15kb-gui" "$GUI_DESKTOP_DIR/a15kb-fans.desktop" <<'PY'
from pathlib import Path
import sys
executable = sys.argv[1]
escaped = executable.replace('\\', '\\\\').replace('"', '\\"').replace('`', '\\`').replace('$', '\\$').replace('%', '%%')
Path(sys.argv[2]).write_text(f'''[Desktop Entry]
Type=Application
Name=Aero 16 — Controle das fans
Comment=Monitorar e controlar separadamente as duas fans do Aero 16
Exec="{escaped}"
Icon=utilities-system-monitor
Terminal=false
Categories=System;
StartupNotify=true
''')
PY
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$GUI_DESKTOP_DIR"
fi
printf '%s\n' "Interface instalada: $GUI_BIN_DIR/a15kb-gui"
