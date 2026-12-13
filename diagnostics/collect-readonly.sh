#!/bin/sh
# Read-only EC/ACPI collection for the locally identified Aero 16 KE5.
set -eu
[ "$(id -u)" = 0 ] || { echo 'Run with pkexec or sudo' >&2; exit 1; }
[ "$(cat /sys/class/dmi/id/sys_vendor)" = GIGABYTE ]
[ "$(cat /sys/class/dmi/id/product_name)" = 'AERO 16 KE5' ]
[ "$(cat /sys/class/dmi/id/product_version)" = P86VE ]
exec 9>/run/aero16-control-center-linux/controller.lock
flock -sn 9
# Do not enable EC writes.
modprobe ec_sys write_support=0
printf 'ec_sys write_support: '
cat /sys/module/ec_sys/parameters/write_support
printf '\nDMI\n'
for f in sys_vendor product_name product_version bios_version; do
    printf '%s: ' "$f"
    cat "/sys/class/dmi/id/$f"
done
printf '\nOriginal aero16-control-centerd offsets (unverified interpretation)\n'
python3 - <<'PY'
import os, time
fd = os.open('/sys/kernel/debug/ec/ec0/io', os.O_RDONLY)
try:
    for sample in range(3):
        values = {hex(off): os.pread(fd, size, off).hex() for off, size in
                  [(0x06,1),(0x08,1),(0x0c,1),(0x60,2),(0xb0,2),(0xfc,4)]}
        print(values, flush=True)
        time.sleep(1)
finally:
    os.close(fd)
PY
printf '\nACPI dump\n'
acpidump -n DSDT
