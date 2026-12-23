import React, { useState } from "react";
import { X } from "lucide-react";
import { ipc } from "../api/ipc";
import { useAppState } from "../state/appStore";

export const AuthDialog: React.FC = () => {
  const { showAuthDialog, setShowAuthDialog } = useAppState();
  const [status, setStatus] = useState<string | null>(null);

  if (!showAuthDialog) return null;

  const handleGoogleOauth = async () => {
    try {
      setStatus("Listening on loopback for OAuth callback...");
      await ipc.googleOauthListen();
      await ipc.googleOauthAwait();
      setStatus("Sign-in complete.");
    } catch (err) {
      setStatus(String(err));
    }
  };

  return (
    <div style={{ position: "fixed", inset: 0, background: "rgba(0,0,0,0.45)", display: "flex", alignItems: "center", justifyContent: "center", zIndex: 50 }}>
      <div className="auth-dialog" style={{ maxWidth: 420, width: "100%", padding: 24 }}>
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 12 }}>
          <h3 style={{ margin: 0 }}>Sign In</h3>
          <button type="button" onClick={() => setShowAuthDialog(false)}><X size={16} /></button>
        </div>
        <button type="button" className="btn-primary" onClick={handleGoogleOauth} style={{ width: "100%" }}>
          Continue with Google (Loopback OAuth)
        </button>
        {status && <p className="auth-hint" style={{ marginTop: 12 }}>{status}</p>}
      </div>
    </div>
  );
};

export const AccountSettingsDialog: React.FC = () => {
  const { showAccountSettings, setShowAccountSettings, serverUrl, setServerUrl, theme, toggleTheme } = useAppState();
  const [draftUrl, setDraftUrl] = useState(serverUrl);

  if (!showAccountSettings) return null;

  return (
    <div style={{ position: "fixed", inset: 0, background: "rgba(0,0,0,0.45)", display: "flex", alignItems: "center", justifyContent: "center", zIndex: 50 }}>
      <div className="auth-dialog" style={{ maxWidth: 480, width: "100%", padding: 24 }}>
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 12 }}>
          <h3 style={{ margin: 0 }}>Account &amp; App Settings</h3>
          <button type="button" onClick={() => setShowAccountSettings(false)}><X size={16} /></button>
        </div>
        <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          <label>
            <div style={{ fontSize: 12, marginBottom: 4 }}>Theme ({theme})</div>
            <button type="button" onClick={toggleTheme}>Toggle Light / Dark</button>
          </label>
          <label>
            <div style={{ fontSize: 12, marginBottom: 4 }}>Server URL</div>
            <div style={{ display: "flex", gap: 8 }}>
              <input value={draftUrl} onChange={(e) => setDraftUrl(e.target.value)} style={{ flex: 1, padding: "6px 8px" }} />
              <button type="button" className="btn-primary" onClick={() => setServerUrl(draftUrl)}>Save</button>
            </div>
          </label>
        </div>
      </div>
    </div>
  );
};

export const VaultSettingsDialog: React.FC = () => {
  const { showVaultSettings, setShowVaultSettings, vault } = useAppState();
  if (!showVaultSettings) return null;

  return (
    <div style={{ position: "fixed", inset: 0, background: "rgba(0,0,0,0.45)", display: "flex", alignItems: "center", justifyContent: "center", zIndex: 50 }}>
      <div className="auth-dialog" style={{ maxWidth: 480, width: "100%", padding: 24 }}>
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 12 }}>
          <h3 style={{ margin: 0 }}>Vault Settings</h3>
          <button type="button" onClick={() => setShowVaultSettings(false)}><X size={16} /></button>
        </div>
        <p style={{ fontSize: 13 }}>Path: {vault?.path || "None"}</p>
        <p style={{ fontSize: 13, opacity: 0.7 }}>Epoch: {vault?.epoch ?? 0}</p>
      </div>
    </div>
  );
};

export const ShareDialog: React.FC = () => {
  const { showShareDialog, setShowShareDialog, activeFile } = useAppState();
  if (!showShareDialog) return null;

  return (
    <div style={{ position: "fixed", inset: 0, background: "rgba(0,0,0,0.45)", display: "flex", alignItems: "center", justifyContent: "center", zIndex: 50 }}>
      <div className="auth-dialog" style={{ maxWidth: 420, width: "100%", padding: 24 }}>
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 12 }}>
          <h3 style={{ margin: 0 }}>Share</h3>
          <button type="button" onClick={() => setShowShareDialog(false)}><X size={16} /></button>
        </div>
        <p style={{ fontSize: 13 }}>Document: {activeFile?.path || "Current Vault"}</p>
      </div>
    </div>
  );
};
