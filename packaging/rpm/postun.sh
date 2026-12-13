#!/bin/sh
set -e
if [ -d /run/systemd/system ]; then systemctl daemon-reload; fi
if command -v dbus-send >/dev/null 2>&1; then
    dbus-send --system --print-reply --dest=org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus.ReloadConfig >/dev/null 2>&1 || true
fi
if [ "$1" -eq 0 ]; then
    rm -f /run/aero16-control-center-linux-upgrade-restart
    rm -rf /var/cache/aero16-control-center-linux
fi
