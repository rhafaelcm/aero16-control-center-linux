#!/bin/sh
# Native binary package assembly; never installs anything on the build host.
set -eu
umask 022
cd "$(dirname "$0")/.."
format=${1:-deb}
case "$format" in deb|rpm) ;; *) echo 'Usage: build-packages.sh deb|rpm' >&2; exit 2 ;; esac
package=aero16-control-center-linux
version=$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -n 1)
[ "$(uname -m)" = x86_64 ]
if [ "${SKIP_BUILD:-0}" != 1 ]; then cargo build --release --locked --features gui --bins --jobs 2; fi
stage="$PWD/.packaging/$format/root"
rm -rf "$PWD/.packaging/$format"
mkdir -p "$stage" "$PWD/dist"
install -Dm755 target/release/aero16-control-center-linux "$stage/usr/bin/$package"
install -Dm755 target/release/aero16ctl "$stage/usr/bin/aero16ctl"
install -Dm755 target/release/aero16-control-centerd "$stage/usr/libexec/$package/daemon"
install -Dm755 target/release/aero16-update-helper "$stage/usr/libexec/$package/update-helper"
install -Dm755 scripts/prepare-ec.sh "$stage/usr/libexec/$package/prepare-ec"
install -Dm644 packaging/system/$package.service "$stage/usr/lib/systemd/system/$package.service"
appid=io.github.rhafaelcm.Aero16ControlCenterLinux
install -Dm644 "packaging/system/$appid.desktop" "$stage/usr/share/applications/$appid.desktop"
install -Dm644 "packaging/system/$appid.UpdateCheck.desktop" "$stage/etc/xdg/autostart/$appid.UpdateCheck.desktop"
install -Dm644 "packaging/system/$appid.policy" "$stage/usr/share/polkit-1/actions/$appid.policy"
mkdir -p "$stage/usr/share/metainfo"
# Checkout and build steps can run with different owners in CI containers.
# Trust only this checkout for this command, without changing global Git config.
source_epoch=${SOURCE_DATE_EPOCH:-}
if [ -z "$source_epoch" ]; then
    source_epoch=$(git -c safe.directory="$PWD" log -1 --format=%ct)
fi
case "$source_epoch" in ''|*[!0-9]*) echo 'Invalid SOURCE_DATE_EPOCH or Git commit timestamp' >&2; exit 1 ;; esac
release_date=$(date -u -d "@$source_epoch" +%F)
sed "s/@VERSION@/$version/g; s/@DATE@/$release_date/g" "packaging/system/$appid.metainfo.xml" > "$stage/usr/share/metainfo/$appid.metainfo.xml"
install -Dm644 assets/aero-control.svg "$stage/usr/share/icons/hicolor/scalable/apps/$appid.svg"
install -Dm644 README.md "$stage/usr/share/doc/$package/README.md"
install -Dm644 LICENSE "$stage/usr/share/doc/$package/copyright"
gzip -9nc CHANGELOG.md > "$stage/usr/share/doc/$package/changelog.upstream.gz"
change_date=$(date -Ru -d "@$source_epoch")
printf '%s (%s) stable; urgency=medium\n\n  * Native Aero 16 control center release. See changelog.upstream.gz.\n\n -- Rhafael da Costa Martins <rhafaelcm@msn.com>  %s\n' "$package" "$version" "$change_date" | gzip -9n > "$stage/usr/share/doc/$package/changelog.gz"
python3 scripts/third-party-notices.py > "$stage/usr/share/doc/$package/THIRD-PARTY-NOTICES"
gzip -9n "$stage/usr/share/doc/$package/THIRD-PARTY-NOTICES"
for page in packaging/man/*.1; do
    mkdir -p "$stage/usr/share/man/man1"
    sed "s/@VERSION@/$version/g; s/@DATE@/$release_date/g" "$page" | gzip -9n > "$stage/usr/share/man/man1/$(basename "$page").gz"
done
strip --strip-unneeded "$stage/usr/bin/$package" "$stage/usr/bin/aero16ctl" "$stage/usr/libexec/$package/daemon" "$stage/usr/libexec/$package/update-helper"
mkdir -p "$stage/usr/share/dbus-1/system.d"
if [ "$format" = deb ]; then
    sed 's/@ADMIN_GROUP@/sudo/g' packaging/system/dbus.conf.in > "$stage/usr/share/dbus-1/system.d/$appid.conf"
    mkdir -p "$stage/DEBIAN" "$PWD/.packaging/debian"
    printf '/etc/xdg/autostart/%s.UpdateCheck.desktop\n' "$appid" > "$stage/DEBIAN/conffiles"
    printf 'Source: %s\n\nPackage: %s\nArchitecture: any\nDescription: Aero 16 controls\n' "$package" "$package" > "$PWD/.packaging/debian/control"
    deps=$(cd .packaging && dpkg-shlibdeps -O -e"$stage/usr/bin/$package" -e"$stage/usr/bin/aero16ctl" -e"$stage/usr/libexec/$package/daemon" -e"$stage/usr/libexec/$package/update-helper" | sed -n 's/^shlibs:Depends=//p')
    cat > "$stage/DEBIAN/control" <<CONTROL
Package: $package
Version: $version
Section: utils
Priority: optional
Architecture: amd64
Maintainer: Rhafael da Costa Martins <rhafaelcm@msn.com>
Homepage: https://github.com/rhafaelcm/aero16-control-center-linux
Depends: $deps, systemd, init-system-helpers (>= 1.56), kmod, util-linux (>= 2.36), dbus, pkexec, desktop-file-utils, hicolor-icon-theme, libegl1, libgl1, libxkbcommon0, libx11-6, libxcursor1, libxi6, libxrandr2
Installed-Size: $(du -sk "$stage/usr" | cut -f1)
Description: Native Gigabyte Aero 16 cooling control center
 Rust desktop application and system service with Quiet, Normal, Gaming
 and linked manual fan controls, telemetry and GitHub release updates.
 Validated on AERO 16 KE5 / P86VE / BIOS FB12.
CONTROL
    for hook in postinst prerm postrm; do install -m755 "packaging/deb/$hook" "$stage/DEBIAN/$hook"; done
    dpkg-deb --root-owner-group --build "$stage" "$PWD/dist/${package}_${version}_amd64.deb"
else
    sed 's/@ADMIN_GROUP@/wheel/g' packaging/system/dbus.conf.in > "$stage/usr/share/dbus-1/system.d/$appid.conf"
    top=$(mktemp -d /tmp/aero16-rpmbuild.XXXXXX)
    trap 'rm -rf "$top"' EXIT HUP INT TERM
    mkdir -p "$top/SOURCES" "$top/SPECS" "$top/BUILD" "$top/BUILDROOT" "$top/RPMS" "$top/SRPMS"
    cp packaging/rpm/*.sh "$top/SOURCES/"
    tar -C "$stage" -czf "$top/SOURCES/$package-$version-root.tar.gz" .
    rpmbuild -bb --define "_topdir $top" --define "app_version $version" \
      --define '_build_id_links none' --define 'debug_package %{nil}' --define '__debug_install_post %{nil}' --define '__os_install_post %{nil}' \
      packaging/rpm/$package.spec
    find "$top/RPMS" -name "$package-$version-1.x86_64.rpm" -exec cp {} "$PWD/dist/" \;
fi
