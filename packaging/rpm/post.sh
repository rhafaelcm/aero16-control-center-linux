#!/bin/sh
set -e
unit=aero16-control-center-linux.service
if command -v dbus-send >/dev/null 2>&1; then
    dbus-send --system --print-reply --dest=org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus.ReloadConfig >/dev/null 2>&1 || true
fi
if [ -d /run/systemd/system ]; then
    systemctl daemon-reload
    if [ "$1" -eq 1 ]; then
        systemctl enable --now "$unit"
    elif systemctl is-active --quiet "$unit"; then
        : > /run/aero16-control-center-linux-upgrade-restart
    fi
fi
