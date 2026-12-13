#!/bin/sh
# Validate the exact physical mapping before installing/starting the service.
set -eu
cd "$(dirname "$0")/.."
[ "$(id -u)" = 0 ]
./diagnostics/run-test.sh
baseline=$(/usr/local/sbin/a15kb --diagnose | sed -n 's/.*modes=/modes=/p')
cleanup() {
    systemctl stop a15kb.service || true
    flock -n /run/a15kb.lock sh -c 'modprobe -r ec_sys && modprobe ec_sys write_support=0' || true
}
trap cleanup EXIT
./scripts/install-system.sh "$PWD" --experimental-aero16-ke5 no
/usr/local/bin/a15kbctl status
/usr/local/bin/a15kbctl manual 70 50
sleep 6
/usr/local/bin/a15kbctl status
# Both arguments must be checked before changing either register.
before=$(busctl --system --json=short get-property com.offbyond.a15kb /com/offbyond/a15kb/Controller1 com.offbyond.a15kb.Controller1 FixedFanSpeeds)
if busctl --system set-property com.offbyond.a15kb /com/offbyond/a15kb/Controller1 com.offbyond.a15kb.Controller1 FixedFanSpeeds '(dd)' 0.8 0.1; then
    echo 'Invalid fan command was incorrectly accepted' >&2
    exit 1
fi
after=$(busctl --system --json=short get-property com.offbyond.a15kb /com/offbyond/a15kb/Controller1 com.offbyond.a15kb.Controller1 FixedFanSpeeds)
[ "$before" = "$after" ]
systemctl stop a15kb.service
current=$(/usr/local/sbin/a15kb --diagnose | sed -n 's/.*modes=/modes=/p')
[ "$baseline" = "$current" ]
echo 'Service SIGTERM restored the startup flags and both setpoints.'
systemctl start a15kb.service
/usr/local/bin/a15kbctl status
[ "$(systemctl is-enabled a15kb.service)" = disabled ]
echo 'Verified: service active; boot startup disabled.'
trap - EXIT
