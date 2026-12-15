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
[ ! -e /etc/xdg/autostart/io.github.rhafaelcm.Aero16ControlCenterLinux.UpdateCheck.desktop ]
systemd-analyze verify --man=no /usr/lib/systemd/system/$package.service
if [ "$format" = deb ]; then apt-get purge --yes "$package"; else dnf remove --assumeyes "$package"; fi
[ ! -e /usr/lib/systemd/system/$package.service ]
[ ! -e /usr/bin/$package ]
[ ! -e /usr/share/applications/io.github.rhafaelcm.Aero16ControlCenterLinux.desktop ]
[ ! -e /etc/xdg/autostart/io.github.rhafaelcm.Aero16ControlCenterLinux.UpdateCheck.desktop ]

# Exercise the obsolete conffile upgrade, not just a fresh installation.
legacy=$(mktemp -d /tmp/aero16-legacy-package.XXXXXX)
trap 'rm -rf "$legacy"' EXIT HUP INT TERM
autostart=/etc/xdg/autostart/io.github.rhafaelcm.Aero16ControlCenterLinux.UpdateCheck.desktop
mkdir -p "$legacy/root/etc/xdg/autostart"
printf '[Desktop Entry]\nType=Application\nName=Old update check\nExec=/usr/bin/aero16-control-center-linux --background-update\n' > "$legacy/root$autostart"
if [ "$format" = deb ]; then
    mkdir -p "$legacy/root/DEBIAN"
    printf 'Package: %s\nVersion: 1.2.1\nArchitecture: amd64\nMaintainer: Package Test <test@example.invalid>\nDescription: Legacy autostart migration fixture\n' "$package" > "$legacy/root/DEBIAN/control"
    printf '%s\n' "$autostart" > "$legacy/root/DEBIAN/conffiles"
    dpkg-deb --root-owner-group --build "$legacy/root" "$legacy/old.deb"
    apt-get install --yes "$legacy/old.deb"
else
    mkdir -p "$legacy/BUILD" "$legacy/BUILDROOT" "$legacy/RPMS" "$legacy/SOURCES" "$legacy/SPECS" "$legacy/SRPMS"
    cat > "$legacy/SPECS/old.spec" <<SPEC
Name: $package
Version: 1.2.1
Release: 1
Summary: Legacy autostart migration fixture
License: MIT
BuildArch: x86_64
%description
Legacy autostart migration fixture.
%install
mkdir -p %{buildroot}/etc/xdg/autostart
cp $legacy/root$autostart %{buildroot}$autostart
%files
%config(noreplace) $autostart
SPEC
    rpmbuild -bb --define "_topdir $legacy" "$legacy/SPECS/old.spec"
    dnf install --assumeyes "$legacy/RPMS/x86_64/$package-1.2.1-1.x86_64.rpm"
fi
[ -f "$autostart" ]
printf '# Administrator modification\n' >> "$autostart"
if [ "$format" = deb ]; then apt-get install --yes "$PWD/$file"; else dnf install --assumeyes "$file"; fi
[ ! -e "$autostart" ]
if /usr/bin/aero16-control-center-linux --background-update > "$legacy/argument.log" 2>&1; then
    echo 'Removed background argument was unexpectedly accepted' >&2
    exit 1
fi
usage_message='Usage: aero16-control-center-linux'
case "$(cat "$legacy/argument.log")" in *"$usage_message"*) ;; *) cat "$legacy/argument.log"; exit 1 ;; esac
if [ "$format" = deb ]; then apt-get purge --yes "$package"; else dnf remove --assumeyes "$package"; fi
[ ! -e "$autostart" ]
