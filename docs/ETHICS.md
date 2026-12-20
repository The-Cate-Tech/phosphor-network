# Ethics and appropriate use

**Phosphor Network shows connection metadata only, and it's meant for
devices you own or have permission to monitor.**

## What it sees

- Which devices are connected: the name each device gives itself, its MAC
  address and IP address.
- How much data each device sends and receives, and how long it's been
  connected.
- Nothing else. It doesn't record which websites a device visits, it doesn't
  log DNS queries, and it never looks inside traffic. Encrypted connections
  stay encrypted.

Later versions may show which addresses or domains a device contacts (see
the roadmap in DECISIONS.md). If they do, it will be off by default, stay on
this PC, and be documented here before release.

## Your responsibilities

- **Your own devices, or with consent.** If you run a hotspot for guests,
  family or employees, tell them it's monitored and what's visible. In many
  places monitoring other people's traffic without consent is illegal, and
  rules for employers and for children differ by country and state.
- **Don't impersonate other networks.** Don't name your hotspot after a
  network you don't run (a café, an employer, an airport).
- **Follow your radio rules.** The app never offers a way around your
  country's channel rules (DFS, no-IR). Don't use other tools to do it with
  this app's hotspot.

## Why this matters for the project

Privacy tools are only trustworthy if they respect the privacy of everyone
on the network, not only the person running them. That's why the app
collects the minimum, keeps it local, and says so up front.
