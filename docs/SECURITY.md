# Security Policy

**Last Updated:** December 2026

We take the security of Claudly and the protection of user credentials seriously. This document outlines our security practices and how to report vulnerabilities responsibly.

## 1. Security Architecture

- **OS-Level Credential Protection:** Any authentication tokens or API keys you choose to connect are protected at rest using native operating system security mechanisms scoped to your user account (Windows DPAPI on Windows, Secret Service keyring with strict user-only file permissions on Linux).
- **Transport Security:** All optional external connections require encrypted HTTPS transport and validate destination endpoints before transmitting credentials.
- **Least Privilege:** Claudly runs strictly under standard user privileges and does not require administrator elevation to operate or configure startup behavior.
- **Data Integrity:** Local configuration and state updates are written atomically to prevent corruption in the event of unexpected interruption.

## 2. Verifying Official Releases

Official Windows and Linux binaries are built and published exclusively through automated GitHub Actions workflows and accompanied by cryptographic checksums (`SHA256SUMS.txt`). Users are encouraged to verify downloaded binaries against the published checksums prior to execution.

## 3. Supported Versions

Security fixes and updates are provided for the latest released version of Claudly.

| Version | Supported |
| --- | :---: |
| Latest (`1.x`) | Yes |
| Older releases | No |

## 4. Reporting a Vulnerability

If you believe you have identified a security vulnerability in Claudly, please do not disclose it in a public GitHub issue.

Instead, submit a private report through **GitHub Security Advisories** on this repository with:

- A clear description of the issue and potential impact.
- Steps to reproduce or a minimal proof of concept.
- The version of Claudly and Windows affected.

We will review reports promptly and coordinate remediation and disclosure as appropriate.
