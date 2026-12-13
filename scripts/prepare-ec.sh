#!/bin/sh
# Root only. Coordinate module setup with a15kb's process lock.
set -eu
[ "$(id -u)" = 0 ]
[ "$(cat /sys/class/dmi/id/sys_vendor)" = GIGABYTE ]
case "$(cat /sys/class/dmi/id/product_name)" in
    'AERO 15 KB') ;;
    'AERO 16 KE5')
        [ "$(cat /sys/class/dmi/id/product_version)" = P86VE ]
        [ "$(cat /sys/class/dmi/id/bios_version)" = FB12 ] ;;
    *) echo 'Unsupported hardware' >&2; exit 1 ;;
esac
exec 9>/run/a15kb.lock
flock -n 9
if [ -e /sys/module/ec_sys/parameters/write_support ]; then
    [ "$(cat /sys/module/ec_sys/parameters/write_support)" = Y ] && exit 0
    modprobe -r ec_sys
fi
modprobe ec_sys write_support=1
