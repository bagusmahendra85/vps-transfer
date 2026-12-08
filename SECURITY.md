# Security Policy

## Reporting a Vulnerability

Please do not open a public GitHub issue for security vulnerabilities.

Instead, report vulnerabilities privately using **GitHub Private Vulnerability Reporting** under the repository's **Security -> Advisories -> Report a vulnerability** page. Include the affected component, steps to reproduce, and any relevant logs or environment details.

## Security Model and Guarantees

VPS Transfer is a local desktop SFTP client built with Tauri v2 and `russh` / `russh-sftp`. Its design follows these boundaries:

- **Strict host-key verification**: Every SSH connection checks the server's public key against `~/.ssh/known_hosts`. Unknown, changed, or certificate keys without matching `known_hosts` entries are rejected.
- **Key-based authentication only**: Connections authenticate using private key files (`~/.ssh/*` or user-selected keys). Key passphrases are kept in memory for the current session only and are never written to disk.
- **SFTP path and symlink guards**: Downloads reject entry names containing path traversal segments (`..`, `/`, `\`, `:`), control or null bytes, trailing dots/spaces, or Windows reserved device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1`-`COM9`, `LPT1`-`LPT9`). Symlinks are skipped during both local uploads and remote downloads, with directory depth capped at 64 levels and transfers capped at 100,000 files.
- **Locked-down Tauri WebView**: The application enforces a strict Content Security Policy (`default-src 'self'`, `script-src 'self'`, `object-src 'none'`, `frame-ancestors 'none'`), avoids dynamic HTML injection, and restricts capabilities to window controls and explicit user-initiated file/folder dialogs.
- **Bounded SSH discovery and timeouts**: SSH connections time out after 20 seconds, and local SSH key discovery skips symlinks and files larger than 64 KiB.
