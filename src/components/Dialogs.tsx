import React, { useEffect, useState } from "react";
import {
  BookOpen,
  Bot,
  Brain,
  Code2,
  Compass,
  Database,
  Download,
  FileText,
  Flame,
  Folder,
  FolderOpen,
  Globe,
  HardDrive,
  History,
  Info,
  KeyRound,
  Layers,
  LayoutGrid,
  Link2,
  Lock,
  Monitor,
  Moon,
  Palette,
  Plus,
  RefreshCw,
  Rocket,
  Search,
  Settings,
  Sparkles,
  Sun,
  Trash2,
  Upload,
  User,
  Users,
  X,
  Zap,
  type LucideIcon,
} from "lucide-react";
import { ipc } from "../api/ipc";
import { ThemeMode, useAppState } from "../state/appStore";

interface DialogFrameProps {
  title: string;
  onClose: () => void;
  wide?: boolean;
  children: React.ReactNode;
}

const DialogFrame: React.FC<DialogFrameProps> = ({ title, onClose, wide = false, children }) => {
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
            className="sb-icon-btn sb-icon-btn-sm"
            onClick={onClose}
            aria-label="Close"
          >
            <X size={15} />
          </button>
        </div>
        <div className={wide ? "sb-dialog-body-wide" : "sb-dialog-body"}>{children}</div>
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

export const VAULT_ICON_OPTIONS: Array<{ id: string; Icon: LucideIcon; label: string }> = [
  { id: "book", Icon: BookOpen, label: "Book" },
  { id: "brain", Icon: Brain, label: "Brain" },
  { id: "folder", Icon: Folder, label: "Folder" },
  { id: "file", Icon: FileText, label: "Document" },
  { id: "key", Icon: KeyRound, label: "Key" },
  { id: "layers", Icon: Layers, label: "Layers" },
  { id: "sparkles", Icon: Sparkles, label: "Sparkles" },
  { id: "rocket", Icon: Rocket, label: "Rocket" },
  { id: "compass", Icon: Compass, label: "Compass" },
  { id: "code", Icon: Code2, label: "Code" },
  { id: "flame", Icon: Flame, label: "Flame" },
  { id: "zap", Icon: Zap, label: "Zap" },
  { id: "globe", Icon: Globe, label: "Globe" },
  { id: "bot", Icon: Bot, label: "Bot" },
];

const VAULT_COLORS = ["#5260e6", "#059669", "#d97706", "#db2777", "#0891b2", "#7c3aed", "#3d4350"];

type DashboardCategory = "All styles" | "Minimal" | "Agents OS" | "Colorful" | "Dark";

const BUNDLED_DASHBOARDS: Array<{
  file: string;
  name: string;
  category: Exclude<DashboardCategory, "All styles">;
}> = [
  { file: "orbit-agentic-os.html", name: "Orbit Agents OS", category: "Agents OS" },
  { file: "meridian-agentic-os.html", name: "Meridian Agents OS", category: "Agents OS" },
  { file: "cosmos-agentic-os.html", name: "Cosmos Agents OS", category: "Agents OS" },
  { file: "sales-os.html", name: "Sales OS", category: "Agents OS" },
  { file: "marketing-os.html", name: "Marketing OS", category: "Agents OS" },
  { file: "tabler.html", name: "Tabler", category: "Minimal" },
  { file: "paper-dashboard.html", name: "Paper Dashboard", category: "Minimal" },
  { file: "light-bootstrap-dashboard.html", name: "Light Bootstrap", category: "Minimal" },
  { file: "plainadmin.html", name: "PlainAdmin", category: "Minimal" },
  { file: "adminkit.html", name: "AdminKit", category: "Minimal" },
  { file: "material-dashboard-v3.html", name: "Material Dashboard", category: "Colorful" },
  { file: "argon-dashboard.html", name: "Argon", category: "Colorful" },
  { file: "sneat-html-admin-template-free.html", name: "Sneat", category: "Colorful" },
  { file: "materio-bootstrap-html-admin-template-free.html", name: "Materio", category: "Colorful" },
  { file: "mazer.html", name: "Mazer", category: "Colorful" },
  { file: "AdminLTE.html", name: "AdminLTE", category: "Colorful" },
  { file: "black-dashboard.html", name: "Black Dashboard", category: "Dark" },
  { file: "corona-free-dark-bootstrap-admin-template.html", name: "Corona", category: "Dark" },
];

export const AuthDialog: React.FC = () => {
  const { showAuthDialog, setShowAuthDialog, serverUrl, setServerUrl } = useAppState();
  const [authTab, setAuthTab] = useState<"signin" | "signup">("signin");
  const [name, setName] = useState("");
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [remember, setRemember] = useState(true);
  const [editingServer, setEditingServer] = useState(false);
  const [draftServer, setDraftServer] = useState(serverUrl);
  const [status, setStatus] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    setDraftServer(serverUrl);
    setStatus(null);
  }, [serverUrl, showAuthDialog]);

  if (!showAuthDialog) return null;

  const handleGoogleOauth = async () => {
    setBusy(true);
    try {
      setStatus("Listening on loopback for OAuth callback...");
      await ipc.googleOauthListen();
      await ipc.googleOauthAwait();
      setStatus("Sign-in complete.");
    } catch (err) {
      setStatus(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleFormSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!serverUrl.trim()) {
      setStatus(
        "No sync server is configured yet. Set a self-hosted server URL below before signing in with email/password."
      );
      setEditingServer(true);
      return;
    }
    setStatus(
      "Email/password authentication requires a compatible remote collaboration backend. Local-only vaults work without signing in."
    );
  };

  return (
    <DialogFrame
      title={authTab === "signin" ? "Welcome back" : "Create your account"}
      onClose={() => setShowAuthDialog(false)}
    >
      <div className="sb-auth-tabs" role="tablist">
        <button
          type="button"
          role="tab"
          aria-selected={authTab === "signin"}
          className={`sb-auth-tab${authTab === "signin" ? " active" : ""}`}
          onClick={() => {
            setAuthTab("signin");
            setStatus(null);
          }}
        >
          Sign in
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={authTab === "signup"}
          className={`sb-auth-tab${authTab === "signup" ? " active" : ""}`}
          onClick={() => {
            setAuthTab("signup");
            setStatus(null);
          }}
        >
          Sign up
        </button>
      </div>

      <button
        type="button"
        className="sb-btn"
        onClick={() => void handleGoogleOauth()}
        disabled={busy}
        style={{ width: "100%", height: 38 }}
      >
        {busy ? "Waiting for callback..." : "Continue with Google"}
      </button>

      <div className="sb-auth-divider">
        <span>or</span>
      </div>

      <form onSubmit={handleFormSubmit} className="sb-settings-stack" style={{ gap: 10 }}>
        {authTab === "signup" && (
          <input
            type="text"
            className="sb-input"
            placeholder="Name"
            aria-label="Name"
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
        )}
        <input
          type="email"
          className="sb-input"
          placeholder="Email"
          aria-label="Email"
          value={email}
          onChange={(e) => setEmail(e.target.value)}
        />
        <input
          type="password"
          className="sb-input"
          placeholder="Password"
          aria-label="Password"
          value={password}
          onChange={(e) => setPassword(e.target.value)}
        />
        <label className="sb-auth-remember">
          <input
            type="checkbox"
            checked={remember}
            onChange={(e) => setRemember(e.target.checked)}
          />
          <span>Remember me</span>
        </label>
        <button type="submit" className="sb-btn sb-btn-primary" style={{ width: "100%", height: 38 }}>
          {authTab === "signin" ? "Sign in" : "Create account"}
        </button>
      </form>

      {status && <div className="sb-settings-help" style={{ margin: 0 }}>{status}</div>}

      <div className="sb-auth-footer">
        <div style={{ fontSize: 12, color: "var(--sb-muted)" }}>
          {serverUrl ? `Server: ${serverUrl}` : "Local-only mode (no remote server configured)"}
        </div>
        <button
          type="button"
          className="sb-home-link"
          style={{ fontSize: 12 }}
          onClick={() => setEditingServer((s) => !s)}
        >
          Use a self-hosted server
        </button>
      </div>

      {editingServer && (
        <div style={{ display: "flex", gap: 8 }}>
          <input
            type="url"
            className="sb-input"
            placeholder="https://notes.example.com"
            aria-label="Self-hosted server URL"
            value={draftServer}
            onChange={(e) => setDraftServer(e.target.value)}
          />
          <button
            type="button"
            className="sb-btn sb-btn-primary"
            onClick={() => {
              void setServerUrl(draftServer.trim());
              setEditingServer(false);
              setStatus(draftServer.trim() ? "Server URL saved." : "Switched to local-only mode.");
            }}
          >
            Save
          </button>
        </div>
      )}
    </DialogFrame>
  );
};

type AccountTab = "profile" | "appearance" | "vaults" | "ai-tools" | "connection" | "about";

const PROFILE_KEY = "sb.profile.v1";

export const AccountSettingsDialog: React.FC = () => {
  const {
    showAccountSettings,
    setShowAccountSettings,
    setShowAuthDialog,
    serverUrl,
    setServerUrl,
    themeMode,
    setThemeMode,
    recentVaults,
    openVaultByPath,
    pickAndOpenVault,
    agents,
    refreshAgents,
  } = useAppState();
  const [tab, setTab] = useState<AccountTab>("profile");
  const [draftUrl, setDraftUrl] = useState(serverUrl);
  const [savedUrl, setSavedUrl] = useState(false);
  const [displayName, setDisplayName] = useState(() => {
    try {
      const raw = localStorage.getItem(PROFILE_KEY);
      if (raw) return (JSON.parse(raw) as { name?: string }).name ?? "";
    } catch {
      // ignore
    }
    return "";
  });
  const [activityStatus, setActivityStatus] = useState(() => {
    try {
      const raw = localStorage.getItem(PROFILE_KEY);
      if (raw) return (JSON.parse(raw) as { status?: string }).status ?? "Local-first";
    } catch {
      // ignore
    }
    return "Local-first";
  });
  const [savedProfile, setSavedProfile] = useState(false);

  useEffect(() => {
    setDraftUrl(serverUrl);
    setSavedUrl(false);
    if (showAccountSettings) {
      void refreshAgents();
    }
  }, [serverUrl, showAccountSettings]);

  if (!showAccountSettings) return null;

  const saveProfile = () => {
    try {
      localStorage.setItem(PROFILE_KEY, JSON.stringify({ name: displayName, status: activityStatus }));
    } catch {
      // ignore
    }
    setSavedProfile(true);
    setTimeout(() => setSavedProfile(false), 1500);
  };

  const tabs: Array<{ id: AccountTab; label: string; Icon: LucideIcon }> = [
    { id: "profile", label: "Profile", Icon: User },
    { id: "appearance", label: "Appearance", Icon: Palette },
    { id: "vaults", label: "Vaults", Icon: FolderOpen },
    { id: "ai-tools", label: "AI tools", Icon: Bot },
    { id: "connection", label: "Connection", Icon: Link2 },
    { id: "about", label: "About", Icon: Info },
  ];

  return (
    <DialogFrame title="Account & App Settings" onClose={() => setShowAccountSettings(false)} wide>
      <nav className="sb-settings-rail" aria-label="Account settings sections">
        {tabs.map(({ id, label, Icon }) => (
          <button
            key={id}
            type="button"
            className={`sb-settings-tab${tab === id ? " active" : ""}`}
            onClick={() => setTab(id)}
          >
            <Icon size={14} />
            <span>{label}</span>
          </button>
        ))}
      </nav>

      <div className="sb-settings-pane">
        {tab === "profile" && (
          <div className="sb-settings-stack">
            <div>
              <label className="sb-field-label" htmlFor="sb-profile-name">
                Your name
              </label>
              <input
                id="sb-profile-name"
                className="sb-input"
                placeholder="Display name"
                value={displayName}
                onChange={(e) => setDisplayName(e.target.value)}
              />
            </div>
            <div>
              <label className="sb-field-label" htmlFor="sb-profile-status">
                Activity status
              </label>
              <input
                id="sb-profile-status"
                className="sb-input"
                placeholder="Local-first"
                value={activityStatus}
                onChange={(e) => setActivityStatus(e.target.value)}
              />
            </div>
            <div>
              <button type="button" className="sb-btn sb-btn-primary" onClick={saveProfile}>
                {savedProfile ? "Saved" : "Save profile"}
              </button>
            </div>
          </div>
        )}

        {tab === "appearance" && (
          <div className="sb-settings-stack">
            <div>
              <span className="sb-field-label">Theme</span>
              <p className="sb-settings-help">
                Follow your OS theme or pin Dark or Light mode.
              </p>
              <ThemeModeSelector mode={themeMode} onChange={setThemeMode} />
            </div>
          </div>
        )}

        {tab === "vaults" && (
          <div className="sb-settings-stack">
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
              <span className="sb-field-label" style={{ margin: 0 }}>
                Recent Vaults
              </span>
              <button
                type="button"
                className="sb-btn"
                onClick={() => {
                  setShowAccountSettings(false);
                  void pickAndOpenVault();
                }}
              >
                <FolderOpen size={13} /> Open Folder
              </button>
            </div>
            {recentVaults.length === 0 ? (
              <p className="sb-settings-help">No recent vaults recorded yet.</p>
            ) : (
              <div className="sb-settings-list">
                {recentVaults.map((v) => (
                  <div key={v.path} className="sb-settings-row">
                    <div style={{ minWidth: 0 }}>
                      <div style={{ fontSize: 13, fontWeight: 600, color: "var(--sb-text)" }}>
                        {v.name || v.path.split("/").pop()}
                      </div>
                      <div className="sb-mono-path">{v.path}</div>
                    </div>
                    <button
                      type="button"
                      className="sb-btn"
                      onClick={() => {
                        void openVaultByPath(v.path);
                        setShowAccountSettings(false);
                      }}
                    >
                      Open
                    </button>
                  </div>
                ))}
              </div>
            )}
          </div>
        )}

        {tab === "ai-tools" && (
          <div className="sb-settings-stack">
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
              <span className="sb-field-label" style={{ margin: 0 }}>
                Detected CLI Agents
              </span>
              <button type="button" className="sb-btn" onClick={() => void refreshAgents()}>
                <RefreshCw size={13} /> Check again
              </button>
            </div>
            {agents.length === 0 ? (
              <p className="sb-settings-help">
                No agent CLIs detected yet. Click &ldquo;Check again&rdquo; to probe Claude Code and Codex.
              </p>
            ) : (
              <div className="sb-settings-list">
                {agents.map((a) => (
                  <div key={a.id} className="sb-settings-row">
                    <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                      <span className={`sb-dot${a.available ? " ready" : ""}`} />
                      <strong style={{ fontSize: 13 }}>{a.name}</strong>
                    </div>
                    <span style={{ fontSize: 12, color: "var(--sb-muted)" }}>
                      {a.available ? "Ready" : "Not found"}
                    </span>
                  </div>
                ))}
              </div>
            )}
          </div>
        )}

        {tab === "connection" && (
          <div className="sb-settings-stack">
            <div>
              <label className="sb-field-label" htmlFor="sb-server-url-input">
                Remote Server URL (Optional)
              </label>
              <div style={{ display: "flex", gap: 8 }}>
                <input
                  id="sb-server-url-input"
                  className="sb-input"
                  placeholder="https://notes.example.com (leave empty for local-only)"
                  value={draftUrl}
                  onChange={(e) => {
                    setDraftUrl(e.target.value);
                    setSavedUrl(false);
                  }}
                />
                <button
                  type="button"
                  className="sb-btn sb-btn-primary"
                  onClick={() => {
                    void setServerUrl(draftUrl);
                    setSavedUrl(true);
                  }}
                >
                  {savedUrl ? "Saved" : "Save"}
                </button>
              </div>
            </div>
            <div>
              <span className="sb-field-label">Sign-In &amp; Sync</span>
              <button
                type="button"
                className="sb-btn"
                onClick={() => {
                  setShowAccountSettings(false);
                  setShowAuthDialog(true);
                }}
              >
                Open Sign-In Dialog
              </button>
            </div>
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
        <Icon size={13} />
        {label}
      </button>
    ))}
  </div>
);

type VaultTab =
  | "general"
  | "vaults"
  | "people"
  | "dashboards"
  | "mcp"
  | "skills"
  | "history"
  | "import-export"
  | "appearance"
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
    setShowAuthDialog,
    vault,
    recentVaults,
    openVaultByPath,
    pickAndOpenVault,
    removeRecentVault,
    refreshTree,
    vaultIcon,
    setVaultIcon,
    themeMode,
    setThemeMode,
    setActiveView,
  } = useAppState();
  const [tab, setTab] = useState<VaultTab>("general");
  const [stats, setStats] = useState<VaultStatsSummary | null>(null);
  const [vaultFilter, setVaultFilter] = useState("");
  const [dashCategory, setDashCategory] = useState<DashboardCategory>("All styles");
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

  const tabs: Array<{ id: VaultTab; label: string; Icon: LucideIcon; locked?: boolean }> = [
    { id: "general", label: "General", Icon: Settings },
    { id: "vaults", label: "Vaults", Icon: HardDrive },
    { id: "people", label: "People and access", Icon: Users, locked: true },
    { id: "dashboards", label: "Dashboards", Icon: LayoutGrid },
    { id: "mcp", label: "MCP", Icon: Link2, locked: true },
    { id: "skills", label: "Agent Skills", Icon: Sparkles, locked: true },
    { id: "history", label: "Version history", Icon: History, locked: true },
    { id: "import-export", label: "Import and export", Icon: Download },
    { id: "appearance", label: "Appearance", Icon: Palette },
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

  const renderLockedPanel = (title: string, extraNote?: string) => (
    <div className="sb-locked-panel">
      <Lock size={20} style={{ opacity: 0.7 }} />
      <strong>{title} unlocks with sync</strong>
      <p className="sb-settings-help" style={{ textAlign: "center", maxWidth: 340 }}>
        Turn on sync for this vault to invite people, set sharing and permissions, and connect AI
        clients.{extraNote ? ` ${extraNote}` : ""}
      </p>
      <button
        type="button"
        className="sb-btn sb-btn-primary"
        onClick={() => {
          setShowVaultSettings(false);
          setShowAuthDialog(true);
        }}
      >
        Turn on sync &amp; sharing →
      </button>
    </div>
  );

  const filteredVaults = recentVaults.filter((v) => {
    const q = vaultFilter.trim().toLowerCase();
    if (!q) return true;
    return (v.name ?? "").toLowerCase().includes(q) || v.path.toLowerCase().includes(q);
  });

  const filteredDashboards = BUNDLED_DASHBOARDS.filter(
    (d) => dashCategory === "All styles" || d.category === dashCategory
  );

  return (
    <DialogFrame
      title={vault?.name || "Vault Settings"}
      onClose={() => setShowVaultSettings(false)}
      wide
    >
      <nav className="sb-settings-rail" aria-label="Vault settings sections">
        {tabs.map(({ id, label, Icon, locked }) => (
          <button
            key={id}
            type="button"
            className={`sb-settings-tab${tab === id ? " active" : ""}`}
            onClick={() => setTab(id)}
          >
            <Icon size={14} />
            <span style={{ flex: 1, minWidth: 0, overflow: "hidden", textOverflow: "ellipsis" }}>
              {label}
            </span>
            {locked && <Lock size={11} style={{ opacity: 0.45, flexShrink: 0 }} />}
          </button>
        ))}
      </nav>

      <div className="sb-settings-pane">
        {tab === "general" && (
          <div className="sb-settings-stack">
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
                      <Icon size={15} />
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

            <div className="sb-settings-row">
              <div style={{ minWidth: 0 }}>
                <div style={{ fontSize: 13, fontWeight: 600 }}>Turn on sync &amp; sharing</div>
                <div className="sb-settings-help" style={{ margin: "2px 0 0" }}>
                  Sign in to sync this vault across devices and invite teammates.
                </div>
              </div>
              <button
                type="button"
                className="sb-btn sb-btn-primary"
                onClick={() => {
                  setShowVaultSettings(false);
                  setShowAuthDialog(true);
                }}
              >
                Sign in to turn on
              </button>
            </div>

            <div>
              <span className="sb-field-label">Folder on disk</span>
              <div className="sb-mono-box">{vault?.path || "None"}</div>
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
              {filteredVaults.map((v) => (
                <div key={v.path} className="sb-settings-row">
                  <div style={{ minWidth: 0 }}>
                    <div style={{ fontSize: 13, fontWeight: 600 }}>
                      {v.name || v.path.split("/").pop()}
                    </div>
                    <div className="sb-mono-path">{v.path}</div>
                  </div>
                  <div style={{ display: "flex", gap: 6 }}>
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
                      className="sb-icon-btn sb-icon-btn-sm"
                      title="Remove from recents"
                      aria-label={`Remove ${v.name}`}
                      onClick={() => void removeRecentVault(v.path)}
                    >
                      <X size={13} />
                    </button>
                  </div>
                </div>
              ))}
            </div>
            {message && <div className="sb-settings-help">{message}</div>}
          </div>
        )}

        {tab === "people" && renderLockedPanel("People and access")}

        {tab === "dashboards" && (
          <div className="sb-settings-stack">
            <p className="sb-settings-help" style={{ margin: 0 }}>
              Choose a bundled dashboard template. Open any template to preview it live.
            </p>
            <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
              {(["All styles", "Minimal", "Agents OS", "Colorful", "Dark"] as const).map((cat) => (
                <button
                  key={cat}
                  type="button"
                  className={`sb-btn${dashCategory === cat ? " sb-btn-primary" : ""}`}
                  style={{ height: 28, padding: "0 12px", fontSize: 12 }}
                  onClick={() => setDashCategory(cat)}
                >
                  {cat}
                </button>
              ))}
            </div>
            <div className="sb-dash-grid">
              {filteredDashboards.map((d) => (
                <div key={d.file} className="sb-dash-card">
                  <div>
                    <strong style={{ fontSize: 13 }}>{d.name}</strong>
                    <div style={{ fontSize: 11.5, color: "var(--sb-muted)" }}>{d.category}</div>
                  </div>
                  <button
                    type="button"
                    className="sb-btn"
                    style={{ height: 28, fontSize: 12 }}
                    onClick={() => {
                      window.open(`/dashboard-templates/${d.file}`, "_blank", "noopener");
                    }}
                  >
                    Preview
                  </button>
                </div>
              ))}
            </div>
          </div>
        )}

        {tab === "mcp" && renderLockedPanel("MCP")}

        {tab === "skills" &&
          renderLockedPanel(
            "Agent Skills",
            "Local skill directories remain inspectable from the Workspace Panel → Skills view."
          )}

        {tab === "history" && renderLockedPanel("Versioning")}

        {tab === "import-export" && (
          <div className="sb-settings-stack">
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

        {tab === "appearance" && (
          <div className="sb-settings-stack">
            <div>
              <span className="sb-field-label">Theme</span>
              <p className="sb-settings-help">
                Switch between System, Light, and Dark appearance modes.
              </p>
              <ThemeModeSelector mode={themeMode} onChange={setThemeMode} />
            </div>
            <div>
              <button
                type="button"
                className="sb-btn"
                onClick={() => {
                  setShowVaultSettings(false);
                  setActiveView("skills");
                }}
              >
                <Sparkles size={13} /> Open local Skills view
              </button>
            </div>
          </div>
        )}

        {tab === "config" && (
          <div className="sb-settings-stack">
            <div>
              <label className="sb-field-label" htmlFor="sb-vault-config">
                Vault config.json
              </label>
              <textarea
                id="sb-vault-config"
                className="sb-textarea"
                rows={5}
                value={configText}
                onChange={(e) => setConfigText(e.target.value)}
                placeholder="{}"
              />
              <button
                type="button"
                className="sb-btn sb-btn-primary"
                style={{ marginTop: 6 }}
                onClick={async () => {
                  try {
                    await ipc.setVaultConfig(configText, epoch);
                    setMessage("Saved config.json.");
                  } catch (err) {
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
                rows={5}
                value={typesText}
                onChange={(e) => setTypesText(e.target.value)}
                placeholder="{}"
              />
              <button
                type="button"
                className="sb-btn"
                style={{ marginTop: 6 }}
                onClick={async () => {
                  try {
                    await ipc.setVaultTypes(typesText, epoch);
                    setMessage("Saved types.json.");
                  } catch (err) {
                    setMessage(String(err));
                  }
                }}
              >
                Save types
              </button>
            </div>
            {message && <div className="sb-settings-help">{message}</div>}
          </div>
        )}

        {tab === "trash" && (
          <div className="sb-settings-stack">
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
                    <div style={{ display: "flex", gap: 6 }}>
                      <button
                        type="button"
                        className="sb-btn"
                        onClick={async () => {
                          try {
                            const txt = await ipc.readTrashCopy(item.stamp, item.relPath, epoch);
                            setTrashPreview(txt);
                          } catch (err) {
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
                          try {
                            await ipc.deleteTrashCopy(item.stamp, item.relPath, epoch);
                            setTrashItems((prev) =>
                              prev.filter(
                                (x) => !(x.stamp === item.stamp && x.relPath === item.relPath)
                              )
                            );
                          } catch (err) {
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
            {message && <div className="sb-settings-help">{message}</div>}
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
