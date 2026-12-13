#!/bin/sh
# Build as the user, elevate only the installation step. Boot startup is opt-in.
set -eu
cd "$(dirname "$0")"
profile=''
enable=no
for arg in "$@"; do
    case "$arg" in
        --experimental-aero16-ke5) profile=$arg ;;
        --enable) enable=yes ;;
        *) echo "Usage: $0 [--experimental-aero16-ke5] [--enable]" >&2; exit 2 ;;
    esac
done
cargo build --release --locked --bin a15kb
if [ "$(id -u)" = 0 ]; then
    exec /bin/sh "$PWD/scripts/install-system.sh" "$PWD" "$profile" "$enable"
elif command -v pkexec >/dev/null 2>&1 && [ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]; then
    exec pkexec /bin/sh "$PWD/scripts/install-system.sh" "$PWD" "$profile" "$enable"
else
    exec sudo /bin/sh "$PWD/scripts/install-system.sh" "$PWD" "$profile" "$enable"
fi
