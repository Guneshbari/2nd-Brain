import React, { useState } from "react";
import { FolderOpen, Moon, Plus, Sun } from "lucide-react";
import { useAppState } from "../state/appStore";
import { ipc } from "../api/ipc";

export const VaultPicker: React.FC = () => {
  const { recentVaults, openVaultByPath, pickAndOpenVault, theme, toggleTheme } = useAppState();
  const [newVaultName, setNewVaultName] = useState("");
  const [error, setError] = useState<string | null>(null);

  const handleCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newVaultName.trim()) return;
    try {
      setError(null);
      const root = (await ipc.getVaultsRoot()) || (await ipc.pickVaultsRoot());
      if (!root) return;
      const created = await ipc.createVault(root, newVaultName.trim());
      await openVaultByPath(created.path);
    } catch (err) {
      setError(String(err));
    }
  };

  return (
    <div className="sb-picker-screen">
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

      <div className="sb-picker-panel">
        <div className="sb-picker-brand">
          <img
            src="/brand/2nd-brain-mark.svg"
            alt="2nd Brain"
            width={44}
            height={44}
            style={{ borderRadius: 11, border: "1px solid var(--sb-border-strong)", flexShrink: 0 }}
          />
          <div>
            <h1 className="sb-picker-title">2nd Brain</h1>
            <p className="sb-picker-subtitle">Open a local vault or create a new workspace</p>
          </div>
        </div>

        <button
          className="sb-btn sb-btn-primary"
          type="button"
          onClick={() => void pickAndOpenVault()}
          style={{ width: "100%", height: 38, marginBottom: 14 }}
        >
          <FolderOpen size={15} />
          Open Vault Folder
        </button>

        <form onSubmit={(e) => void handleCreate(e)} style={{ marginBottom: 8 }}>
          <div className="sb-picker-create-row">
            <input
              type="text"
              className="sb-input"
              placeholder="New vault name..."
              value={newVaultName}
              onChange={(e) => setNewVaultName(e.target.value)}
            />
            <button type="submit" className="sb-btn" style={{ height: 34, flexShrink: 0 }}>
              <Plus size={14} /> Create
            </button>
          </div>
        </form>

        {error && <div className="sb-error-banner">{error}</div>}

        {recentVaults.length > 0 && (
          <div style={{ marginTop: 22 }}>
            <div className="sb-section-label" style={{ marginBottom: 8 }}>
              Recent Vaults
            </div>
            <ul className="sb-recent-list">
              {recentVaults.map((v) => (
                <li key={v.path}>
                  <button
                    type="button"
                    className="sb-recent-item"
                    onClick={() => void openVaultByPath(v.path)}
                  >
                    <strong style={{ fontSize: 13.5, fontWeight: 600, color: "var(--sb-text)" }}>
                      {v.name || v.path.split("/").pop()}
                    </strong>
                    <span
                      style={{
                        fontSize: 11.5,
                        color: "var(--sb-muted)",
                        overflow: "hidden",
                        textOverflow: "ellipsis",
                        whiteSpace: "nowrap",
                      }}
                    >
                      {v.path}
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          </div>
        )}
      </div>
    </div>
  );
};
