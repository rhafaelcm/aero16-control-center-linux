#!/bin/sh
# Optional physical test from the source checkout; does not overwrite packages.
set -eu
cd "$(dirname "$0")/.."
[ "$(id -u)" = 0 ]
for unit in aero16-control-center-linux.service a15kb.service; do
    if systemctl is-active --quiet "$unit"; then echo "Stop $unit before testing" >&2; exit 1; fi
done
binary="$PWD/target/release/aero16-control-centerd"
"$binary" --diagnose
flock -n /run/aero16-control-center-linux/controller.lock sh -c 'modprobe -r ec_sys && modprobe ec_sys write_support=1'
readonly_ec() {
    flock -n /run/aero16-control-center-linux/controller.lock sh -c 'modprobe -r ec_sys && modprobe ec_sys write_support=0'
}
trap readonly_ec EXIT
"$binary" --test-fans --experimental-aero16-ke5
sleep 8
"$binary" --diagnose
