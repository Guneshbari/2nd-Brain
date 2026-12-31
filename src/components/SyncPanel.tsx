import React, { useCallback, useEffect, useMemo, useState } from "react";
import { AlertTriangle, CheckCircle2, RefreshCw } from "lucide-react";
import { ipc } from "../api/ipc";
import { useAppState } from "../state/appStore";

export interface ChangeRecord {
  seq: number;
  changeId: string;
  entityType: string;
  entityId: string;
  operation: string;
  relPath: string | null;
  projectId: string | null;
  prevRev: string | null;
  newRev: string | null;
  actor: string;
  transport: string;
  agentId: string | null;
  sessionId: string;
  tsMs: number;
  sourceRef: string | null;
  summary: string | null;
}

export interface ConflictRecord {
  conflictId: string;
  entityType: string;
  entityId: string;
  relPath: string | null;
  projectId: string | null;
  agentId: string | null;
  sessionId: string;
  transport: string;
  expectedRev: string;
  actualRev: string;
  category: string;
  detectedMs: number;
  status: string;
  resolvedBy: string | null;
  resolvedMs: number | null;
  resolutionStrategy: string | null;
  relatedChangeSeq: number | null;
  detail: string | null;
}

export interface AgentContributionSummary {
  actor: string;
  transport: string;
  agentId: string | null;
  changeCount: number;
  lastTsMs: number;
  lastSeq: number;
}

export interface SyncStatusResponse {
  syncVersion: number;
  vaultId: string;
  highWatermark: number;
  latestSeq: number;
  accessibleChanges: number;
  unresolvedConflicts: number;
  agentContributions: AgentContributionSummary[];
  modelExecution: boolean;
}

interface ChangesResponse {
  syncVersion: number;
  vaultId: string;
  nextCursor: string;
  hasMore: boolean;
  returnedCount: number;
  highWatermark: number;
  truncated: boolean;
  omittedCount: number;
  changes: ChangeRecord[];
}

export const SyncPanel: React.FC = () => {
  const { vault } = useAppState();
  const epoch = vault?.epoch ?? null;

  const [status, setStatus] = useState<SyncStatusResponse | null>(null);
  const [changes, setChanges] = useState<ChangeRecord[]>([]);
  const [conflicts, setConflicts] = useState<ConflictRecord[]>([]);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [transportFilter, setTransportFilter] = useState<string>("all");
  const [pendingResolve, setPendingResolve] = useState<{
    conflict: ConflictRecord;
    strategy: "accept_canonical" | "dismissed";
  } | null>(null);

  const loadAll = useCallback(async () => {
    if (!vault) return;
    setLoading(true);
    setError(null);
    try {
      const [stRes, chRes, cnfRes] = await Promise.all([
        ipc.syncGetStatus(epoch),
        ipc.syncGetChanges("0", { limit: 50 }, epoch),
        ipc.syncListConflicts("all", 50, epoch),
      ]);
      setStatus(stRes as SyncStatusResponse);
      const parsedCh = chRes as ChangesResponse;
      setChanges(Array.isArray(parsedCh?.changes) ? parsedCh.changes : []);
      setConflicts(Array.isArray(cnfRes) ? (cnfRes as ConflictRecord[]) : []);
    } catch (err) {
      setError(`Failed to load synchronization state: ${String(err)}`);
    } finally {
      setLoading(false);
    }
  }, [vault, epoch]);

  useEffect(() => {
    void loadAll();
  }, [loadAll]);

  const handleResolve = async (conflict: ConflictRecord, strategy: "accept_canonical" | "dismissed") => {
    if (busy) return;
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await ipc.syncResolveConflict(conflict.conflictId, strategy, conflict.actualRev, epoch);
      setPendingResolve(null);
      setNotice(`Conflict ${conflict.conflictId} marked as ${strategy === "dismissed" ? "dismissed" : "resolved"}.`);
      await loadAll();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const filteredChanges = useMemo(() => {
    return changes
      .slice()
      .sort((a, b) => b.seq - a.seq)
      .filter((c) => transportFilter === "all" || c.transport === transportFilter);
  }, [changes, transportFilter]);

  const unresolved = conflicts.filter((c) => c.status === "unresolved");

  return (
    <section className="sb-dash-section" aria-label="Universal Synchronization">
      <div className="sb-dash-section-head">
        <div>
          <h3 style={{ margin: 0 }}>Synchronization &amp; Conflict Center</h3>
          <p className="sb-settings-help" style={{ margin: 0 }}>
            Append-only change ledger with monotonic cursors across desktop, MCP stdio, MCP HTTP,
            REST, and CLI.
          </p>
        </div>
        <button type="button" className="sb-btn" disabled={loading} onClick={() => void loadAll()}>
          <RefreshCw size={14} className={loading ? "sb-spin" : undefined} />
          Sync refresh
        </button>
      </div>

      {error && <div className="sb-error-banner">{error}</div>}
      {notice && <div className="sb-success-banner">{notice}</div>}

      <div className="sb-dash-kpis">
        <div className="sb-dash-kpi-card" style={{ borderTop: "3px solid var(--sb-accent)" }}>
          <span className="sb-section-label">High-Watermark</span>
          <strong style={{ fontSize: 24 }}>{status ? status.highWatermark : "—"}</strong>
        </div>
        <div className="sb-dash-kpi-card" style={{ borderTop: "3px solid var(--sb-folder-2)" }}>
          <span className="sb-section-label">Changes Logged</span>
          <strong style={{ fontSize: 24 }}>{status ? status.accessibleChanges : "—"}</strong>
        </div>
        <div className="sb-dash-kpi-card" style={{ borderTop: "3px solid var(--sb-danger)" }}>
          <span className="sb-section-label">Unresolved Conflicts</span>
          <strong style={{ fontSize: 24 }}>{status ? status.unresolvedConflicts : "—"}</strong>
        </div>
        <div className="sb-dash-kpi-card" style={{ borderTop: "3px solid var(--sb-folder-4)" }}>
          <span className="sb-section-label">Contributing Agents</span>
          <strong style={{ fontSize: 24 }}>{status ? status.agentContributions.length : "—"}</strong>
        </div>
      </div>

      <div>
        <span className="sb-section-label">Conflicts ({unresolved.length} unresolved)</span>
        {unresolved.length === 0 ? (
          <p className="sb-settings-help" style={{ margin: "6px 0 0" }}>
            <CheckCircle2 size={13} style={{ verticalAlign: "middle", marginRight: 4 }} />
            No unresolved synchronization conflicts.
          </p>
        ) : (
          <div className="sb-settings-list" style={{ marginTop: 6 }}>
            {unresolved.map((c) => {
              const isConfirming = pendingResolve?.conflict.conflictId === c.conflictId;
              return (
                <div key={c.conflictId} className="sb-update-card" style={{ gap: 8 }}>
                  <div className="sb-update-card-head">
                    <AlertTriangle size={14} style={{ color: "var(--sb-danger)" }} />
                    <span className="sb-dash-usecase-pill">{c.category}</span>
                    <span className="sb-dash-usecase-pill">{c.transport}</span>
                    <strong>{c.relPath || c.entityId}</strong>
                  </div>
                  <div className="sb-mono-path">
                    expected: {c.expectedRev} · actual: {c.actualRev} · detected{" "}
                    {new Date(c.detectedMs).toLocaleString()}
                  </div>
                  <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                    {isConfirming ? (
                      <>
                        <button
                          type="button"
                          className="sb-btn sb-btn-primary"
                          disabled={busy}
                          onClick={() => void handleResolve(c, pendingResolve.strategy)}
                        >
                          Confirm {pendingResolve.strategy}
                        </button>
                        <button
                          type="button"
                          className="sb-btn"
                          onClick={() => setPendingResolve(null)}
                        >
                          Cancel
                        </button>
                      </>
                    ) : (
                      <>
                        <button
                          type="button"
                          className="sb-btn"
                          onClick={() => setPendingResolve({ conflict: c, strategy: "accept_canonical" })}
                        >
                          Accept canonical
                        </button>
                        <button
                          type="button"
                          className="sb-btn"
                          onClick={() => setPendingResolve({ conflict: c, strategy: "dismissed" })}
                        >
                          Dismiss
                        </button>
                      </>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>

      <div>
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
          <span className="sb-section-label">Incremental Change Ledger ({filteredChanges.length})</span>
          <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
            {(["all", "desktop", "mcp", "rest", "cli", "unknown"] as const).map((t) => (
              <button
                key={t}
                type="button"
                className={`sb-btn${transportFilter === t ? " sb-btn-primary" : ""}`}
                style={{ height: 26, padding: "0 10px", fontSize: 12, borderRadius: 999 }}
                onClick={() => setTransportFilter(t)}
              >
                {t}
              </button>
            ))}
          </div>
        </div>
        {filteredChanges.length === 0 ? (
          <p className="sb-settings-help" style={{ margin: "6px 0 0" }}>
            No recorded changes matching this filter.
          </p>
        ) : (
          <div className="sb-settings-list" style={{ marginTop: 6 }}>
            {filteredChanges.slice(0, 20).map((ch) => (
              <div key={ch.changeId} className="sb-settings-row">
                <div style={{ minWidth: 0 }}>
                  <div style={{ display: "flex", gap: 6, alignItems: "center", flexWrap: "wrap" }}>
                    <span className="sb-dash-usecase-pill">#{ch.seq}</span>
                    <span className="sb-dash-usecase-pill">{ch.transport}</span>
                    <span className="sb-dash-usecase-pill">
                      {ch.entityType}:{ch.operation}
                    </span>
                    <strong>{ch.summary || ch.relPath || ch.entityId}</strong>
                  </div>
                  <div className="sb-mono-path">
                    {ch.actor} · {new Date(ch.tsMs).toLocaleString()}
                    {ch.newRev ? ` · rev ${ch.newRev.slice(0, 12)}` : ""}
                  </div>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    </section>
  );
};
