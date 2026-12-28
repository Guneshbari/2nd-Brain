import React, { useEffect, useState } from "react";
import {
  Bot,
  Database,
  FolderOpen,
  HardDrive,
  Info,
  Link2,
  Moon,
  Palette,
  Plus,
  RefreshCw,
  Settings,
  Sun,
  Trash2,
  User,
  X,
  type LucideIcon,
} from "lucide-react";
import { ipc } from "../api/ipc";
import { useAppState } from "../state/appStore";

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

export const AuthDialog: React.FC = () => {
  const { showAuthDialog, setShowAuthDialog } = useAppState();
  const [status, setStatus] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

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

  return (
    <DialogFrame title="Sign In" onClose={() => setShowAuthDialog(false)}>
      <p style={{ margin: 0, fontSize: 13, color: "var(--sb-text-dim)" }}>
        Connect an optional sync endpoint using loopback OAuth. All notes stay local on your device by default.
      </p>
      <button
        type="button"
        className="sb-btn sb-btn-primary"
        onClick={() => void handleGoogleOauth()}
        disabled={busy}
        style={{ width: "100%", height: 36 }}
      >
        {busy ? "Waiting for callback..." : "Continue with Google (Loopback OAuth)"}
      </button>
      {status && <div style={{ fontSize: 12.5, color: "var(--sb-muted)" }}>{status}</div>}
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
    theme,
    toggleTheme,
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
                Switch between Dark and Light surfaces. Your choice is saved automatically.
              </p>
              <button type="button" className="sb-btn" onClick={toggleTheme}>
                {theme === "dark" ? <Sun size={14} /> : <Moon size={14} />}
                Switch to {theme === "dark" ? "Light" : "Dark"} mode
              </button>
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
              <span className="sb-field-label">Loopback OAuth</span>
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

type VaultTab = "general" | "vaults" | "config" | "trash" | "appearance";

interface VaultStatsSummary {
  notes?: { count?: number; bytes?: number };
  attachments?: { count?: number; bytes?: number };
  otherFiles?: { count?: number; bytes?: number };
  tags?: number;
  links?: number;
  brokenLinks?: number;
  index?: { sqliteBytes?: number };
  history?: { totalBytes?: number };
}

interface TrashCopyItem {
  stamp: string;
  relPath: string;
  size?: number;
}

export const VaultSettingsDialog: React.FC = () => {
  const {
    showVaultSettings,
    setShowVaultSettings,
    vault,
    recentVaults,
    openVaultByPath,
    pickAndOpenVault,
    theme,
    toggleTheme,
  } = useAppState();
  const [tab, setTab] = useState<VaultTab>("general");
  const [stats, setStats] = useState<VaultStatsSummary | null>(null);
  const [configText, setConfigText] = useState("");
  const [typesText, setTypesText] = useState("");
  const [trashItems, setTrashItems] = useState<TrashCopyItem[]>([]);
  const [trashPreview, setTrashPreview] = useState<string | null>(null);
  const [newVaultName, setNewVaultName] = useState("");
  const [message, setMessage] = useState<string | null>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);

  const epoch = vault?.epoch ?? null;

  useEffect(() => {
    if (!showVaultSettings || !vault) return;
    setMessage(null);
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
    { id: "config", label: "Config & Types", Icon: Database },
    { id: "trash", label: "Trash", Icon: Trash2 },
    { id: "appearance", label: "Appearance", Icon: Palette },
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

  return (
    <DialogFrame title="Vault Settings" onClose={() => setShowVaultSettings(false)} wide>
      <nav className="sb-settings-rail" aria-label="Vault settings sections">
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
        {tab === "general" && (
          <div className="sb-settings-stack">
            <div>
              <span className="sb-field-label">Vault Location</span>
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
            <form onSubmit={(e) => void handleCreateVault(e)} style={{ display: "flex", gap: 8 }}>
              <input
                className="sb-input"
                placeholder="New vault name..."
                value={newVaultName}
                onChange={(e) => setNewVaultName(e.target.value)}
              />
              <button type="submit" className="sb-btn sb-btn-primary">
                <Plus size={13} /> Create
              </button>
            </form>
            <button
              type="button"
              className="sb-btn"
              onClick={() => {
                setShowVaultSettings(false);
                void pickAndOpenVault();
              }}
            >
              <FolderOpen size={13} /> Open another vault folder
            </button>
            <div className="sb-settings-list">
              {recentVaults.map((v) => (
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
                      onClick={() => void ipc.removeRecentVault(v.path)}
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

        {tab === "appearance" && (
          <div className="sb-settings-stack">
            <div>
              <span className="sb-field-label">Appearance</span>
              <p className="sb-settings-help">Toggle between Dark and Light modes.</p>
              <button type="button" className="sb-btn" onClick={toggleTheme}>
                {theme === "dark" ? <Sun size={14} /> : <Moon size={14} />}
                Switch to {theme === "dark" ? "Light" : "Dark"} mode
              </button>
            </div>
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
