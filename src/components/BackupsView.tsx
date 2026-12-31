import React, { useCallback, useEffect, useState } from "react";
import { Archive, CheckCircle2, RefreshCw, ShieldAlert, ShieldCheck } from "lucide-react";
import { ipc } from "../api/ipc";
import { useAppState } from "../state/appStore";

interface ForeignKeyViolation {
  table: string;
  rowid: number;
  parent: string;
  fkid: number;
}

interface IntegrityReport {
  status: string;
  integrityMessages: string[];
  foreignKeyViolations: ForeignKeyViolation[];
  schemaVersion: number;
  checkedMs: number;
  error: string | null;
}

interface BackupSummary {
  filename: string;
  archivePath: string;
  sizeBytes: number;
  createdMs: number;
  vaultId: string;
  vaultName: string;
  formatVersion: number;
  schemaVersion: number;
  integrityStatus: string;
  fileCount: number;
}

interface BackupVerificationReport {
  valid: boolean;
  archivePath: string;
  formatVersion: number | null;
  vaultId: string | null;
  vaultName: string | null;
  schemaVersion: number | null;
  fileCount: number;
  dbIntegrity: IntegrityReport | null;
  errors: string[];
}

function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KiB`;
  return `${(n / (1024 * 1024)).toFixed(2)} MiB`;
}

export const BackupsView: React.FC = () => {
  const { vault } = useAppState();
  const epoch = vault?.epoch ?? null;

  const [integrity, setIntegrity] = useState<IntegrityReport | null>(null);
  const [backups, setBackups] = useState<BackupSummary[]>([]);
  const [verifications, setVerifications] = useState<Record<string, BackupVerificationReport>>({});
  const [busy, setBusy] = useState(false);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const [restoreTargetFile, setRestoreTargetFile] = useState<string | null>(null);
  const [restoreDest, setRestoreDest] = useState("");
  const [restoreApproved, setRestoreApproved] = useState(false);

  const loadBackups = useCallback(async () => {
    if (!vault) return;
    try {
      const list = (await ipc.backupList(epoch)) as BackupSummary[];
      setBackups(Array.isArray(list) ? list : []);
    } catch (err) {
      setError(`Failed to list backups: ${String(err)}`);
    }
  }, [vault, epoch]);

  useEffect(() => {
    void loadBackups();
  }, [loadBackups]);

  const handleRunIntegrity = async () => {
    if (busy) return;
    setBusy(true);
    setError(null);
    setStatusMsg(null);
    try {
      const rep = (await ipc.dbVerifyIntegrity(epoch)) as IntegrityReport;
      setIntegrity(rep);
      setStatusMsg(
        rep.status === "healthy"
          ? `Database integrity healthy (schema v${rep.schemaVersion}).`
          : `Database integrity check reported: ${rep.status}.`
      );
    } catch (err) {
      setError(`Integrity check failed: ${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleCreateBackup = async () => {
    if (busy) return;
    setBusy(true);
    setError(null);
    setStatusMsg(null);
    try {
      const sum = (await ipc.backupCreate(epoch)) as BackupSummary;
      setStatusMsg(`Backup created: ${sum.filename} (${sum.fileCount} files, ${formatBytes(sum.sizeBytes)}).`);
      await loadBackups();
    } catch (err) {
      setError(`Backup creation failed: ${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleVerify = async (filename: string) => {
    if (busy) return;
    setBusy(true);
    setError(null);
    setStatusMsg(null);
    try {
      const rep = (await ipc.backupVerify(filename, epoch)) as BackupVerificationReport;
      setVerifications((prev) => ({ ...prev, [filename]: rep }));
      setStatusMsg(
        rep.valid
          ? `Verified ${filename}: all checksums and SQLite integrity checks passed.`
          : `Verification failed for ${filename}: ${rep.errors.join("; ")}`
      );
    } catch (err) {
      setError(`Verification error for ${filename}: ${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleRestore = async (e: React.FormEvent) => {
    e.preventDefault();
    if (busy || !restoreTargetFile) return;
    if (!restoreDest.trim()) {
      setError("Please specify a destination directory.");
      return;
    }
    if (!restoreApproved) {
      setError("Please confirm you understand restoring may replace existing files.");
      return;
    }
    setBusy(true);
    setError(null);
    setStatusMsg(null);
    try {
      const res = (await ipc.backupRestore(
        restoreTargetFile,
        restoreDest.trim(),
        restoreApproved,
        epoch
      )) as { targetDir: string; restoredFiles: number };
      setStatusMsg(`Restored ${res.restoredFiles} files to ${res.targetDir}.`);
      setRestoreTargetFile(null);
      setRestoreDest("");
      setRestoreApproved(false);
      await loadBackups();
    } catch (err) {
      setError(`Restore failed: ${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="sb-page">
      <div className="sb-page-head">
        <div>
          <h2 className="sb-page-title">
            <Archive size={20} /> Backups &amp; Integrity
          </h2>
          <p className="sb-page-subtitle">
            WAL-safe SQLite snapshots, SHA-256 manifest verification, and safe staged restoration for{" "}
            <strong>{vault?.name ?? "this vault"}</strong>.
          </p>
        </div>
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          <button type="button" className="sb-btn" disabled={busy} onClick={() => void handleRunIntegrity()}>
            <ShieldCheck size={15} /> Run Integrity Check
          </button>
          <button type="button" className="sb-btn sb-btn-primary" disabled={busy} onClick={() => void handleCreateBackup()}>
            <Archive size={15} /> Create Backup
          </button>
          <button type="button" className="sb-btn" disabled={busy} onClick={() => void loadBackups()}>
            <RefreshCw size={15} /> Refresh
          </button>
        </div>
      </div>

      {error && (
        <div className="sb-error-banner" role="alert">
          {error}
        </div>
      )}
      {statusMsg && <div className="sb-notice-banner">{statusMsg}</div>}

      <section className="sb-dash-section" aria-label="Database integrity">
        <div className="sb-dash-section-head">
          <h3 style={{ margin: 0 }}>Database Integrity</h3>
        </div>
        {!integrity ? (
          <p className="sb-settings-help" style={{ margin: 0 }}>
            Click <strong>Run Integrity Check</strong> to execute read-only{" "}
            <code>PRAGMA integrity_check</code> and <code>PRAGMA foreign_key_check</code>.
          </p>
        ) : (
          <div className="sb-update-card">
            <div className="sb-update-card-head">
              {integrity.status === "healthy" ? (
                <CheckCircle2 size={16} style={{ color: "var(--sb-folder-2)" }} />
              ) : (
                <ShieldAlert size={16} style={{ color: "var(--sb-danger)" }} />
              )}
              <strong>Status: {integrity.status}</strong>
              <span className="sb-dash-usecase-pill">schema v{integrity.schemaVersion}</span>
              <span className="sb-mono-path">{new Date(integrity.checkedMs).toLocaleString()}</span>
            </div>
            {integrity.error && <p className="sb-error-banner">{integrity.error}</p>}
            {integrity.foreignKeyViolations.length > 0 && (
              <ul>
                {integrity.foreignKeyViolations.map((v, i) => (
                  <li key={i}>
                    FK violation in <code>{v.table}</code> row {v.rowid} → <code>{v.parent}</code>
                  </li>
                ))}
              </ul>
            )}
          </div>
        )}
      </section>

      <section className="sb-dash-section" aria-label="Backup archives">
        <div className="sb-dash-section-head">
          <h3 style={{ margin: 0 }}>Backup Archives ({backups.length})</h3>
        </div>
        {backups.length === 0 ? (
          <p className="sb-settings-help" style={{ margin: 0 }}>
            No backups created yet for this vault.
          </p>
        ) : (
          <div className="sb-settings-list">
            {backups.map((b) => {
              const ver = verifications[b.filename];
              return (
                <div key={b.filename} className="sb-update-card">
                  <div className="sb-update-card-head">
                    <Archive size={14} />
                    <strong>{b.filename}</strong>
                    <span className="sb-dash-usecase-pill">v{b.formatVersion}</span>
                    <span className="sb-mono-path">
                      {formatBytes(b.sizeBytes)} · {b.fileCount} files ·{" "}
                      {b.createdMs ? new Date(b.createdMs).toLocaleString() : "unknown date"}
                    </span>
                    <div style={{ marginLeft: "auto", display: "flex", gap: 6 }}>
                      <button
                        type="button"
                        className="sb-btn"
                        disabled={busy}
                        onClick={() => void handleVerify(b.filename)}
                      >
                        Verify
                      </button>
                      <button
                        type="button"
                        className="sb-btn"
                        disabled={busy}
                        onClick={() => {
                          setRestoreTargetFile(b.filename);
                          setRestoreApproved(false);
                          setError(null);
                        }}
                      >
                        Restore…
                      </button>
                    </div>
                  </div>
                  <div className="sb-mono-path">
                    Vault ID: {b.vaultId} · DB schema v{b.schemaVersion} · snapshot: {b.integrityStatus}
                  </div>
                  {ver && (
                    <div className={ver.valid ? "sb-notice-banner" : "sb-error-banner"} style={{ marginTop: 6 }}>
                      {ver.valid
                        ? "Verified: manifest, SHA-256 checksums, and SQLite integrity OK."
                        : `Verification failed: ${ver.errors.join("; ")}`}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </section>

      {restoreTargetFile && (
        <section className="sb-dash-section" aria-label="Restore backup">
          <div className="sb-dash-section-head">
            <h3 style={{ margin: 0 }}>Restore Backup: {restoreTargetFile}</h3>
          </div>
          <form className="sb-settings-stack" onSubmit={(e) => void handleRestore(e)}>
            <p className="sb-settings-help" style={{ margin: 0 }}>
              The archive will be fully verified before extraction into a staging directory. Existing
              non-empty directories are never overwritten without explicit confirmation.
            </p>
            <input
              className="sb-input"
              aria-label="Restore destination directory"
              placeholder="/path/to/new-or-approved-vault-directory"
              value={restoreDest}
              onChange={(e) => setRestoreDest(e.target.value)}
            />
            <label style={{ display: "flex", gap: 8, alignItems: "center" }}>
              <input
                type="checkbox"
                checked={restoreApproved}
                onChange={(e) => setRestoreApproved(e.target.checked)}
              />
              <span>I understand restoring into an existing directory replaces its contents.</span>
            </label>
            <div style={{ display: "flex", gap: 8 }}>
              <button type="submit" className="sb-btn sb-btn-primary" disabled={busy}>
                Confirm Restore
              </button>
              <button
                type="button"
                className="sb-btn"
                onClick={() => {
                  setRestoreTargetFile(null);
                  setRestoreDest("");
                  setRestoreApproved(false);
                }}
              >
                Cancel
              </button>
            </div>
          </form>
        </section>
      )}
    </div>
  );
};
