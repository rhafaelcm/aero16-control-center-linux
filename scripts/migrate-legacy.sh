#!/bin/sh
# Explicit migration of the known manual installation; not a package hook.
set -eu
package=aero16-control-center-linux
if [ "${1:-}" = --root ]; then
    [ "$(id -u)" = 0 ]
    source_deb=$2
    expected=$3
    install -d -m700 /var/backups/aero16-control-center-linux
    backup=$(mktemp -d /var/backups/aero16-control-center-linux/migration.XXXXXX)
    cp -- "$source_deb" "$backup/new.deb"
    printf '%s  %s\n' "$expected" "$backup/new.deb" | sha256sum --check --status
    [ "$(dpkg-deb -f "$backup/new.deb" Package)" = "$package" ]
    [ "$(dpkg-deb -f "$backup/new.deb" Architecture)" = amd64 ]
    legacy_active=no
    if systemctl is-active --quiet a15kb.service; then legacy_active=yes; fi
    legacy_enabled=$(systemctl is-enabled a15kb.service 2>/dev/null || true)
    # Archive only explicitly inventoried legacy files, never entire system trees.
    set --
    for relative in etc/systemd/system/a15kb.service etc/dbus-1/system.d/com.offbyond.a15kb.conf \
        usr/local/sbin/a15kb usr/local/bin/a15kbctl usr/local/libexec/a15kb-prepare-ec; do
        if [ -e "/$relative" ]; then set -- "$@" "$relative"; fi
    done
    tar -C / -cpf "$backup/system.tar" "$@"
    # Invoked indirectly by the EXIT trap; ShellCheck 0.9 reports SC2317,
    # while newer versions report SC2329 for this same callback.
    # shellcheck disable=SC2317,SC2329
    rollback() {
        echo "Migration failed; restoring legacy installation from $backup" >&2
        systemctl disable --now "$package.service" 2>/dev/null || true
        dpkg --remove "$package" 2>/dev/null || true
        tar -C / -xpf "$backup/system.tar"
        systemctl daemon-reload
        dbus-send --system --print-reply --dest=org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus.ReloadConfig >/dev/null 2>&1 || true
        if [ "$legacy_enabled" = enabled ]; then systemctl enable a15kb.service; fi
        if [ "$legacy_active" = yes ]; then systemctl start a15kb.service; fi
    }
    trap rollback EXIT
    systemctl disable --now a15kb.service 2>/dev/null || true
    for relative do rm -f "/$relative"; done
    systemctl daemon-reload
    dbus-send --system --print-reply --dest=org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus.ReloadConfig >/dev/null 2>&1 || true
    apt-get install --yes "$backup/new.deb"
    systemctl is-active --quiet "$package.service"
    [ "$(systemctl is-enabled "$package.service")" = enabled ]
    /usr/bin/aero16ctl status
    trap - EXIT
    printf 'Legacy system backup: %s\n' "$backup"
    exit 0
fi
[ "$(id -u)" != 0 ] || { echo 'Run this migration as your desktop user, not with sudo.' >&2; exit 1; }
[ "$#" = 1 ] || { echo 'Usage: migrate-legacy.sh /path/to/released-package.deb' >&2; exit 2; }
deb=$(realpath "$1")
[ "$(dpkg-deb -f "$deb" Package)" = "$package" ]
[ "$(dpkg-deb -f "$deb" Architecture)" = amd64 ]
name=$(basename "$deb")
manifest=$(dirname "$deb")/SHA256SUMS
[ -f "$manifest" ] || { echo 'Download SHA256SUMS next to the DEB before migration.' >&2; exit 1; }
expected=$(awk -v name="$name" '$2 == name {print $1}' "$manifest")
[ "${#expected}" = 64 ]
case "$expected" in *[!0123456789abcdefABCDEF]*) echo 'Invalid checksum manifest' >&2; exit 1 ;; esac
parent="${XDG_CACHE_HOME:-$HOME/.cache}/$package"
mkdir -p "$parent"
user_backup=$(mktemp -d "$parent/legacy.XXXXXX")
for relative in .local/bin/a15kb-gui .local/share/applications/a15kb-fans.desktop \
    .local/share/icons/hicolor/scalable/apps/aero-control.svg; do
    if [ -e "$HOME/$relative" ]; then
        mkdir -p "$user_backup/$(dirname "$relative")"
        cp -p "$HOME/$relative" "$user_backup/$relative"
    fi
done
for pid in $(pgrep -u "$(id -u)" -x a15kb-gui || true); do
    case "$(readlink "/proc/$pid/exe" 2>/dev/null || true)" in
        "$HOME/.local/bin/a15kb-gui"|"$HOME/.local/bin/a15kb-gui (deleted)") kill -TERM "$pid" ;;
    esac
done
pkexec /bin/sh "$(realpath "$0")" --root "$deb" "$expected"
for relative in .local/bin/a15kb-gui .local/share/applications/a15kb-fans.desktop \
    .local/share/icons/hicolor/scalable/apps/aero-control.svg; do
    rm -f "$HOME/$relative"
done
if command -v update-desktop-database >/dev/null 2>&1; then update-desktop-database "$HOME/.local/share/applications"; fi
printf 'Legacy user files backed up in %s\n' "$user_backup"
