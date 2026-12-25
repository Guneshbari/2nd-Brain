# Stage 4 — Local Knowledge Graph UI & Dashboards Audit

**Baseline:** `6d4621abb6454f2b9a3f1c784123e9419b0db859` (Stage 3.2 accepted with partial-XLSX-relationship caveat)  
**Sources:** `/home/gnx/Projects/agent-brain-re/` (`desktop` `.rodata`, `GraphView-DWrGiE1P.js` `70,226` B, `index-DmslMJJJ.js`, `ipc_signatures.txt`).

## 1. Verified Original Evidence

| Subsystem | Evidence | Verified Behaviour | Confidence |
|---|---|---|---|
| `src/nav_guard.rs` | `.rodata` `0x1bb0e91` | Allowed remote dashboard HTTPS hosts: `claude.ai`, `claude.site`, `chatgpt.com`, `openai.com` (and subdomains). Error: `"Use an HTTPS dashboard link from a supported provider"`. **Stage 4.1:** Uses `tauri::Url` parser (validating scheme, host, trailing dot, ports, IPv6, userinfo, and malformed authorities). | **Verified** |
| `src/dashboard.rs` | `.rodata` `0xea0bb`, `0x1bb0ede`, `0x151308`–`0x151381` | `benaios-view://` scheme, `dashboard-templates/<name>.html`, lease-based mount/unmount (`dashboard_mount_view`, `dashboard_unmount_view`). **Stage 4.1:** Enforces `ensure_main_webview(window.label())` (`"Only the main webview can control dashboards"`). | **Verified** (guards/leases) / **Unknown** (template-only vs arbitrary vault path scope) |
| Remote Dashboard Links | `index-DmslMJJJ.js` | `mount_dashboard_link({ url, bounds, onLoad })` (`onLoad` is `tauri::ipc::Channel<Value>`), `update_dashboard_link({ label, bounds, visible })`, `unmount_dashboard_link({ label })`. | **Verified** (contract) / **Partial** (headless validation, no multi-webview embed) |
| `GraphView-DWrGiE1P.js` | `70,226` B chunk | **Stage 4.1:** Real iterative `force` simulation, 3D orthographic Fibonacci-sphere `globe` projection, `flat`, `radial`, `ring` layouts; exact `colorMode` options (`folder`, `degree`, `uniform`); complete note-node loading via `list_note_titles` + `graph_edges` so zero-edge **orphans** toggle properly; search/folder/label filters; `selectFile` navigation. | **Partial** (SVG reconstruction vs original WebGL shaders) |
| Widget state limit | Binary check: `"Dashboard state exceeds"` **not found** in `.rodata` | 64 KB state limit implemented as reconstructed safeguard (`DASHBOARD_STATE_MAX_BYTES`). | **Strong inference** (not directly verified in `.rodata`) |

## 2. IPC Contract Comparison

| Command | Original Contract | Pre-Stage-4 Status | Stage 4 Status |
|---|---|---|---|
| `dashboard_mount_view` | `{ path, epoch }` → `lease: string` | Unregistered | **Implemented** |
| `dashboard_unmount_view` | `{ lease, epoch }` → `void` | Unregistered | **Implemented** |
| `mount_dashboard_link` | `{ url, bounds, onLoad }` → `label: string` | Unregistered | **Implemented** (validated via `nav_guard`; headless mock/state tracked without opening external webview) |
| `update_dashboard_link` | `{ label, bounds, visible }` → `void` | Unregistered | **Implemented** |
| `unmount_dashboard_link` | `{ label }` → `void` | Unregistered | **Implemented** |

## 3. Preserved Unknowns & Limitations
- All Stage 1.1.1, Stage 2.1, and Stage 3/3.2 unknowns remain preserved (including DOCX HTML rendering **Partial** and XLSX partial-relationship fallback caveat).
- Native multi-webview embedding for `mount_dashboard_link` is tracked in `DashboardState` with strict `nav_guard` URL validation; live remote WebView embedding depends on desktop runtime/provider availability.
- Exact internal `benaios-view://` custom-protocol streaming headers and scroll-persistence timing remain **Unknown**.
