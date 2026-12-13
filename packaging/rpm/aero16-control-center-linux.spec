%global debug_package %{nil}
Name: aero16-control-center-linux
Version: %{app_version}
Release: 1
Summary: Native Linux cooling controls for Gigabyte Aero 16
License: MIT
URL: https://github.com/rhafaelcm/aero16-control-center-linux
Source0: %{name}-%{version}-root.tar.gz
BuildArch: x86_64
Requires: systemd, kmod, util-linux, dbus-common, dbus-tools, polkit, desktop-file-utils, hicolor-icon-theme, mesa-libEGL, mesa-libGL, libxkbcommon, libX11, libXcursor, libXi, libXrandr
Requires: (dbus-broker or dbus-daemon)
Requires(post): systemd
Requires(preun): systemd
Requires(postun): systemd

%description
Native Rust desktop application and privileged service for Quiet, Normal,
Gaming and linked manual cooling controls. Validated on Aero 16 KE5 / FB12.
Based on mjguynn/a15kb, licensed under the MIT license.

%prep
%setup -q -c

%build
# Prebuilt by the same locked Cargo build used by CI validation.

%install
mkdir -p %{buildroot}
cp -a . %{buildroot}/

%post
%include %{_sourcedir}/post.sh

%posttrans
%include %{_sourcedir}/posttrans.sh

%preun
%include %{_sourcedir}/preun.sh

%postun
%include %{_sourcedir}/postun.sh

%files
%defattr(-,root,root,-)
%config(noreplace) /etc/xdg/autostart/io.github.rhafaelcm.Aero16ControlCenterLinux.UpdateCheck.desktop
/usr/bin/aero16-control-center-linux
/usr/bin/aero16ctl
/usr/libexec/aero16-control-center-linux/
/usr/lib/systemd/system/aero16-control-center-linux.service
/usr/share/dbus-1/system.d/io.github.rhafaelcm.Aero16ControlCenterLinux.conf
/usr/share/polkit-1/actions/io.github.rhafaelcm.Aero16ControlCenterLinux.policy
/usr/share/applications/io.github.rhafaelcm.Aero16ControlCenterLinux.desktop
/usr/share/icons/hicolor/scalable/apps/io.github.rhafaelcm.Aero16ControlCenterLinux.svg
/usr/share/metainfo/io.github.rhafaelcm.Aero16ControlCenterLinux.metainfo.xml
%doc /usr/share/doc/aero16-control-center-linux/README.md
%license /usr/share/doc/aero16-control-center-linux/copyright
%doc /usr/share/doc/aero16-control-center-linux/changelog.gz

%doc /usr/share/doc/aero16-control-center-linux/changelog.upstream.gz
%license /usr/share/doc/aero16-control-center-linux/THIRD-PARTY-NOTICES.gz
/usr/share/man/man1/*.1.gz
