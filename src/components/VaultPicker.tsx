import React, { useState } from "react";
import { FolderOpen, Plus } from "lucide-react";
import { useAppState } from "../state/appStore";
import { ipc } from "../api/ipc";

export const VaultPicker: React.FC = () => {
  const { recentVaults, openVaultByPath, pickAndOpenVault } = useAppState();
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
    <div className="app-shell" style={{ display: "flex", alignItems: "center", justifyContent: "center", minHeight: "100vh", padding: 32 }}>
      <div className="auth-dialog" style={{ maxWidth: 520, width: "100%" }}>
        <div style={{ display: "flex", alignItems: "center", gap: 12, marginBottom: 16 }}>
          <img src="/brand/2nd-brain-mark.svg" alt="2nd Brain" width={36} height={36} />
          <div>
            <h1 style={{ margin: 0, fontSize: 20 }}>2nd Brain</h1>
            <p style={{ margin: 0, opacity: 0.7, fontSize: 13 }}>Open an existing vault or create a new one</p>
          </div>
        </div>

        <button className="btn-primary" type="button" onClick={pickAndOpenVault} style={{ width: "100%", display: "flex", alignItems: "center", justifyContent: "center", gap: 8, marginBottom: 16 }}>
          <FolderOpen size={16} />
          Open Vault Folder
        </button>

        <form onSubmit={handleCreate} className="auth-form" style={{ marginBottom: 16 }}>
          <div style={{ display: "flex", gap: 8 }}>
            <input
              type="text"
              placeholder="New vault name..."
              value={newVaultName}
              onChange={(e) => setNewVaultName(e.target.value)}
              style={{ flex: 1, padding: "8px 10px" }}
            />
            <button type="submit" className="btn-primary" style={{ display: "flex", alignItems: "center", gap: 4 }}>
              <Plus size={16} /> Create
            </button>
          </div>
        </form>

        {error && <div className="auth-error">{error}</div>}

        {recentVaults.length > 0 && (
          <div>
            <h3 style={{ fontSize: 12, textTransform: "uppercase", opacity: 0.65, marginBottom: 8 }}>Recent Vaults</h3>
            <ul style={{ listStyle: "none", padding: 0, margin: 0, display: "flex", flexDirection: "column", gap: 6 }}>
              {recentVaults.map((v) => (
                <li key={v.path}>
                  <button
                    type="button"
                    onClick={() => openVaultByPath(v.path)}
                    style={{ width: "100%", textAlign: "left", padding: "8px 10px", cursor: "pointer" }}
                  >
                    <strong>{v.name || v.path.split("/").pop()}</strong>
                    <div style={{ fontSize: 12, opacity: 0.7 }}>{v.path}</div>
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
