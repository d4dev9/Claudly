# Claudly

**Real-time Claude usage and spend monitoring, built natively for Windows and Linux.**

Claudly is a lightweight desktop app written in Rust that keeps your Claude plan limits, API spend, and daily activity visible at a glance, quietly, privately, and without the overhead of a browser based app.

<img width="1344" height="756" alt="claudly-v1-banner" src="https://github.com/user-attachments/assets/3492fda3-c025-43f5-b956-f2f2a84c3ced" />

---

## Features

- **Compact & Expandable:** Switch between a minimal floating summary widget and a full analytics panel with 7 day trends, 30 day heatmaps, and per model/project breakdowns.
- **Plan & API Visibility:** Monitor 5 hour and weekly plan quotas (`Claude Code`, `Chats`, `Cowork`), local Claude Code usage, or real organization spend via Claude Console.
- **Bilingual Interface:** Seamless support for English and Spanish (`EN` / `ES`).
- **Privacy First:** Runs locally as a standalone executable with zero telemetry and OS level credential protection.

---

## Getting Started

### Download
Download the latest release for **Windows** (`.exe`) or **Linux** (`.tar.gz`) from the [Releases](https://github.com/d4dev9/Claudly/releases/latest) page and run it directly — no installer required.

### Build from Source
Requires [Rust](https://rustup.rs) (plus Visual Studio C++ Build Tools on Windows, or GTK3 / AppIndicator development libraries on Linux):

```sh
cargo build --release
```

---

## Supported Integrations

- **Claude Code (Local):** Automatic local usage tracking out of the box.
- **Claude Account:** Optional sign in or local `statusLine` integration for real-time session and weekly plan quotas.
- **Claude Console:** Optional organization Admin API Key connection for authoritative API usage and cost reporting.

---

## Documentation & Policies

- [FAQ](docs/FAQ.md)
- [Privacy Policy](docs/PRIVACY.md)
- [Security Policy](docs/SECURITY.md)
- [Terms of Use](docs/TERMS.md)

---

*Claudly is an independent community project and is not affiliated with, endorsed by, or sponsored by Anthropic.*
