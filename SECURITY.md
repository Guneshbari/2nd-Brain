# Security Policy

## Reporting a Vulnerability

Please report security issues responsibly by opening a private security advisory on GitHub or contacting the repository maintainer directly. **Do not** disclose exploitable vulnerabilities, secrets, or private vault data in public issues.

## Security Practices

- **Local-first by default:** No hardcoded remote cloud endpoints are enabled by default.
- **Filesystem safety:** Vault operations enforce containment, symlink rejection, root/`$HOME` deletion guards, and fail-closed ignore-file checks (`O_NOFOLLOW` on Linux `x86_64`/`aarch64`).
- **Destructive operations:** `delete_vault` moves folders to the OS Trash with retry and never falls back to permanent deletion.
- **Secrets:** Credentials are stored via the OS keyring (`keyring`) and are never logged in errors or diagnostics.
- **Transport:** Streamed HTTPS uploads use `rustls` (`ring`) and owner-only (`0600`) temporary snapshots.
- **Content Security Policy:** Configured in `src-tauri/tauri.conf.json` with `object-src 'none'`, `base-uri 'self'`, and `form-action 'none'`.
