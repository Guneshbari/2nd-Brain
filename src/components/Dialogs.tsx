import React, { useEffect, useState } from "react";
import { Moon, Sun, X } from "lucide-react";
import { ipc } from "../api/ipc";
import { useAppState } from "../state/appStore";

interface DialogFrameProps {
  title: string;
  onClose: () => void;
  children: React.ReactNode;
}

const DialogFrame: React.FC<DialogFrameProps> = ({ title, onClose, children }) => {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  return (
    <div className="sb-backdrop" onClick={onClose} role="dialog" aria-modal="true" aria-label={title}>
      <div className="sb-dialog" onClick={(e) => e.stopPropagation()}>
        <div className="sb-dialog-header">
          <h3 className="sb-dialog-title">{title}</h3>
          <button type="button" className="sb-icon-btn sb-icon-btn-sm" onClick={onClose} aria-label="Close">
            <X size={15} />
          </button>
        </div>
        <div className="sb-dialog-body">{children}</div>
      </div>
    </div>
  );
};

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
      {status && (
        <div style={{ fontSize: 12.5, color: "var(--sb-muted)" }}>{status}</div>
      )}
    </DialogFrame>
  );
};

export const AccountSettingsDialog: React.FC = () => {
  const { showAccountSettings, setShowAccountSettings, serverUrl, setServerUrl, theme, toggleTheme } =
    useAppState();
  const [draftUrl, setDraftUrl] = useState(serverUrl);
  const [saved, setSaved] = useState(false);

  useEffect(() => {
    setDraftUrl(serverUrl);
    setSaved(false);
  }, [serverUrl, showAccountSettings]);

  if (!showAccountSettings) return null;

  return (
    <DialogFrame title="Account & App Settings" onClose={() => setShowAccountSettings(false)}>
      <div>
        <span className="sb-field-label">Appearance</span>
        <button type="button" className="sb-btn" onClick={toggleTheme}>
          {theme === "dark" ? <Sun size={14} /> : <Moon size={14} />}
          Switch to {theme === "dark" ? "Light" : "Dark"} mode
        </button>
      </div>

      <div>
        <label className="sb-field-label" htmlFor="sb-server-url-input">
          Remote Server URL (Optional)
        </label>
        <div style={{ display: "flex", gap: 8 }}>
          <input
            id="sb-server-url-input"
            className="sb-input"
            placeholder="Local-only (leave empty)"
            value={draftUrl}
            onChange={(e) => {
              setDraftUrl(e.target.value);
              setSaved(false);
            }}
          />
          <button
            type="button"
            className="sb-btn sb-btn-primary"
            onClick={() => {
              setServerUrl(draftUrl);
              setSaved(true);
            }}
          >
            {saved ? "Saved" : "Save"}
          </button>
        </div>
      </div>
    </DialogFrame>
  );
};

export const VaultSettingsDialog: React.FC = () => {
  const { showVaultSettings, setShowVaultSettings, vault } = useAppState();
  if (!showVaultSettings) return null;

  return (
    <DialogFrame title="Vault Settings" onClose={() => setShowVaultSettings(false)}>
      <div>
        <span className="sb-field-label">Vault Location</span>
        <div
          style={{
            padding: "9px 11px",
            borderRadius: "var(--sb-r-md)",
            border: "1px solid var(--sb-border)",
            background: "var(--sb-sidebar)",
            fontFamily: "var(--sb-font-mono)",
            fontSize: 12,
            color: "var(--sb-text-dim)",
            wordBreak: "break-all",
          }}
        >
          {vault?.path || "None"}
        </div>
      </div>
      <div>
        <span className="sb-field-label">Session Epoch</span>
        <div style={{ fontSize: 13.5, color: "var(--sb-text)", fontVariantNumeric: "tabular-nums" }}>
          {vault?.epoch ?? 0}
        </div>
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
        <div
          style={{
            padding: "9px 11px",
            borderRadius: "var(--sb-r-md)",
            border: "1px solid var(--sb-border)",
            background: "var(--sb-sidebar)",
            fontFamily: "var(--sb-font-mono)",
            fontSize: 12,
            color: "var(--sb-text-dim)",
            wordBreak: "break-all",
          }}
        >
          {target}
        </div>
      </div>
      <div style={{ display: "flex", justifyContent: "flex-end" }}>
        <button type="button" className="sb-btn sb-btn-primary" onClick={handleCopy}>
          {copied ? "Copied path" : "Copy path"}
        </button>
      </div>
    </DialogFrame>
  );
};
