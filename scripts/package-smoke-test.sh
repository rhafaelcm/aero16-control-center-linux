#!/bin/sh
# CI containers only: this installs/removes a package and is not a host test.
set -eu
[ "$(id -u)" = 0 ]
[ -f /.dockerenv ] || [ -f /run/.containerenv ] || { echo 'Run this test only in an isolated container' >&2; exit 1; }
format=$1
package=aero16-control-center-linux
if [ "$format" = deb ]; then
    file=$(find dist -maxdepth 1 -name '*.deb' -print -quit)
    apt-get install --yes "$PWD/$file"
    apt-get install --yes --reinstall "$PWD/$file"
    test "$(dpkg-query -W -f='${Status}' "$package")" = 'install ok installed'
else
    file=$(find dist -maxdepth 1 -name '*.rpm' -print -quit)
    dnf install --assumeyes "$file"
    dnf reinstall --assumeyes "$file"
    rpm -q "$package"
fi
/usr/bin/aero16ctl --version
/usr/bin/aero16-control-center-linux --version
/usr/libexec/$package/daemon --version
[ -f /usr/lib/systemd/system/$package.service ]
[ -f /usr/share/applications/io.github.rhafaelcm.Aero16ControlCenterLinux.desktop ]
[ -x /usr/libexec/$package/update-helper ]
[ -f /etc/xdg/autostart/io.github.rhafaelcm.Aero16ControlCenterLinux.UpdateCheck.desktop ]
systemd-analyze verify --man=no /usr/lib/systemd/system/$package.service
if [ "$format" = deb ]; then apt-get purge --yes "$package"; else dnf remove --assumeyes "$package"; fi
[ ! -e /usr/lib/systemd/system/$package.service ]
[ ! -e /usr/bin/$package ]
[ ! -e /usr/share/applications/io.github.rhafaelcm.Aero16ControlCenterLinux.desktop ]
[ ! -e /etc/xdg/autostart/io.github.rhafaelcm.Aero16ControlCenterLinux.UpdateCheck.desktop ]
