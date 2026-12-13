#!/bin/sh
set -e
if [ "$1" -eq 0 ] && [ -d /run/systemd/system ]; then
    systemctl disable --now aero16-control-center-linux.service
fi
