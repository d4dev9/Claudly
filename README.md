
# Claudly

A native desktop widget for Windows built in Rust. Keep track of your Claude Plan limits and API spend in real time.

<img width="1344" height="756" alt="claudly-v1-banner" src="https://github.com/user-attachments/assets/3492fda3-c025-43f5-b956-f2f2a84c3ced" />

---

## Why Claudly?

- **Instant glance, zero clutter** — A compact floating widget with a 7-day activity curve, live token counter, top model, and a one-click toggle between **API** and **Plan** views.
- **Full breakdown on demand** — Expand anytime to see 5-hour & weekly plan limits with reset countdowns, per-model and per-product usage (`Claude Code`, `Chats`, `Cowork`), Claude Console real spend, and a 30-day heatmap or bar chart.
- **Designed to feel native** — 4 live themes (**Dark**, **Light**, **Glass** with native Windows Acrylic blur, and **Gradient**), custom title bar with **Always-on-top Pin**, remembered window position, and bilingual UI (`ES` / `EN`).
- **Stays out of your way** — Lives quietly in your system tray, starts with Windows if you want, and sends native desktop alerts when your 5-hour session hits 75%, 90%, 100%, or resets.
- **Clawd reacts live** — Your companion shifts state as you work, spin up subagents, go idle, or approach your plan limits.
- **Private by design** — Single native executable, zero telemetry, zero third-party servers. Credentials are encrypted natively with Windows DPAPI.

---

## Quick Start

### Download
Grab the latest `claudly-windows-x86_64.exe` from [Releases](https://github.com/d4dev9/Claudly/releases/latest) and run it — no installer required.

### Build from source
Requires Windows 10/11, [Rust](https://rustup.rs), and Visual Studio C++ Build Tools:

```powershell
cargo build --release
```

The standalone binary is generated at `target\release\claudly.exe`.

---

## Connect Your Usage

- **Local Claude Code logs** — Works automatically out of the box.
- **Claude Account (OAuth)** or **Claude Code `statusLine`** — Real-time 5-hour & weekly plan limits, plan badge (`Pro`, `Max`, `Ultra`), and per-model/product breakdown.
- **Claude Console (Admin API Key)** — Real 30-day API spend and token reports directly from your organization.

---

> Independent project, not affiliated with or endorsed by Anthropic.
