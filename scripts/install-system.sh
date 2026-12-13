#!/bin/sh
# Invoked by install_server.sh after an unprivileged build.
set -eu
[ "$(id -u)" = 0 ]
project_dir=$1
profile=$2
enable=$3
case "$profile" in ''|--experimental-aero16-ke5) ;; *) exit 2 ;; esac
case "$enable" in yes|no) ;; *) exit 2 ;; esac
if [ "$(cat /sys/class/dmi/id/product_name)" = 'AERO 16 KE5' ] && [ -z "$profile" ]; then
    echo 'Aero 16 requires --experimental-aero16-ke5; run the read-only diagnostic first.' >&2
    exit 1
fi
systemctl stop a15kb.service 2>/dev/null || true
install -Dm755 "$project_dir/target/release/a15kb" /usr/local/sbin/a15kb
install -Dm755 "$project_dir/scripts/a15kbctl" /usr/local/bin/a15kbctl
install -Dm755 "$project_dir/scripts/prepare-ec.sh" /usr/local/libexec/a15kb-prepare-ec
cat > /etc/systemd/system/a15kb.service <<UNIT
[Unit]
Description=Gigabyte Aero fan control (experimental Aero 16 profile)
After=dbus.service

[Service]
Type=dbus
ExecStartPre=/usr/local/libexec/a15kb-prepare-ec
ExecStart=/usr/local/sbin/a15kb $profile
User=root
BusName=com.offbyond.a15kb
TimeoutStopSec=10
Restart=no
UMask=0077

[Install]
WantedBy=multi-user.target
UNIT
# Limit hardware-control calls to administrators. No D-Bus auto-activation:
# stopping the service must keep it stopped.
cat > /etc/dbus-1/system.d/com.offbyond.a15kb.conf <<'POLICY'
<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-BUS Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <policy context="default">
    <deny send_destination="com.offbyond.a15kb"/>
  </policy>
  <policy user="root">
    <allow own="com.offbyond.a15kb"/>
    <allow send_destination="com.offbyond.a15kb"/>
  </policy>
  <policy group="sudo">
    <allow send_destination="com.offbyond.a15kb"/>
  </policy>
</busconfig>
POLICY
busctl --system call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus ReloadConfig
systemctl daemon-reload
if [ "$enable" = yes ]; then systemctl enable a15kb.service; fi
systemctl start a15kb.service
systemctl --no-pager --full status a15kb.service
