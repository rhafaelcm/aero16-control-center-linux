#!/bin/sh
# Validate the model before enabling any EC write access.
set -eu
[ "$(id -u)" = 0 ]
/usr/libexec/aero16-control-center-linux/daemon --check-hardware
if systemctl is-active --quiet a15kb.service; then
    echo 'The legacy a15kb service must be stopped before migration.' >&2
    exit 1
fi
mkdir -p /run/aero16-control-center-linux
chmod 0700 /run/aero16-control-center-linux
exec 9>/run/aero16-control-center-linux/controller.lock
flock -n 9
if [ -e /sys/module/ec_sys/parameters/write_support ]; then
    [ "$(cat /sys/module/ec_sys/parameters/write_support)" = Y ] && exit 0
    modprobe -r ec_sys
fi
modprobe ec_sys write_support=1
