#!/bin/sh
set -e
if [ -f /run/aero16-control-center-linux-upgrade-restart ]; then
    systemctl try-restart aero16-control-center-linux.service
    rm -f /run/aero16-control-center-linux-upgrade-restart
fi
