import React, { useEffect, useState } from "react";
import { FolderOpen, Moon, Plus, Sun, Users, X } from "lucide-react";
import { useAppState } from "../state/appStore";
import { ipc } from "../api/ipc";
import { ensureVaultIcon } from "../lib/vaultIcons";
import { VaultIconBadge } from "./VaultIconBadge";

function shortenPath(fullPath: string): string {
  return fullPath.replace(/^\/home\/[^/]+/, "~");
}

export const VaultPicker: React.FC = () => {
  const {
    recentVaults,
    openVaultByPath,
    pickAndOpenVault,
    removeRecentVault,
    theme,
    toggleTheme,
    setShowAuthDialog,
  } = useAppState();
  const [mode, setMode] = useState<"idle" | "create" | "path">("idle");
  const [newVaultName, setNewVaultName] = useState("");
  const [vaultsRoot, setVaultsRoot] = useState<string>("");
  const [creating, setCreating] = useState(false);
  const [manualPath, setManualPath] = useState("");
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    void ipc
      .getVaultsRoot()
      .then((r) => {
        if (r) setVaultsRoot(r);
      })
      .catch(() => {});
  }, []);

  const handleCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = newVaultName.trim();
    if (!trimmed || creating) return;
    setCreating(true);
    try {
      setError(null);
      const root = vaultsRoot || (await ipc.getVaultsRoot()) || (await ipc.pickVaultsRoot());
      if (!root) return;
      const created = await ipc.createVault(root, trimmed);
      ensureVaultIcon(
        created.path,
        recentVaults.map((v) => v.path)
      );
      await openVaultByPath(created.path);
    } catch (err) {
      setError(String(err));
    } finally {
      setCreating(false);
    }
  };

  const handleOpenByPath = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!manualPath.trim()) return;
    try {
      setError(null);
      await openVaultByPath(manualPath.trim());
    } catch (err) {
      setError(String(err));
    }
  };

  return (
    <div className="sb-home-screen">
      <div className="sb-home-bands" aria-hidden="true" />
      <div className="sb-home-glow" aria-hidden="true" />

      <button
        type="button"
        className="sb-btn sb-picker-theme-btn"
        onClick={toggleTheme}
        aria-label={`Switch to ${theme === "dark" ? "light" : "dark"} mode`}
        title={`Switch to ${theme === "dark" ? "light" : "dark"} mode`}
      >
        {theme === "dark" ? <Sun size={14} /> : <Moon size={14} />}
        <span>{theme === "dark" ? "Light" : "Dark"}</span>
      </button>

      <main className="sb-home-stage">
        <div className="sb-home-logo-wrap">
          <img
            src="/brand/2nd-brain-mark.svg"
            alt="2nd Brain"
            width={62}
            height={62}
            className="sb-home-logo"
          />
        </div>

        <h1 className="sb-home-headline">
          <span>2nd Brain</span>
        </h1>
        <p className="sb-home-tagline">A shared brain for your notes and agents.</p>

        <div className="sb-home-actions">
          <button
            type="button"
            className="sb-home-pill is-primary"
            onClick={() => {
              setError(null);
              setMode((m) => (m === "create" ? "idle" : "create"));
            }}
          >
            <Plus size={15} />
            New vault
          </button>
          <button
            type="button"
            className="sb-home-pill"
            onClick={() => {
              setError(null);
              void pickAndOpenVault();
            }}
          >
            <FolderOpen size={15} />
            Open existing
          </button>
          <button
            type="button"
            className="sb-home-pill"
            onClick={() => {
              setError(null);
              setShowAuthDialog(true);
            }}
          >
            <Users size={15} />
            Join a team
          </button>
        </div>

        {mode === "create" && (
          <form className="sb-home-create-card" onSubmit={(e) => void handleCreate(e)}>
            <label htmlFor="sb-new-vault-input" className="sb-field-label" style={{ textAlign: "left" }}>
              Name your vault
            </label>
            <input
              id="sb-new-vault-input"
              type="text"
              className="sb-input"
              placeholder="Untitled Vault"
              value={newVaultName}
              onChange={(e) => setNewVaultName(e.target.value)}
              disabled={creating}
              autoFocus
            />
            <div className="sb-home-create-path">
              in {vaultsRoot ? shortenPath(vaultsRoot) : "~/Documents/2nd Brain Vaults"}
            </div>
            <div className="sb-home-create-actions">
              <button
                type="button"
                className="sb-btn"
                disabled={creating}
                onClick={() => {
                  setMode("idle");
                  setNewVaultName("");
                  setError(null);
                }}
              >
                Cancel
              </button>
              <button
                type="submit"
                className="sb-btn sb-btn-primary"
                disabled={!newVaultName.trim() || creating}
              >
                {creating ? "Creating..." : "Create vault"}
              </button>
            </div>
          </form>
        )}

        {mode === "path" && (
          <form className="sb-home-inline-form" onSubmit={(e) => void handleOpenByPath(e)}>
            <input
              type="text"
              className="sb-input"
              placeholder="/path/to/vault"
              aria-label="Vault folder path"
              value={manualPath}
              onChange={(e) => setManualPath(e.target.value)}
              autoFocus
            />
            <button type="submit" className="sb-btn sb-btn-primary" style={{ height: 34 }}>
              Open
            </button>
          </form>
        )}

        {error && (
          <div className="sb-error-banner" style={{ width: "100%", maxWidth: 460 }}>
            {error}
          </div>
        )}

        {recentVaults.length > 0 && (
          <section className="sb-home-recents" aria-label="Recent vaults">
            <div className="sb-section-label" style={{ marginBottom: 8 }}>
              Recent Vaults
            </div>
            <ul className="sb-recent-list">
              {recentVaults.map((v) => {
                const iconCfg = ensureVaultIcon(
                  v.path,
                  recentVaults.map((r) => r.path).filter((p) => p !== v.path)
                );
                return (
                  <li key={v.path} className="sb-home-recent-wrap">
                    <button
                      type="button"
                      className="sb-home-recent-card"
                      onClick={() => void openVaultByPath(v.path)}
                    >
                      <VaultIconBadge config={iconCfg} size={30} />
                      <div className="sb-home-recent-info">
                        <strong className="sb-home-recent-name">
                          {v.name || v.path.split("/").pop()}
                        </strong>
                        <span className="sb-home-recent-path">{shortenPath(v.path)}</span>
                      </div>
                      <span className="sb-home-badge">Local</span>
                    </button>
                    <button
                      type="button"
                      className="sb-home-recent-remove"
                      aria-label={`Remove ${v.name || v.path} from recent vaults`}
                      title="Remove from recent vaults"
                      onClick={(e) => {
                        e.stopPropagation();
                        void removeRecentVault(v.path);
                      }}
                    >
                      <X size={13} />
                    </button>
                  </li>
                );
              })}
            </ul>
          </section>
        )}

        <footer className="sb-home-footer">
          <p>
            A vault is any folder of <code>.md</code> files.{" "}
            <button
              type="button"
              className="sb-home-link"
              onClick={() => {
                setError(null);
                setMode((m) => (m === "path" ? "idle" : "path"));
              }}
            >
              Open by path
            </button>
          </p>
          <p>
            Have an account?{" "}
            <button
              type="button"
              className="sb-home-link"
              onClick={() => setShowAuthDialog(true)}
            >
              Sign in
            </button>{" "}
            to sync and collaborate.
          </p>
        </footer>
      </main>
    </div>
  );
};
