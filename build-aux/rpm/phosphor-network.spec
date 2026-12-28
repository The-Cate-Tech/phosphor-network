# SPDX-License-Identifier: GPL-3.0-or-later
# RPM spec for Phosphor Network (Rocky/RHEL 10+, Fedora).
#
# Builds offline from the vendored source tarball:
#   dnf install rpm-build cargo rust gtk4-devel libadwaita-devel desktop-file-utils
#   rpmbuild -ta phosphor-network-0.1.2-vendored.tar.gz
#
# The vendored tarball is made with `cargo vendor` (see docs/DECISIONS.md D14).

%global debug_package %{nil}

Name:           phosphor-network
Version:        0.1.2
Release:        1%{?dist}
Summary:        A Wi-Fi hotspot that can only leave through your VPN
License:        GPL-3.0-or-later AND MIT AND Apache-2.0
URL:            https://github.com/The-Cate-Tech/phosphor-network
Source0:        %{name}-%{version}-vendored.tar.gz

ExclusiveArch:  x86_64 aarch64
BuildRequires:  cargo >= 1.92
BuildRequires:  rust >= 1.92
BuildRequires:  gcc
BuildRequires:  pkgconfig(gtk4) >= 4.14
BuildRequires:  pkgconfig(libadwaita-1) >= 1.5
BuildRequires:  desktop-file-utils
Requires:       gtk4 >= 4.14
Requires:       libadwaita >= 1.5
# GTK 4 stops at start without it but never asks for it.
Requires:       libglvnd-gles
Requires:       NetworkManager
Requires:       NetworkManager-wifi
Requires:       wpa_supplicant
# NetworkManager starts it to give hotspot devices their addresses.
Requires:       dnsmasq
Requires:       iw
Requires:       nftables
Requires:       iproute
Requires:       polkit
Requires:       util-linux

%description
Phosphor Network turns your PC's wired connection into a Wi-Fi hotspot whose
traffic can only reach the internet through your VPN. If the VPN drops,
devices lose internet instead of falling back to your real IP address. DNS
goes through the tunnel, IPv6 is closed, and a panic switch cuts everything.
Connected devices are listed with data used and can be blocked with one
click. Works with any Wi-Fi adapter whose driver supports AP mode. No
telemetry; the app makes no network connections of its own.

%prep
%autosetup -n %{name}-%{version}

%build
export PHOSPHOR_NETWORK_HELPER=%{_libexecdir}/phosphor-network-helper
cargo build --release --locked --offline

%check
cargo test --release --locked --offline --workspace

%install
install -Dm755 target/release/phosphor-network %{buildroot}%{_bindir}/phosphor-network
install -Dm755 target/release/phosphor-network-helper %{buildroot}%{_libexecdir}/phosphor-network-helper
install -Dm644 data/io.github.the_cate_tech.PhosphorNetwork.policy %{buildroot}%{_datadir}/polkit-1/actions/io.github.the_cate_tech.PhosphorNetwork.policy
install -Dm644 data/io.github.the_cate_tech.PhosphorNetwork.desktop %{buildroot}%{_datadir}/applications/io.github.the_cate_tech.PhosphorNetwork.desktop
install -Dm644 data/io.github.the_cate_tech.PhosphorNetwork.metainfo.xml %{buildroot}%{_metainfodir}/io.github.the_cate_tech.PhosphorNetwork.metainfo.xml
install -Dm644 data/icons/hicolor/scalable/apps/io.github.the_cate_tech.PhosphorNetwork.svg %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/io.github.the_cate_tech.PhosphorNetwork.svg
for z in 16 24 32 48 64 128 256 512; do
  install -Dm644 data/icons/hicolor/${z}x${z}/apps/io.github.the_cate_tech.PhosphorNetwork.png %{buildroot}%{_datadir}/icons/hicolor/${z}x${z}/apps/io.github.the_cate_tech.PhosphorNetwork.png
done
desktop-file-validate %{buildroot}%{_datadir}/applications/io.github.the_cate_tech.PhosphorNetwork.desktop

%preun
if [ $1 -eq 0 ]; then
  nmcli connection down id "Phosphor Hotspot" >/dev/null 2>&1 || :
  %{_libexecdir}/phosphor-network-helper clear >/dev/null 2>&1 || :
fi

%files
%license LICENSE
%doc README.md CHANGELOG.md TRADEMARKS.md docs/*.md
%{_bindir}/phosphor-network
%{_libexecdir}/phosphor-network-helper
%{_datadir}/polkit-1/actions/io.github.the_cate_tech.PhosphorNetwork.policy
%{_datadir}/applications/io.github.the_cate_tech.PhosphorNetwork.desktop
%{_metainfodir}/io.github.the_cate_tech.PhosphorNetwork.metainfo.xml
%{_datadir}/icons/hicolor/*/apps/io.github.the_cate_tech.PhosphorNetwork.*

%changelog
* Sun Dec 27 2026 Dennis Walter Godowsky - 0.1.2-1
- Bug fixes from a full audit (see CHANGELOG.md).
- Require dnsmasq, NetworkManager-wifi and wpa_supplicant: without them the hotspot never starts.

* Mon Dec 21 2026 Dennis Walter Godowsky - 0.1.1-1
- New icon: Ethernet plug and cable, "Network" and a wrench in phosphor green.

* Sun Dec 20 2026 Dennis Walter Godowsky - 0.1.0-1
- First release.
