# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Subspace Systems

# No debuginfo package: the binary is built by cargo and shipped as staged.
%global debug_package %{nil}
# Skip rpm's post-install processing so the staged binary is not stripped or altered.
%global __os_install_post %{nil}
# Do not create /usr/lib/.build-id links for the shipped binary.
%global _build_id_links none

Name: drydock
Version: %{drydock_version}
Release: %{drydock_release}
License: GPL-3.0-or-later
Summary: 3-D modeling program for woodworking and 3-D printing

%description
Drydock is a 3-D modeling program for woodworking and 3-D printing. Draw, shape and
inspect models on screen before making them. Plan projects, check clearances and export
models for fabrication.

%install
# stage.sh lays out the installed file tree under %{buildroot}.
bash %{drydock_stage} %{buildroot} --binary %{drydock_binary} --version %{version} %{?drydock_guide:--guide %{drydock_guide}}

%files
/usr/bin/drydock
/usr/share/applications/com.subspacesystems.Drydock.desktop
/usr/share/icons/hicolor/48x48/apps/com.subspacesystems.Drydock.png
/usr/share/icons/hicolor/128x128/apps/com.subspacesystems.Drydock.png
/usr/share/icons/hicolor/256x256/apps/com.subspacesystems.Drydock.png
%dir /usr/share/doc/drydock
/usr/share/doc/drydock/README.md
/usr/share/doc/drydock/NOTICE
/usr/share/doc/drydock/copyright
%license /usr/share/doc/drydock/LICENSE
%{?drydock_guide:/usr/share/doc/drydock/guide}

%post
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || :
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q /usr/share/applications || :

%postun
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || :
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q /usr/share/applications || :

%changelog
* Tue Dec 22 2026 Subspace Systems - %{version}-%{release}
- Packaged build.
