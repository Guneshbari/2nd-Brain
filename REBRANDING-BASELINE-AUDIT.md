# 2nd Brain — Rebranding Baseline Audit

**Repository:** `https://github.com/Guneshbari/2nd-Brain` (`main`)
**Baseline Commit:** `27d00424914262ff530ad504e9cc977ff3dee7e2`
**Product Identity:** `2nd Brain` / `com.secondbrain.desktop` / `secondbrain://`

## 1. Inherited Reference Inventory & Disposition

| Location | Reference | Type | Action |
|---|---|---|---|
| `public/benaios-icon.png` | Inherited icon asset | Visual branding | **Remove**; replace with original 2nd Brain SVG + PNG/ICO icons |
| `src-tauri/icons/icon.png` | Inherited Tauri app icon | Visual branding | **Replace** with original 2nd Brain icon (`icon.png`, `32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.ico`) |
| `index.html:5` | `/benaios-icon.png` favicon | Visual branding | **Update** to `/favicon.svg` |
| `package.json:2` | `"agent-brain-desktop"` | Package metadata | **Rename** to `"second-brain-desktop"` |
| `src-tauri/Cargo.toml:2,4` | `"agent-brain-desktop"`, `"Agent Brain (reconstructed...)"` | Crate metadata | **Update** to `"second-brain-desktop"` and 2nd Brain description (keep `[lib] name = "desktop_lib"`) |
| `src-tauri/capabilities/default.json:4` | `"Agent Brain reconstructed shell"` | Capability metadata | **Update** to `"2nd Brain desktop shell"` |
| `src-tauri/src/lib.rs:185` | `"error while running Agent Brain..."` | Startup panic string | **Update** to `"2nd Brain"` |
| `src-tauri/src/folder_safety.rs:4` | `"Agent Brain cannot keep vaults..."` | User-facing error | **Update** to `"2nd Brain cannot keep vaults..."` |
| `src-tauri/src/oauth.rs:33,251` | `"Agent Brain is completing sign-in..."` / title | User-facing HTML | **Update** to `"2nd Brain"` |
| `src-tauri/src/clipboard.rs:5` | Doc comment mentioning Agent Brain | Internal comment | **Update** to `"2nd Brain"` |
| `src-tauri/src/state.rs:32` & `src-tauri/src/commands.rs:1696` | `https://benai-os-production.up.railway.app` | Hardcoded legacy cloud URL | **Remove** default (`None` — local-first, no hardcoded third-party cloud endpoint) |
| `src/state/appStore.tsx:62` & `src/__tests__/app.test.tsx:21` | `https://benai-os-production.up.railway.app` | Hardcoded legacy cloud URL | **Remove** default (`""`) |
| `src/components/VaultPicker.tsx:29` | `<img src="/benaios-icon.png">` | Visual branding | **Update** to `/brand/2nd-brain-mark.svg` |
| `src/App.tsx:150` | `(benaios-view://)` | UI text | **Update** to neutral dashboard templates label |
| `src/api/ipc.ts:11`, `src/api/yjsBinary.ts:2`, `src/components/Viewers.tsx:6`, `src/styles/shell.css:1` | Reconstruction comments | Internal comments | **Update** to 2nd Brain |
| `public/boot-guard.js`, `public/legacy-polyfills.js` | `Agent Brain:` comments | Internal comments | **Update** to `2nd Brain:` |
| `src-tauri/src/agent_runner.rs:21,252,258` | `AGENT_BRAIN_SCOPED_RUN`, `benaios_dashboard` | Internal runtime env/profile | **Update** env var to `SECOND_BRAIN_SCOPED_RUN`; preserve test coverage |
| `src-tauri/src/keychain.rs:27,29,31` | `com.benaios.context`, `benaios.keys:` | **Persistent namespace** | **Dual-read migration:** primary `com.secondbrain.desktop` + `secondbrain.keys:`, fallback read & migrate from `com.benaios.context` + accept `benaios.keys:`/`vk:` |
| `src-tauri/src/sync_rules.rs:37` & `src-tauri/src/sync_batches.rs:201` | `.benaiosignore` | **Vault compatibility file** | **Dual-read fallback:** keep `.benaiosignore` compatibility while supporting `.secondbrainignore` primary; fail-closed |
| `src-tauri/src/skills_sync.rs:21-23` | `.benaios-managed.json`, `.benaios-staging-`, `.benaios-old-` | **Managed-skill compatibility** | **Retain** as documented legacy compatibility marker constants (so existing managed skill folders are never orphaned) |
| `public/dashboard-template-spacing.css` | `meta[name="benaios-template"]` | Template CSS selector | **Retain** where templates embed that meta tag (no visual branding exposed) |
| 44 root `STAGE-*.md`, `PHASE-*.md`, `FINAL-*.md`, `COMPLETE-*.md`, `EXISTING-*.md`, etc. | Reconstruction/audit reports | Obsolete public docs | **Remove** from current `main` tree (Git history preserved untouched) |

## 2. GitHub Repository Metadata Baseline

- `name`: `2nd-Brain`
- `visibility`: `PUBLIC`
- `description`: `""` (empty — will populate)
- `homepageUrl`: `""`
- `repositoryTopics`: `null` (will populate)

## 3. PARAKH References

- Zero `parakh` / `PARAKH` matches found in `src/`, `src-tauri/`, `public/` (non-vendored), or config files.
