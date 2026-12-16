# Frequently Asked Questions

## How far back does usage history go?

- **Local Claude Code logs:** Claudly aggregates all session history currently retained by Claude Code on your machine. Total cost, model, and project cards reflect that full local history, while the activity charts display the last 7 days (Summary) and last 30 days (Details).
- **Claude Console:** When connected with an Admin API Key, usage and cost reports cover the last 30 days of organization activity.

## How are local tokens and estimated costs calculated?

Claudly reads the usage totals recorded by Claude Code (input, output, and cache tokens). Duplicate entries are automatically deduplicated so each assistant response is counted once, and internal system markers are excluded.

Local cost figures are estimated using public per model token rates. If a model does not have a published rate loaded yet, it is labeled as **no price** and grouped totals show a `+` suffix to indicate a partial estimate. For authoritative billing, connect **Claude Console** or refer to your Anthropic billing dashboard.

## How is "today" determined?

Daily boundaries and reset times follow the time zone selected in **Settings** (or your system time zone when set to Auto detect), ensuring that "today" matches your local calendar even when underlying logs are recorded in UTC.

## Why does Windows SmartScreen show a warning on first launch?

Claudly is an independent community-built open-source executable and is not signed with a paid commercial code signing certificate. Windows SmartScreen commonly flags newly released unsigned binaries until they build reputation.

To verify authenticity before running, download exclusively from [GitHub Releases](https://github.com/d4dev9/Claudly/releases/latest) and validate the file against the published `SHA256SUMS.txt` checksum, or build directly from source with `cargo build --release`.
