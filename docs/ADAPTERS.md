# Wi-Fi adapters

## How support works

There is **no list of approved cards**. When the app starts, and whenever
an adapter is plugged in or removed (checked every few seconds), every radio
is asked through `iw phy`:

- Does the driver support **AP mode** (hosting a network)?
- Which channels on 2.4, 5 and 6 GHz may it **start** a network on? A
  channel marked *no-IR* ("no initiating radiation") or *radar detection*
  can't be used to start a hotspot. A channel marked *disabled* can't be used
  at all.
- Can it **host and stay connected** to another Wi-Fi network at the same
  time (its *interface combinations*)?
- Which Wi-Fi generation is it (4, 5, 6, 7)?

Any adapter whose driver offers AP mode works, including ones nobody has
tested. Then `data/quirks.toml` adds what people have actually seen.

## Support tiers

| Tier | Meaning |
|---|---|
| **Verified** | Tested as a hotspot with this app by the maintainer. |
| **Reported working** | Reported working by users or the driver's own documentation. |
| **Detected only** | Nothing known beyond what the kernel reports. Try it. |
| **Known problems** | Unreliable or broken as a hotspot. |

As of 0.1.0 **nothing is Verified yet**. Entries move up as people test.

## Common families (starting points, not guarantees)

| Driver | Typical hardware | Notes |
|---|---|---|
| `ath9k`, `ath10k_pci` | Older TP-Link and Atheros PCIe cards | The most dependable AP mode on Linux. |
| `mt7921e`, `mt7921u`, `mt76x2u` | MediaTek (AMD RZ6xx), many USB adapters | Solid on 2.4 and 5 GHz. No 6 GHz hosting. |
| `iwlwifi` | Intel AX200/AX210/BE200 | Works, but the firmware only allows hosting on 2.4 GHz. |
| `rtw89_*`, `rtw88_*` | Realtek on many AM5 boards | In-kernel; AP mode is newer and less proven. Test it. |
| `rtl88x2bu`, `8812au` and other DKMS drivers | Cheap Realtek USB | Out-of-tree; AP mode unreliable; needs signing for Secure Boot. |

## Checking your own adapter

```
phosphor-network --adapters
```

or by hand:

```
lspci -nnk | grep -iA3 'network\|wireless'
iw list | grep -A12 'Supported interface modes'
iw list | grep -A10 'valid interface combinations'
```

## "No suitable device found"

NetworkManager says this when it can't use an adapter that the kernel sees.
Since 0.1.2 the app sorts out the first two by itself and explains the rest:

| Cause | What happens |
|---|---|
| Wi-Fi is switched off (common on a wired PC) | the app switches it on |
| NetworkManager was told to ignore the adapter | the app takes it over |
| `NetworkManager-wifi` isn't installed (a minimal Rocky, or an upgrade from the 0.1.1 RPM) | the app names the package |
| A hardware switch or the BIOS blocks the radio | the app says so |

## 5 GHz shows as unavailable

If your radio supports 5 GHz but every 5 GHz channel is *no-IR*, it's
running under the "world" regulatory rules. Setting your country (in your
desktop's Wi-Fi settings, or `sudo iw reg set US`) often opens the non-radar
5 GHz channels. The app shows this as a warning. **It never bypasses
regulatory rules** and never offers DFS channels for hosting.

## Out-of-tree drivers

If a driver isn't part of your kernel (it was installed separately, usually
through DKMS), the app says so. Those drivers must be rebuilt on every kernel
update and signed if Secure Boot is on. **The app never installs drivers.**

## Adapter reports

**Adapters → Save adapter report…** (or `phosphor-network
--adapter-report`) writes a JSON file with your adapters' drivers, device
IDs, modes, channel counts and the raw `iw phy` output, with every MAC
address replaced by `xx:xx:xx:xx:xx:xx`. It contains no serial numbers,
hostname or network names. It is saved only where you choose and never sent
anywhere. Attach it to an issue to get your card added.

## The quirks file

`data/quirks.toml` ships with the app. Extra files are read from
`/etc/phosphor-network/quirks.toml` and
`~/.config/phosphor-network/quirks.toml` (later files win).

```toml
[[quirk]]
driver = "rtw89_8852ce"            # kernel driver name (required)
ids = ["pci:10ec:c852"]            # optional: specific devices; empty = whole driver
tier = "verified"                  # verified | reported | detected_only | problem
ap_bands = ["2.4", "5"]            # optional: only offer these bands
note = "Tested on a B650M board, 5 GHz ch 36, 4 clients, 2 hours."
```

Rules: an entry naming the exact device beats a whole-driver entry; among
equals the later one wins. IDs are `pci:VVVV:DDDD`, `usb:VVVV:PPPP` or
`sdio:VVVV:DDDD`. A quirk can only change labels and which bands are
offered. It can't change firewall rules.

To contribute: edit the file, attach your adapter report to the pull
request, and say what you tested (band, channel, number of devices, how
long).
