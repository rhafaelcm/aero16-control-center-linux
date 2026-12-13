#!/bin/sh
# Install a root-owned binary, then run the bounded Aero 16 test.
set -eu
cd "$(dirname "$0")/.."
[ "$(id -u)" = 0 ]
if systemctl is-active --quiet a15kb.service; then
    echo 'Stop a15kb.service before testing' >&2
    exit 1
fi
install -m 0755 target/release/a15kb /usr/local/sbin/a15kb
/usr/local/sbin/a15kb --diagnose
# A lock prevents reloading ec_sys while another a15kb process is running.
flock -n /run/a15kb.lock sh -c 'modprobe -r ec_sys && modprobe ec_sys write_support=1'
readonly_ec() {
    flock -n /run/a15kb.lock sh -c 'modprobe -r ec_sys && modprobe ec_sys write_support=0'
}
trap readonly_ec EXIT
/usr/local/sbin/a15kb --test-fans --experimental-aero16-ke5
sleep 8
/usr/local/sbin/a15kb --diagnose
