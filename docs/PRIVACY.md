# Privacy Policy

**Last Updated:** December 2026

## 1. No Telemetry or Data Collection

Claudly does not collect, store, sell, or transmit personal data, usage analytics, crash reports, advertising identifiers, or telemetry to the authors or any third-party analytics service.

## 2. Local Processing

By default, Claudly operates entirely on your local machine. When monitoring local Claude Code activity, the software reads usage metadata solely to compute aggregated token counts, model summaries, and cost estimates for display on your screen. Conversation contents are never stored, indexed, or transmitted by Claudly.

## 3. Optional External Connections

Claudly initiates network requests only when you explicitly choose to connect an optional integration:

- **Claude Account:** Connects directly to Anthropic's services over encrypted HTTPS to retrieve your account profile and active plan utilization.
- **Claude Console:** Connects directly to Anthropic's organization reporting endpoints over encrypted HTTPS using the Admin API Key you provide.

All external communication occurs strictly between your device and Anthropic's official services. No intermediary servers are used.

## 4. Local Storage & Retention

Application preferences, cached summaries, and optional credentials are stored exclusively in your local user configuration directory (`%APPDATA%\Claudly\` on Windows, `~/.config/Claudly/` on Linux). Sensitive credentials are protected using native operating system security mechanisms tied to your user account.

## 5. Data Control & Removal

You retain full control over all locally stored data at any time. To remove all information associated with Claudly:

1. Disconnect any linked integrations and disable startup on login in **Settings**.
2. Exit the application from the system tray.
3. Delete the local Claudly configuration directory (`%APPDATA%\Claudly\` on Windows or `~/.config/Claudly/` on Linux).
