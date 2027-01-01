import React, { useEffect, useState } from "react";
import {
  Database,
  Download,
  FolderOpen,
  HardDrive,
  Info,
  Keyboard,
  LayoutGrid,
  Monitor,
  Moon,
  Palette,
  Plus,
  RefreshCw,
  RotateCcw,
  Search,
  Settings,
  Sun,
  Trash2,
  Upload,
  X,
  type LucideIcon,
} from "lucide-react";
import { ipc } from "../api/ipc";
import { ThemeMode, useAppState } from "../state/appStore";
import {
  ensureVaultIcon,
  VAULT_COLORS,
  VAULT_ICON_OPTIONS,
} from "../lib/vaultIcons";
import { VaultIconBadge } from "./VaultIconBadge";
import { recordWorkspaceUpdate } from "../lib/workspaceUpdates";

export { VAULT_COLORS, VAULT_ICON_OPTIONS };

interface DialogFrameProps {
  title: string;
  onClose: () => void;
  wide?: boolean;
  tabbed?: boolean;
  children: React.ReactNode;
}

const DialogFrame: React.FC<DialogFrameProps> = ({
  title,
  onClose,
  wide = false,
  tabbed = false,
  children,
}) => {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  return (
    <div className="sb-backdrop" onClick={onClose} role="dialog" aria-modal="true" aria-label={title}>
      <div
        className={`sb-dialog${wide ? " sb-dialog-wide" : ""}`}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="sb-dialog-header">
          <h3 className="sb-dialog-title">{title}</h3>
          <button
            type="button"
            className="sb-icon-btn sb-dialog-close"
            onClick={(e) => {
              e.stopPropagation();
              onClose();
            }}
            aria-label="Close"
            title="Close"
          >
            <X size={19} />
          </button>
        </div>
        <div
          className={
            tabbed
              ? "sb-dialog-body-tabbed"
              : wide
                ? "sb-dialog-body-wide"
                : "sb-dialog-body"
          }
        >
          {children}
        </div>
      </div>
    </div>
  );
};

function formatBytes(bytes: number | undefined): string {
  if (!bytes || bytes <= 0) return "0 B";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

import {
  ACCENT_PRESETS,
  addCustomFontFromFile,
  EDITOR_FONT_MAX,
  EDITOR_FONT_MIN,
  EDITOR_FONT_OPTIONS,
  loadCustomFonts,
  removeCustomFont,
  resolveFontStack,
  UI_FONT_MAX,
  UI_FONT_MIN,
  UI_FONT_OPTIONS,
  type CustomFontEntry,
  type EditorFontId,
  type FontScaleId,
  type UiFontId,
} from "../lib/themePrefs";
import {
  DASHBOARD_TEMPLATE_CATEGORIES,
  DASHBOARD_TEMPLATES,
  templateThumbnailUrl,
  type DashboardTemplateCategory,
} from "../lib/dashboardTemplates";
import { HtmlDashboardGalleryModal } from "./HtmlDashboardGalleryModal";
import {
  DEFAULT_SHORTCUTS,
  detectShortcutConflicts,
  eventToShortcutString,
  SHORTCUT_DEFS,
  type ShortcutActionId,
} from "../lib/shortcuts";

type AccountTab = "appearance" | "shortcuts" | "about";

export const AccountSettingsDialog: React.FC = () => {
  const { showAccountSettings, setShowAccountSettings } = useAppState();
  const [tab, setTab] = useState<AccountTab>("appearance");

  if (!showAccountSettings) return null;

  const tabs: Array<{ id: AccountTab; label: string; Icon: LucideIcon }> = [
    { id: "appearance", label: "Appearance", Icon: Palette },
    { id: "shortcuts", label: "Shortcuts", Icon: Keyboard },
    { id: "about", label: "About", Icon: Info },
  ];

  return (
    <DialogFrame title="Preferences" onClose={() => setShowAccountSettings(false)} wide tabbed>
      <nav className="sb-pref-tabs" role="tablist" aria-label="Preferences sections">
        {tabs.map(({ id, label, Icon }) => (
          <button
            key={id}
            type="button"
            role="tab"
            aria-selected={tab === id}
            className={`sb-pref-tab${tab === id ? " active" : ""}`}
            onClick={() => setTab(id)}
          >
            <Icon size={16} />
            <span>{label}</span>
          </button>
        ))}
      </nav>

      <div className="sb-settings-pane">
        {tab === "appearance" && (
          <div className="sb-settings-stack">
            <h2 className="sb-settings-heading">Appearance</h2>
            <ThemeCustomizer />
          </div>
        )}

        {tab === "shortcuts" && (
          <div className="sb-settings-stack">
            <h2 className="sb-settings-heading">Keyboard shortcuts</h2>
            <ShortcutsManager />
          </div>
        )}

        {tab === "about" && (
          <div className="sb-settings-stack">
            <div>
              <span className="sb-field-label">Application</span>
              <div style={{ fontSize: 14, fontWeight: 600 }}>2nd Brain Desktop v0.1.127</div>
              <p className="sb-settings-help">
                Local-first Markdown &amp; knowledge workspace powered by Rust, Tauri 2, SQLite FTS5, and Yjs.
              </p>
            </div>
            <div>
              <span className="sb-field-label">Identifier</span>
              <div className="sb-mono-path">com.secondbrain.desktop</div>
            </div>
          </div>
        )}
      </div>
    </DialogFrame>
  );
};

const ThemeModeSelector: React.FC<{
  mode: ThemeMode;
  onChange: (m: ThemeMode) => void;
}> = ({ mode, onChange }) => (
  <div className="sb-theme-group" role="group" aria-label="Theme">
    {(
      [
        { id: "system", label: "System", Icon: Monitor },
        { id: "light", label: "Light", Icon: Sun },
        { id: "dark", label: "Dark", Icon: Moon },
      ] as const
    ).map(({ id, label, Icon }) => (
      <button
        key={id}
        type="button"
        className={`sb-btn${mode === id ? " sb-btn-primary" : ""}`}
        aria-pressed={mode === id}
        onClick={() => onChange(id)}
      >
        <Icon size={14} />
        {label}
      </button>
    ))}
  </div>
);

const ThemeCustomizer: React.FC = () => {
  const { themeMode, setThemeMode, themePrefs, setThemePrefs, resetThemePrefs } = useAppState();
  const [customFonts, setCustomFonts] = useState<CustomFontEntry[]>(() => loadCustomFonts());
  const [fontError, setFontError] = useState<string | null>(null);
  const fileInputRef = React.useRef<HTMLInputElement | null>(null);

  const uiStack = resolveFontStack(themePrefs.uiFont, "ui", customFonts);
  const editorStack =
    themePrefs.editorFont === "sans"
      ? uiStack
      : resolveFontStack(themePrefs.editorFont, "editor", customFonts);
  const fontScaleFor = (px: number): FontScaleId =>
    px <= 14 ? "compact" : px >= 18 ? "large" : "comfortable";

  const handleUploadFont = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    setFontError(null);
    try {
      const added = await addCustomFontFromFile(file);
      setCustomFonts(loadCustomFonts());
      setThemePrefs({ ...themePrefs, editorFont: added.id });
    } catch (err) {
      setFontError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleRemoveFont = (id: string) => {
    const next = removeCustomFont(id);
    setCustomFonts(next);
    if (themePrefs.uiFont === id || themePrefs.editorFont === id) {
      setThemePrefs({
        ...themePrefs,
        uiFont: themePrefs.uiFont === id ? "system" : themePrefs.uiFont,
        editorFont: themePrefs.editorFont === id ? "sans" : themePrefs.editorFont,
      });
    }
  };

  return (
    <div className="sb-settings-stack" style={{ gap: 22 }}>
      <div>
        <span className="sb-field-label">Mode</span>
        <p className="sb-settings-help">Follow your OS theme or pin Light or Dark mode.</p>
        <ThemeModeSelector mode={themeMode} onChange={setThemeMode} />
      </div>

      <div>
        <span className="sb-field-label">Accent color</span>
        <p className="sb-settings-help">Personalize buttons, active states, and highlights.</p>
        <div style={{ display: "flex", gap: 10, flexWrap: "wrap" }}>
          {ACCENT_PRESETS.map((preset) => (
            <button
              key={preset.id}
              type="button"
              className={`sb-color-dot sb-color-dot-lg${themePrefs.accent === preset.id ? " active" : ""}`}
              style={{ background: preset.accent }}
              title={preset.label}
              aria-label={`Accent ${preset.label}`}
              aria-pressed={themePrefs.accent === preset.id}
              onClick={() => setThemePrefs({ ...themePrefs, accent: preset.id })}
            />
          ))}
        </div>
      </div>

      <div className="sb-font-control-group">
        <div className="sb-font-control-head">
          <span className="sb-field-label" style={{ margin: 0 }}>
            Interface font size
          </span>
          <span className="sb-font-px-badge">{themePrefs.uiFontSize}px</span>
        </div>
        <div className="sb-font-slider-row">
          <span className="sb-font-slider-bound">{UI_FONT_MIN}px</span>
          <input
            type="range"
            className="sb-range"
            aria-label="Interface font size in pixels"
            min={UI_FONT_MIN}
            max={UI_FONT_MAX}
            step={1}
            value={themePrefs.uiFontSize}
            onChange={(e) => {
              const px = Number(e.target.value);
              setThemePrefs({ ...themePrefs, uiFontSize: px, fontScale: fontScaleFor(px) });
            }}
          />
          <span className="sb-font-slider-bound">{UI_FONT_MAX}px</span>
        </div>
        <div className="sb-theme-group" role="group" aria-label="Interface font size presets">
          {[14, 16, 18, 20].map((px) => (
            <button
              key={px}
              type="button"
              className={`sb-btn${themePrefs.uiFontSize === px ? " sb-btn-primary" : ""}`}
              aria-pressed={themePrefs.uiFontSize === px}
              onClick={() =>
                setThemePrefs({ ...themePrefs, uiFontSize: px, fontScale: fontScaleFor(px) })
              }
            >
              {px}px
            </button>
          ))}
        </div>
      </div>

      <div className="sb-font-control-group">
        <div className="sb-font-control-head">
          <span className="sb-field-label" style={{ margin: 0 }}>
            Editor font size
          </span>
          <span className="sb-font-px-badge">{themePrefs.editorFontSize}px</span>
        </div>
        <div className="sb-font-slider-row">
          <span className="sb-font-slider-bound">{EDITOR_FONT_MIN}px</span>
          <input
            type="range"
            className="sb-range"
            aria-label="Editor font size in pixels"
            min={EDITOR_FONT_MIN}
            max={EDITOR_FONT_MAX}
            step={1}
            value={themePrefs.editorFontSize}
            onChange={(e) =>
              setThemePrefs({ ...themePrefs, editorFontSize: Number(e.target.value) })
            }
          />
          <span className="sb-font-slider-bound">{EDITOR_FONT_MAX}px</span>
        </div>
        <div className="sb-theme-group" role="group" aria-label="Editor font size presets">
          {[15, 17, 19, 22].map((px) => (
            <button
              key={px}
              type="button"
              className={`sb-btn${themePrefs.editorFontSize === px ? " sb-btn-primary" : ""}`}
              aria-pressed={themePrefs.editorFontSize === px}
              onClick={() => setThemePrefs({ ...themePrefs, editorFontSize: px })}
            >
              {px}px
            </button>
          ))}
        </div>
      </div>

      <div>
        <label className="sb-field-label" htmlFor="sb-ui-font-select">
          Interface font
        </label>
        <select
          id="sb-ui-font-select"
          className="sb-font-select"
          aria-label="Interface font family"
          value={themePrefs.uiFont}
          onChange={(e) => setThemePrefs({ ...themePrefs, uiFont: e.target.value as UiFontId })}
        >
          <optgroup label="Built-in Fonts">
            {UI_FONT_OPTIONS.map((opt) => (
              <option key={opt.id} value={opt.id}>
                {opt.label}
              </option>
            ))}
          </optgroup>
          {customFonts.length > 0 && (
            <optgroup label="Custom Fonts">
              {customFonts.map((f) => (
                <option key={f.id} value={f.id}>
                  {f.label} (Custom)
                </option>
              ))}
            </optgroup>
          )}
        </select>
        <div
          className="sb-font-preview-card"
          style={{ fontFamily: uiStack, fontSize: `${themePrefs.uiFontSize}px` }}
        >
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
            <strong style={{ fontWeight: 700 }}>Sidebar · Settings · Menus</strong>
            <span style={{ fontSize: "0.8em", opacity: 0.72 }}>{themePrefs.uiFontSize}px</span>
          </div>
          <div style={{ opacity: 0.8, marginTop: 4 }}>
            Aa Bb Cc Dd Ee 0123456789 — Interface preview
          </div>
        </div>
      </div>

      <div>
        <label className="sb-field-label" htmlFor="sb-editor-font-select">
          Editor font
        </label>
        <select
          id="sb-editor-font-select"
          className="sb-font-select"
          aria-label="Editor font family"
          value={themePrefs.editorFont}
          onChange={(e) =>
            setThemePrefs({ ...themePrefs, editorFont: e.target.value as EditorFontId })
          }
        >
          <optgroup label="Built-in Fonts">
            {EDITOR_FONT_OPTIONS.map((opt) => (
              <option key={opt.id} value={opt.id}>
                {opt.label}
              </option>
            ))}
          </optgroup>
          {customFonts.length > 0 && (
            <optgroup label="Custom Fonts">
              {customFonts.map((f) => (
                <option key={f.id} value={f.id}>
                  {f.label} (Custom)
                </option>
              ))}
            </optgroup>
          )}
        </select>
        <div
          className="sb-font-preview-card"
          style={{ fontFamily: editorStack, fontSize: `${themePrefs.editorFontSize}px` }}
        >
          <div style={{ fontWeight: 700, fontSize: "1.18em", marginBottom: 4 }}>
            Weekly Review
          </div>
          <div>
            The quick brown fox jumps over the lazy dog. Links like{" "}
            <span style={{ color: "var(--sb-accent)", textDecoration: "underline" }}>
              [[Welcome]]
            </span>{" "}
            and <code>0123456789</code> ({themePrefs.editorFontSize}px).
          </div>
        </div>
      </div>

      <div>
        <span className="sb-field-label">External custom fonts</span>
        <p className="sb-settings-help">
          Load a local font file (.ttf, .otf, .woff, or .woff2) for offline use in both the interface and editor.
        </p>
        <input
          ref={fileInputRef}
          type="file"
          accept=".ttf,.otf,.woff,.woff2"
          style={{ display: "none" }}
          onChange={(e) => void handleUploadFont(e)}
        />
        <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
          <button
            type="button"
            className="sb-btn"
            onClick={() => fileInputRef.current?.click()}
          >
            <Upload size={14} /> Add custom font
          </button>
          {customFonts.map((f) => (
            <span key={f.id} className="sb-custom-font-chip">
              <span style={{ fontFamily: `"${f.family}", sans-serif` }}>{f.label}</span>
              <button
                type="button"
                className="sb-icon-btn sb-icon-btn-sm"
                aria-label={`Remove ${f.label}`}
                title={`Remove ${f.label}`}
                onClick={() => handleRemoveFont(f.id)}
              >
                <X size={11} />
              </button>
            </span>
          ))}
        </div>
        {fontError && (
          <div className="sb-error-banner" style={{ marginTop: 8 }}>
            {fontError}
          </div>
        )}
      </div>

      <p className="sb-settings-help" style={{ margin: 0 }}>
        Tip: Use <strong>Ctrl+=</strong> / <strong>Ctrl+-</strong> to adjust font size anytime, or <strong>Ctrl+0</strong> to reset.
      </p>

      <div>
        <button type="button" className="sb-btn" onClick={resetThemePrefs}>
          <RefreshCw size={15} /> Reset theme defaults
        </button>
      </div>
    </div>
  );
};

const ShortcutsManager: React.FC = () => {
  const { shortcuts, setShortcut, resetShortcuts } = useAppState();
  const [recordingId, setRecordingId] = useState<ShortcutActionId | null>(null);
  const conflicts = detectShortcutConflicts(shortcuts);

  useEffect(() => {
    if (!recordingId) return;
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") {
        setRecordingId(null);
        return;
      }
      const recorded = eventToShortcutString(e);
      if (recorded) {
        setShortcut(recordingId, recorded);
        setRecordingId(null);
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [recordingId, setShortcut]);

  const groups = ["Navigation", "Files", "Workspace", "Settings"] as const;

  return (
    <div className="sb-settings-stack" style={{ gap: 16 }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 12 }}>
        <p className="sb-settings-help" style={{ margin: 0 }}>
          Click any shortcut to rebind it. Duplicate or OS-reserved combinations show warnings.
        </p>
        <button type="button" className="sb-btn" onClick={resetShortcuts}>
          <RefreshCw size={13} /> Reset all
        </button>
      </div>

      {groups.map((group) => {
        const defs = SHORTCUT_DEFS.filter((d) => d.group === group);
        return (
          <div key={group} style={{ display: "flex", flexDirection: "column", gap: 6 }}>
            <span className="sb-section-label">{group}</span>
            {defs.map((def) => {
              const binding = shortcuts[def.id];
              const isCustom = binding !== DEFAULT_SHORTCUTS[def.id];
              const rowConflicts = conflicts[def.id] ?? [];
              const isRecording = recordingId === def.id;
              return (
                <div key={def.id} className="sb-shortcut-row">
                  <div className="sb-shortcut-row-top">
                    <span style={{ fontSize: 14, fontWeight: 500 }}>{def.label}</span>
                    <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                      <button
                        type="button"
                        className={`sb-btn${isRecording ? " sb-btn-primary" : ""}`}
                        style={{ height: 30, fontFamily: "var(--sb-font-mono)", fontSize: 12.5 }}
                        onClick={() => setRecordingId(isRecording ? null : def.id)}
                      >
                        {isRecording ? "Press keys… (Esc)" : binding}
                      </button>
                      {isCustom && (
                        <button
                          type="button"
                          className="sb-icon-btn sb-dialog-close"
                          title={`Reset ${def.label} to ${def.defaultBinding}`}
                          aria-label={`Reset ${def.label}`}
                          onClick={() => setShortcut(def.id, def.defaultBinding)}
                        >
                          <RefreshCw size={13} />
                        </button>
                      )}
                    </div>
                  </div>
                  {rowConflicts.map((c, idx) => (
                    <div
                      key={idx}
                      className={`sb-shortcut-conflict ${c.severity}`}
                      role="alert"
                    >
                      {c.severity === "error" ? "Conflict: " : "Warning: "}
                      {c.message}
                    </div>
                  ))}
                </div>
              );
            })}
          </div>
        );
      })}
    </div>
  );
};

type VaultTab =
  | "general"
  | "vaults"
  | "dashboards"
  | "import-export"
  | "config"
  | "trash";

interface VaultStatsSummary {
  notes?: { count?: number; bytes?: number };
  attachments?: { count?: number; bytes?: number };
  otherFiles?: { count?: number; bytes?: number };
  tags?: number;
  links?: number;
  brokenLinks?: number;
  index?: { sqliteBytes?: number };
}

interface TrashCopyItem {
  stamp: string;
  relPath: string;
}

export const VaultSettingsDialog: React.FC = () => {
  const {
    showVaultSettings,
    vaultSettingsTab,
    setShowVaultSettings,
    vault,
    recentVaults,
    openVaultByPath,
    pickAndOpenVault,
    removeRecentVault,
    refreshTree,
    vaultIcon,
    setVaultIcon,
  } = useAppState();
  const [tab, setTab] = useState<VaultTab>("general");
  const [stats, setStats] = useState<VaultStatsSummary | null>(null);
  const [vaultFilter, setVaultFilter] = useState("");
  const [dashCategory, setDashCategory] = useState<DashboardTemplateCategory>("All styles");
  const [dashQuery, setDashQuery] = useState("");
  const [showFullGallery, setShowFullGallery] = useState(false);
  const [configText, setConfigText] = useState("");
  const [typesText, setTypesText] = useState("");
  const [trashItems, setTrashItems] = useState<TrashCopyItem[]>([]);
  const [trashPreview, setTrashPreview] = useState<string | null>(null);
  const [newVaultName, setNewVaultName] = useState("");
  const [message, setMessage] = useState<string | null>(null);
  const [importOk, setImportOk] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);

  const epoch = vault?.epoch ?? null;

  useEffect(() => {
    if (showVaultSettings && vaultSettingsTab) {
      setTab(vaultSettingsTab as VaultTab);
    }
  }, [showVaultSettings, vaultSettingsTab]);

  useEffect(() => {
    if (!showVaultSettings || !vault) return;
    setMessage(null);
    setImportOk(false);
    setConfirmDelete(false);
    setTrashPreview(null);
    if (tab === "general") {
      void ipc
        .vaultStats([], null, epoch)
        .then((res) => setStats((res ?? null) as VaultStatsSummary | null))
        .catch(() => setStats(null));
    } else if (tab === "config") {
      void Promise.all([
        ipc.getVaultConfig(epoch).catch(() => null),
        ipc.getVaultTypes(epoch).catch(() => null),
      ]).then(([cfg, typ]) => {
        setConfigText(cfg ?? "");
        setTypesText(typ ?? "");
      });
    } else if (tab === "trash") {
      void ipc
        .listTrashCopies(epoch)
        .then((rows) => setTrashItems(Array.isArray(rows) ? (rows as TrashCopyItem[]) : []))
        .catch(() => setTrashItems([]));
    }
  }, [showVaultSettings, vault, tab, epoch]);

  if (!showVaultSettings) return null;

  const tabs: Array<{ id: VaultTab; label: string; Icon: LucideIcon }> = [
    { id: "general", label: "General", Icon: Settings },
    { id: "vaults", label: "Vaults", Icon: HardDrive },
    { id: "dashboards", label: "Dashboards", Icon: LayoutGrid },
    { id: "import-export", label: "Import and export", Icon: Download },
    { id: "config", label: "Config & Types", Icon: Database },
    { id: "trash", label: "Trash", Icon: Trash2 },
  ];

  const handleCreateVault = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newVaultName.trim()) return;
    try {
      const root = (await ipc.getVaultsRoot()) || (await ipc.pickVaultsRoot());
      if (!root) return;
      const created = await ipc.createVault(root, newVaultName.trim());
      ensureVaultIcon(
        created.path,
        recentVaults.map((v) => v.path)
      );
      setNewVaultName("");
      await openVaultByPath(created.path);
      setShowVaultSettings(false);
    } catch (err) {
      setMessage(String(err));
    }
  };

  const handleUploadIcon = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    if (!file.type.startsWith("image/")) {
      setMessage("Please choose a valid image file.");
      return;
    }
    if (file.size > 512 * 1024) {
      setMessage("Icon image must be 512 KB or smaller.");
      return;
    }
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === "string") {
        setVaultIcon({
          icon: vaultIcon?.icon ?? "book",
          color: vaultIcon?.color ?? "#5260e6",
          image: reader.result,
        });
        setMessage("Vault icon updated.");
      }
    };
    reader.readAsDataURL(file);
  };

  const handleImportFiles = async () => {
    try {
      setImportOk(false);
      setMessage(null);
      const files = await ipc.pickFiles();
      if (!files || files.length === 0) return;
      await ipc.importPaths("", files, epoch);
      await refreshTree();
      setImportOk(true);
      setMessage(`Imported ${files.length} file${files.length === 1 ? "" : "s"}.`);
    } catch (err) {
      setMessage(String(err));
    }
  };

  const handleImportFolder = async () => {
    try {
      setImportOk(false);
      setMessage(null);
      const folder = await ipc.pickFolder();
      if (!folder) return;
      await ipc.importPaths("", [folder], epoch);
      await refreshTree();
      setImportOk(true);
      setMessage("Imported folder.");
    } catch (err) {
      setMessage(String(err));
    }
  };

  const handleExportVault = async () => {
    try {
      setImportOk(false);
      setMessage(null);
      const dest = await ipc.pickFolder();
      if (!dest) return;
      await ipc.exportPath("", dest, epoch);
      setImportOk(true);
      setMessage(`Exported vault to ${dest}.`);
    } catch (err) {
      setMessage(String(err));
    }
  };

  const filteredVaults = recentVaults.filter((v) => {
    const q = vaultFilter.trim().toLowerCase();
    if (!q) return true;
    return (v.name ?? "").toLowerCase().includes(q) || v.path.toLowerCase().includes(q);
  });

  const filteredDashboards = DASHBOARD_TEMPLATES.filter((d) => {
    if (dashCategory !== "All styles" && d.category !== dashCategory) return false;
    const q = dashQuery.trim().toLowerCase();
    if (!q) return true;
    return (
      d.name.toLowerCase().includes(q) ||
      d.category.toLowerCase().includes(q) ||
      d.vendor.toLowerCase().includes(q)
    );
  });

  return (
    <DialogFrame
      title={vault?.name || "Vault Settings"}
      onClose={() => setShowVaultSettings(false)}
      wide
      tabbed
    >
      <nav className="sb-pref-tabs" role="tablist" aria-label="Vault settings sections">
        {tabs.map(({ id, label, Icon }) => (
          <button
            key={id}
            type="button"
            role="tab"
            aria-selected={tab === id}
            className={`sb-pref-tab${tab === id ? " active" : ""}`}
            onClick={() => setTab(id)}
          >
            <Icon size={16} />
            <span>{label}</span>
          </button>
        ))}
      </nav>

      <div className="sb-settings-pane">
        {tab === "general" && (
          <div className="sb-settings-stack">
            <h2 className="sb-settings-heading">General</h2>
            <div>
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 8 }}>
                <span className="sb-field-label" style={{ margin: 0 }}>
                  Vault icon
                </span>
                <label className="sb-btn" style={{ height: 28, fontSize: 12, cursor: "pointer" }}>
                  <Upload size={12} /> Upload image
                  <input
                    type="file"
                    accept="image/*"
                    style={{ display: "none" }}
                    onChange={handleUploadIcon}
                  />
                </label>
              </div>
              <div className="sb-icon-grid">
                {VAULT_ICON_OPTIONS.map(({ id, Icon, label }) => {
                  const selected = !vaultIcon?.image && (vaultIcon?.icon ?? "book") === id;
                  return (
                    <button
                      key={id}
                      type="button"
                      className={`sb-icon-pick${selected ? " active" : ""}`}
                      aria-label={label}
                      title={label}
                      onClick={() =>
                        setVaultIcon({
                          icon: id,
                          color: vaultIcon?.color ?? "#5260e6",
                        })
                      }
                    >
                      <Icon size={18} />
                    </button>
                  );
                })}
              </div>
              <div style={{ display: "flex", gap: 6, marginTop: 8 }}>
                {VAULT_COLORS.map((color) => (
                  <button
                    key={color}
                    type="button"
                    aria-label={`Color ${color}`}
                    className={`sb-color-dot${(vaultIcon?.color ?? "#5260e6") === color ? " active" : ""}`}
                    style={{ background: color }}
                    onClick={() =>
                      setVaultIcon({
                        icon: vaultIcon?.icon ?? "book",
                        color,
                      })
                    }
                  />
                ))}
              </div>
            </div>

            <div>
              <span className="sb-field-label">Folder on disk</span>
              <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
                <div className="sb-mono-box" style={{ flex: 1 }}>
                  {vault?.path || "None"}
                </div>
                {vault?.path && (
                  <button
                    type="button"
                    className="sb-btn"
                    onClick={() => {
                      void navigator.clipboard?.writeText(vault.path);
                      setMessage("Copied vault path.");
                    }}
                  >
                    Copy
                  </button>
                )}
              </div>
            </div>

            <div className="sb-stats-grid">
              <div className="sb-stat-card">
                <span>Notes</span>
                <strong>{stats?.notes?.count ?? "—"}</strong>
              </div>
              <div className="sb-stat-card">
                <span>Attachments</span>
                <strong>{stats?.attachments?.count ?? "—"}</strong>
              </div>
              <div className="sb-stat-card">
                <span>Links</span>
                <strong>{stats?.links ?? "—"}</strong>
              </div>
              <div className="sb-stat-card">
                <span>Broken links</span>
                <strong>{stats?.brokenLinks ?? "—"}</strong>
              </div>
              <div className="sb-stat-card">
                <span>Tags</span>
                <strong>{stats?.tags ?? "—"}</strong>
              </div>
              <div className="sb-stat-card">
                <span>Index DB</span>
                <strong>{formatBytes(stats?.index?.sqliteBytes)}</strong>
              </div>
            </div>

            <div style={{ display: "flex", flexWrap: "wrap", gap: 8 }}>
              <button
                type="button"
                className="sb-btn"
                onClick={async () => {
                  try {
                    await ipc.flushDeferredLinks(epoch);
                    setMessage("Deferred links flushed.");
                  } catch (err) {
                    setMessage(String(err));
                  }
                }}
              >
                <RefreshCw size={13} /> Repair links
              </button>
              <button
                type="button"
                className="sb-btn"
                onClick={async () => {
                  if (!vault?.path) return;
                  try {
                    await ipc.resetVaultLocalCopy(vault.path, epoch);
                    setMessage("Local index copy reset.");
                  } catch (err) {
                    setMessage(String(err));
                  }
                }}
              >
                Reset local index
              </button>
              {vault?.path && (
                <button
                  type="button"
                  className="sb-btn sb-btn-danger"
                  onClick={async () => {
                    if (!confirmDelete) {
                      setConfirmDelete(true);
                      return;
                    }
                    try {
                      await ipc.deleteVault(vault.path);
                      setShowVaultSettings(false);
                    } catch (err) {
                      setMessage(String(err));
                    }
                  }}
                >
                  <Trash2 size={13} /> {confirmDelete ? "Confirm move to Trash" : "Delete vault"}
                </button>
              )}
            </div>
            {message && <div className="sb-settings-help">{message}</div>}
          </div>
        )}

        {tab === "vaults" && (
          <div className="sb-settings-stack">
            <h2 className="sb-settings-heading">Vaults</h2>
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
              <button
                type="button"
                className="sb-btn"
                onClick={() => {
                  setShowVaultSettings(false);
                  void pickAndOpenVault();
                }}
              >
                <FolderOpen size={13} /> Open folder
              </button>
              <form onSubmit={(e) => void handleCreateVault(e)} style={{ display: "flex", gap: 6, flex: 1, minWidth: 200 }}>
                <input
                  className="sb-input"
                  placeholder="New vault name..."
                  value={newVaultName}
                  onChange={(e) => setNewVaultName(e.target.value)}
                />
                <button type="submit" className="sb-btn sb-btn-primary">
                  <Plus size={13} /> New vault
                </button>
              </form>
            </div>
            <div className="sb-search-input-wrap">
              <Search size={14} className="sb-search-input-icon" />
              <input
                className="sb-input"
                placeholder="Filter local vaults..."
                value={vaultFilter}
                onChange={(e) => setVaultFilter(e.target.value)}
                style={{ paddingLeft: 34 }}
              />
            </div>
            <div className="sb-settings-list">
              {filteredVaults.map((v) => {
                const iconCfg = ensureVaultIcon(
                  v.path,
                  recentVaults.map((r) => r.path).filter((p) => p !== v.path)
                );
                return (
                  <div key={v.path} className="sb-settings-row">
                    <div style={{ display: "flex", alignItems: "center", gap: 10, minWidth: 0 }}>
                      <VaultIconBadge config={iconCfg} size={28} />
                      <div style={{ minWidth: 0 }}>
                        <div style={{ fontSize: 13, fontWeight: 600 }}>
                          {v.name || v.path.split("/").pop()}
                        </div>
                        <div className="sb-mono-path">{v.path}</div>
                      </div>
                    </div>
                    <div style={{ display: "flex", gap: 6, flexShrink: 0 }}>
                      <button
                        type="button"
                        className="sb-btn"
                        onClick={() => {
                          void openVaultByPath(v.path);
                          setShowVaultSettings(false);
                        }}
                      >
                        Open
                      </button>
                      <button
                        type="button"
                        className="sb-icon-btn sb-dialog-close"
                        title="Remove from recents"
                        aria-label={`Remove ${v.name}`}
                        onClick={() => void removeRecentVault(v.path)}
                      >
                        <X size={14} />
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>
            {message && <div className="sb-settings-help">{message}</div>}
          </div>
        )}

        {tab === "dashboards" && (
          <div className="sb-settings-stack">
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12, flexWrap: "wrap" }}>
              <div>
                <h2 className="sb-settings-heading">Dashboards</h2>
                <p className="sb-settings-help" style={{ margin: "2px 0 0" }}>
                  Choose from all {DASHBOARD_TEMPLATES.length} standalone HTML templates with real previews.
                </p>
              </div>
              <button
                type="button"
                className="sb-btn sb-btn-primary"
                onClick={() => setShowFullGallery(true)}
              >
                <LayoutGrid size={15} /> Create HTML dashboard
              </button>
            </div>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10, flexWrap: "wrap" }}>
              <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
                {DASHBOARD_TEMPLATE_CATEGORIES.map((cat) => (
                  <button
                    key={cat}
                    type="button"
                    className={`sb-btn${dashCategory === cat ? " sb-btn-primary" : ""}`}
                    style={{ height: 32, padding: "0 14px", borderRadius: 999 }}
                    onClick={() => setDashCategory(cat)}
                  >
                    {cat}
                  </button>
                ))}
              </div>
              <div className="sb-search-input-wrap" style={{ maxWidth: 220 }}>
                <Search size={14} className="sb-search-input-icon" />
                <input
                  className="sb-input"
                  placeholder="Search templates..."
                  value={dashQuery}
                  onChange={(e) => setDashQuery(e.target.value)}
                  style={{ paddingLeft: 34, height: 32 }}
                />
              </div>
            </div>
            <div className="sb-dash-gallery">
              {filteredDashboards.map((d) => (
                <div key={d.id} className="sb-dash-tile">
                  <img
                    src={templateThumbnailUrl(d)}
                    alt={`${d.name} preview`}
                    className="sb-dash-thumb-img"
                    loading="lazy"
                  />
                  <div className="sb-dash-tile-label">
                    <strong>{d.name}</strong>
                    <span>{d.category}</span>
                  </div>
                  <div className="sb-dash-tile-overlay">
                    <button
                      type="button"
                      className="sb-btn"
                      onClick={() => setShowFullGallery(true)}
                    >
                      Show preview
                    </button>
                    <button
                      type="button"
                      className="sb-btn sb-btn-primary"
                      onClick={() => setShowFullGallery(true)}
                    >
                      Use template
                    </button>
                  </div>
                </div>
              ))}
            </div>
            <HtmlDashboardGalleryModal
              open={showFullGallery}
              onClose={() => {
                setShowFullGallery(false);
                setShowVaultSettings(false);
              }}
            />
          </div>
        )}

        {tab === "import-export" && (
          <div className="sb-settings-stack">
            <h2 className="sb-settings-heading">Import and export</h2>
            <div className="sb-settings-row">
              <div>
                <div style={{ fontSize: 13, fontWeight: 600 }}>Import files</div>
                <div className="sb-settings-help" style={{ margin: "2px 0 0" }}>
                  Markdown and text become notes; anything else is kept as is.
                </div>
              </div>
              <button type="button" className="sb-btn" onClick={() => void handleImportFiles()}>
                Choose files...
              </button>
            </div>
            <div className="sb-settings-row">
              <div>
                <div style={{ fontSize: 13, fontWeight: 600 }}>Import a folder</div>
                <div className="sb-settings-help" style={{ margin: "2px 0 0" }}>
                  Keeps its folder structure. Existing names are never overwritten.
                </div>
              </div>
              <button type="button" className="sb-btn" onClick={() => void handleImportFolder()}>
                Choose folder...
              </button>
            </div>
            <div className="sb-settings-row">
              <div>
                <div style={{ fontSize: 13, fontWeight: 600 }}>Export this vault</div>
                <div className="sb-settings-help" style={{ margin: "2px 0 0" }}>
                  Saves a copy of every note and file to a folder on your computer.
                </div>
              </div>
              <button type="button" className="sb-btn" onClick={() => void handleExportVault()}>
                Export...
              </button>
            </div>
            {message && (
              <div className={importOk ? "sb-success-banner" : "sb-error-banner"}>{message}</div>
            )}
          </div>
        )}

        {tab === "config" && (
          <div className="sb-settings-stack">
            <h2 className="sb-settings-heading">Config &amp; Types</h2>
            <div>
              <label className="sb-field-label" htmlFor="sb-vault-config">
                Vault config.json
              </label>
              <textarea
                id="sb-vault-config"
                className="sb-textarea"
                rows={7}
                value={configText}
                onChange={(e) => setConfigText(e.target.value)}
                placeholder="{}"
              />
              <button
                type="button"
                className="sb-btn sb-btn-primary"
                style={{ marginTop: 8 }}
                onClick={async () => {
                  try {
                    if (configText.trim()) JSON.parse(configText);
                    await ipc.setVaultConfig(configText, epoch);
                    setImportOk(true);
                    setMessage("Saved config.json.");
                  } catch (err) {
                    setImportOk(false);
                    setMessage(String(err));
                  }
                }}
              >
                Save config
              </button>
            </div>
            <div>
              <label className="sb-field-label" htmlFor="sb-vault-types">
                Property types.json
              </label>
              <textarea
                id="sb-vault-types"
                className="sb-textarea"
                rows={7}
                value={typesText}
                onChange={(e) => setTypesText(e.target.value)}
                placeholder="{}"
              />
              <button
                type="button"
                className="sb-btn"
                style={{ marginTop: 8 }}
                onClick={async () => {
                  try {
                    if (typesText.trim()) JSON.parse(typesText);
                    await ipc.setVaultTypes(typesText, epoch);
                    setImportOk(true);
                    setMessage("Saved types.json.");
                  } catch (err) {
                    setImportOk(false);
                    setMessage(String(err));
                  }
                }}
              >
                Save types
              </button>
            </div>
            {message && (
              <div className={importOk ? "sb-success-banner" : "sb-error-banner"}>{message}</div>
            )}
          </div>
        )}

        {tab === "trash" && (
          <div className="sb-settings-stack">
            <h2 className="sb-settings-heading">Trash</h2>
            {trashItems.length === 0 ? (
              <p className="sb-settings-help">Trash is empty.</p>
            ) : (
              <div className="sb-settings-list">
                {trashItems.map((item) => (
                  <div key={`${item.stamp}/${item.relPath}`} className="sb-settings-row">
                    <div style={{ minWidth: 0 }}>
                      <div style={{ fontSize: 13, fontWeight: 500 }}>{item.relPath}</div>
                      <div className="sb-mono-path">{item.stamp}</div>
                    </div>
                    <div style={{ display: "flex", gap: 6, flexShrink: 0 }}>
                      <button
                        type="button"
                        className="sb-btn sb-btn-primary"
                        onClick={async () => {
                          setMessage(null);
                          try {
                            const restored = await ipc.restoreTrashCopy(
                              item.stamp,
                              item.relPath,
                              epoch
                            );
                            setTrashItems((prev) =>
                              prev.filter(
                                (x) => !(x.stamp === item.stamp && x.relPath === item.relPath)
                              )
                            );
                            setTrashPreview(null);
                            await refreshTree();
                            recordWorkspaceUpdate(
                              {
                                kind: "success",
                                title: "Note restored",
                                detail: `Restored "${restored}" from Trash.`,
                              },
                              vault?.path
                            );
                            setImportOk(true);
                            setMessage(`Restored to "${restored}".`);
                          } catch (err) {
                            setImportOk(false);
                            setMessage(String(err));
                          }
                        }}
                      >
                        <RotateCcw size={13} /> Restore
                      </button>
                      <button
                        type="button"
                        className="sb-btn"
                        onClick={async () => {
                          setMessage(null);
                          try {
                            const txt = await ipc.readTrashCopy(item.stamp, item.relPath, epoch);
                            setTrashPreview(txt);
                          } catch (err) {
                            setImportOk(false);
                            setMessage(String(err));
                          }
                        }}
                      >
                        Preview
                      </button>
                      <button
                        type="button"
                        className="sb-btn sb-btn-danger"
                        onClick={async () => {
                          setMessage(null);
                          try {
                            await ipc.deleteTrashCopy(item.stamp, item.relPath, epoch);
                            setTrashItems((prev) =>
                              prev.filter(
                                (x) => !(x.stamp === item.stamp && x.relPath === item.relPath)
                              )
                            );
                            setTrashPreview(null);
                          } catch (err) {
                            setImportOk(false);
                            setMessage(String(err));
                          }
                        }}
                      >
                        Delete
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            )}
            {trashPreview !== null && (
              <pre className="sb-mono-box" style={{ maxHeight: 160, overflow: "auto" }}>
                {trashPreview}
              </pre>
            )}
            {message && (
              <div className={importOk ? "sb-success-banner" : "sb-error-banner"}>{message}</div>
            )}
          </div>
        )}
      </div>
    </DialogFrame>
  );
};

export const ShareDialog: React.FC = () => {
  const { showShareDialog, setShowShareDialog, activeFile } = useAppState();
  const [copied, setCopied] = useState(false);
  if (!showShareDialog) return null;

  const target = activeFile?.path || "Current Vault";
  const handleCopy = () => {
    void navigator.clipboard?.writeText(target);
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };

  return (
    <DialogFrame title="Share" onClose={() => setShowShareDialog(false)}>
      <div>
        <span className="sb-field-label">Target Path</span>
        <div className="sb-mono-box">{target}</div>
      </div>
      <div style={{ display: "flex", justifyContent: "flex-end" }}>
        <button type="button" className="sb-btn sb-btn-primary" onClick={handleCopy}>
          {copied ? "Copied path" : "Copy path"}
        </button>
      </div>
    </DialogFrame>
  );
};
