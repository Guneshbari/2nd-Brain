<p align="center">
  <img src="public/brand/2nd-brain-logo.svg" alt="2nd Brain" width="420" />
</p>

# 2nd Brain

**2nd Brain** is a local-first desktop knowledge-management and personal knowledge infrastructure application built with **Tauri 2**, **Rust**, **React**, **TypeScript**, **CodeMirror 6**, **Yjs**, and **SQLite (FTS5)**.

It is an independent project focused on fast local Markdown vaults, persistent indexing, knowledge graphs, rich document viewers, and safe local agent tooling.

---

## Project Vision

Provide a fast, local-first, privacy-respecting desktop workspace for personal notes, attachments, knowledge graphs, and structured memory — with your data stored as ordinary Markdown files and a local SQLite index you control.

## Core Features Currently Implemented

- **Local Markdown Vaults:** Open, create, switch, and safely remove vaults (moves deleted vaults to the OS Trash with retry and no permanent-deletion fallback).
- **SQLite Storage & FTS5 Search:** Persistent local index at `<vault>/.context/index.sqlite` with 16 tables, 6 indexes, WAL mode, full-text search across notes and extracted file text, tags, and backlinks.
- **Editor & Collaborative History:** CodeMirror 6 editor backed by Yjs binary snapshots/updates and `Y.UndoManager`.
- **File Intelligence & Viewers:** Attachment storage, OOXML text extraction (DOCX, XLSX, PPTX), CSV/TSV DataTable viewer, code viewer, and image/audio/video previews with size guards.
- **Knowledge Graph & Dashboards:** Interactive graph view with multiple layouts (force, globe, flat, radial, ring), orphan note toggling, and color modes (`folder`, `degree`, `uniform`), plus dashboard mounting with 64 KB state limits.
- **Vault Statistics:** Nested statistics (`notes`, `attachments`, `otherFiles`, `tags`, `links`, `brokenLinks`, `index`, `history`, `largestNotes`, `largestFiles`, `heaviestHistory`, and `activity` with 12-week and 371-day buckets).
- **Agent Runner & Skills Management:** Local CLI detection/execution for Claude Code and Codex (with version gating and process-group cancellation) and transactional skill discovery/install/remove/export.
- **Security & Secrets:** OS keyring integration (`keyring`), loopback OAuth listener with cancellation, fail-closed ignore-file handling, root/`$HOME` deletion guards, and owner-only (`0600`) temporary upload snapshots.

## Technology Stack

- **Desktop Shell & Backend:** Rust, Tauri 2, Tokio, Rusqlite (bundled SQLite + FTS5), `reqwest` + `rustls` (`ring`), `trash`, `keyring`, `notify`
- **Frontend:** React 18, TypeScript, Vite, CodeMirror 6, Yjs
- **Testing & CI:** `cargo test`, `clippy`, `rustfmt`, Vitest, GitHub Actions

## Architecture Overview

```text
React + TypeScript Frontend (src/)
   │  Typed Tauri IPC (src/api/ipc.ts + binary G1/Kpe frames)
   ▼
Tauri 2 Rust Backend (src-tauri/src/)
   ├── Storage & Index: db.rs, index.rs, notefile.rs, yjs.rs
   ├── Files & Media:   attachments.rs, extract.rs, external_io.rs, watcher.rs
   ├── Knowledge UI:    dashboard.rs, vault_lifecycle.rs
   ├── Local Tooling:   agent_runner.rs, skills_sync.rs
   └── Safety & Auth:   folder_safety.rs, nav_guard.rs, keychain.rs, oauth.rs,
                        sync_rules.rs, sync_batches.rs, trash.rs, clipboard.rs
```

## Repository Structure

```text
.
├── src/                      # React/TypeScript frontend
│   ├── api/                  # Typed IPC client & binary Yjs codec
│   ├── components/           # Editor, Viewers, Graph, Search, VaultPicker, AgentRunner
│   ├── state/                # Application store
│   ├── styles/               # Design tokens and layout CSS
│   └── __tests__/            # Vitest test suites
├── src-tauri/                # Tauri 2 Rust backend
│   ├── src/                  # Backend modules & IPC command handlers
│   ├── tests/                # Integration / end-to-end temp-vault workflow tests
│   ├── icons/                # Platform application icons
│   └── tauri.conf.json       # App metadata, CSP, bundle & deep-link config
├── public/                   # Static brand assets, favicon, dashboard templates
└── .github/                  # CI workflow and issue templates
```

## Prerequisites

- **Node.js** 20+ and **npm**
- **Rust** stable toolchain (`rustup`, `cargo`, `rustfmt`, `clippy`)
- **Linux system libraries (Tauri 2):**
  ```bash
  sudo apt-get update && sudo apt-get install -y \
    libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
    librsvg2-dev patchelf libssl-dev libdbus-1-dev
  ```

## Installation & Development Setup

```bash
git clone https://github.com/Guneshbari/2nd-Brain.git
cd 2nd-Brain
npm install
```

## Running the Application

```bash
npx tauri dev
```

## Building for Production

```bash
npm run build
cd src-tauri && cargo build --release
```

## Running Tests

```bash
# Frontend
npx tsc --noEmit
npm test -- --run
npm run build

# Rust backend
cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Data Storage and Migration

- **Application Identifier:** `com.secondbrain.desktop`
- **Deep-Link Scheme:** `secondbrain://`
- **Vault Index:** `<vault_root>/.context/index.sqlite`
- **Keyring Service:** `com.secondbrain.desktop` (with safe, non-destructive dual-read fallback for legacy credentials; see [docs/maintenance/credential-compatibility.md](docs/maintenance/credential-compatibility.md)).

## Security Considerations

- Strict Tauri Content Security Policy (`object-src 'none'; base-uri 'self'; form-action 'none'`).
- Path-traversal containment and symlink rejection on vault file operations and external I/O.
- `delete_vault` refuses filesystem roots, `$HOME`, ancestors of `$HOME`, and symlinks, and moves vaults to the OS Trash with no permanent-deletion fallback.
- HTTPS/TLS transport uses `rustls` with the `ring` provider and owner-only (`0600`) temporary snapshots for streamed uploads.
- See [SECURITY.md](SECURITY.md) for reporting vulnerabilities.

## Known Limitations

- Cloud sync services are **not** bundled by default (`server_url` defaults to `None`).
- Live macOS and Windows desktop builds/QA are not verified on Linux CI.
- Certain legacy behaviors (`delete_departed_vault` unsynced-item retention, exact `.context/` reset scope, and a subset of `vault_stats` heuristics) remain documented and safely isolated.
- Bundled third-party dashboard templates under `public/dashboard-templates/` are vendored assets.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

No repository-level `LICENSE` file has been added yet. Third-party dependencies retain their respective upstream licenses and attributions (see `Cargo.lock` and `package-lock.json`).
