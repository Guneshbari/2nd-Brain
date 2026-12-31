# 2nd Brain — Remote Access Security Model

## Safe Defaults

- **Disabled by default.** Starting the desktop app never opens a listening port unless explicitly enabled and started.
- **Loopback-only by default (`127.0.0.1:47821`).** Non-loopback binding requires explicit `allowNetworkExposure` confirmation in the UI and backend validation.
- **Corrupt config fallback.** If `remote_access_config` contains invalid or unsafe data, `load_config` returns disabled localhost-only defaults.

## Credentials

- Secrets are generated with OS CSPRNG entropy (`sb_<64 hex chars>`), returned **once** on create/rotate, and stored **only as SHA-256 hashes**.
- Constant-time hash comparison prevents timing leaks.
- Revocation and expiration take effect immediately on the next request.
- Write folders must be a subset of explicit read folders; protected paths (`.context/`, `.git/`, `attachments/`, `.obsidian/`, `.trash/`) are always denied.
- Zero raw secrets are written to logs or returned by audit/IPC listing APIs.

## Network & TLS

- 2nd Brain serves **plain HTTP/1.1** only. Do **not** expose plain HTTP directly to the public internet or untrusted LANs.
- Use an external TLS-terminating reverse proxy (e.g., Caddy or nginx) or private encrypted mesh (e.g., Tailscale) forwarding to `http://127.0.0.1:47821`.
- Built-in guards: 10-second request timeout, configurable `maxBodyBytes` (default 1 MiB → `413`), max 64 concurrent connections, per-credential/IP rate limiting (`429`), strict `Origin` checking (`403`), and `X-Content-Type-Options: nosniff` + `Cache-Control: no-store`.
