import React, { useEffect, useState } from "react";
import { Bot, Pause, Play, Plus, Trash2 } from "lucide-react";
import { ipc } from "../api/ipc";
import { recordWorkspaceUpdate } from "../lib/workspaceUpdates";
import { useAppState } from "../state/appStore";

interface OperatorRecord {
  id: string;
  name: string;
  workflow: string;
  objective: string;
  instructions: string;
  prompt: string;
  cadence: string;
  cronExpr?: string | null;
  enabled: boolean;
  permissionMode: string;
  allowedFolders: string[];
  maxReads: number;
  maxWrites: number;
  outputFolder: string;
  nextRunMs: number | null;
  lastRunMs: number | null;
  lastStatus: string | null;
}

interface OperatorRunRecord {
  id: string;
  operatorId: string;
  startedMs: number;
  status: string;
  summary: string | null;
  outputPath: string | null;
  readsUsed: number;
  writesUsed: number;
  error: string | null;
}

export const OperatorsView: React.FC = () => {
  const { vault, refreshTree, selectFile } = useAppState();
  const epoch = vault?.epoch ?? null;

  const [operators, setOperators] = useState<OperatorRecord[]>([]);
  const [runs, setRuns] = useState<OperatorRunRecord[]>([]);
  const [showCreate, setShowCreate] = useState(false);
  const [promptPreview, setPromptPreview] = useState<OperatorRecord | null>(null);
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<{ text: string; ok: boolean } | null>(null);

  const [name, setName] = useState("Daily Knowledge Briefing");
  const [workflow, setWorkflow] = useState("daily_briefing");
  const [objective, setObjective] = useState("Summarize recent notes and open tasks.");
  const [cadence, setCadence] = useState("daily");
  const [cronExpr, setCronExpr] = useState("0 9 * * 1-5");
  const [permissionMode, setPermissionMode] = useState("read_only");
  const [allowedFolder, setAllowedFolder] = useState("Daily");
  const [outputFolder, setOutputFolder] = useState("Daily");

  const loadAll = async () => {
    if (!vault) return;
    try {
      const [ops, rs] = await Promise.all([
        ipc.operatorList(epoch),
        ipc.operatorListRuns(null, 25, epoch),
      ]);
      setOperators(Array.isArray(ops) ? (ops as OperatorRecord[]) : []);
      setRuns(Array.isArray(rs) ? (rs as OperatorRunRecord[]) : []);
    } catch (err) {
      setNotice({ text: `Failed to load operators: ${String(err)}`, ok: false });
    }
  };

  useEffect(() => {
    void loadAll();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [vault?.path]);

  const handleCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!vault || !name.trim()) return;
    try {
      await ipc.operatorCreate(
        {
          name: name.trim(),
          workflow,
          objective: objective.trim(),
          instructions: "",
          cadence,
          cronExpr: cadence === "custom" ? cronExpr.trim() : null,
          enabled: true,
          permissionMode,
          allowedFolders: permissionMode === "read_write_scoped" ? [allowedFolder.trim() || "Daily"] : [],
          maxReads: 50,
          maxWrites: permissionMode === "read_only" ? 0 : 10,
          maxHousekeeping: 10,
          outputFolder: outputFolder.trim() || "Daily",
        },
        epoch
      );
      setShowCreate(false);
      await loadAll();
      setNotice({ text: `Created operator "${name.trim()}".`, ok: true });
    } catch (err) {
      setNotice({ text: String(err), ok: false });
    }
  };

  const handleRunNow = async (op: OperatorRecord) => {
    if (!vault || busy) return;
    setBusy(true);
    setNotice(null);
    try {
      const r = (await ipc.operatorRunNow(op.id, epoch)) as OperatorRunRecord;
      await loadAll();
      if (r.outputPath) {
        await refreshTree();
      }
      recordWorkspaceUpdate(
        {
          kind: r.status === "succeeded" ? "success" : "warning",
          title: `Operator ran: ${op.name}`,
          detail: r.summary || r.error || r.status,
        },
        vault.path
      );
      setNotice({ text: r.summary || r.error || `Finished with status: ${r.status}`, ok: r.status === "succeeded" });
    } catch (err) {
      setNotice({ text: String(err), ok: false });
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="sb-page" style={{ maxWidth: 1120 }}>
      <div className="sb-page-header">
        <div>
          <h2 className="sb-page-title" style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <Bot size={22} style={{ color: "var(--sb-accent)" }} />
            Autonomous Knowledge Operators
          </h2>
          <p className="sb-page-subtitle">
            Deterministic local workflows with least-privilege permissions (read-only by default).
            Schedules tick only while 2nd Brain is open (no OS daemon). Prompt previews provide
            external-agent handoff specs — zero embedded LLM execution.
          </p>
        </div>
        <button type="button" className="sb-btn sb-btn-primary" onClick={() => setShowCreate((v) => !v)}>
          <Plus size={15} /> Create operator
        </button>
      </div>

      {notice && <div className={notice.ok ? "sb-success-banner" : "sb-error-banner"}>{notice.text}</div>}

      {showCreate && (
        <form onSubmit={(e) => void handleCreate(e)} className="sb-dash-section sb-settings-stack">
          <div className="sb-dash-layout">
            <div>
              <label className="sb-field-label" htmlFor="op-name">Operator name</label>
              <input id="op-name" className="sb-input" value={name} onChange={(e) => setName(e.target.value)} />
            </div>
            <div>
              <label className="sb-field-label" htmlFor="op-workflow">Workflow</label>
              <select
                id="op-workflow"
                className="sb-input"
                value={workflow}
                onChange={(e) => {
                  const wf = e.target.value;
                  setWorkflow(wf);
                  if (wf === "daily_briefing") setName("Daily Knowledge Briefing");
                  else if (wf === "weekly_project_review") setName("Weekly Project Review");
                  else if (wf === "knowledge_maintenance") setName("Knowledge Maintenance");
                }}
              >
                <option value="daily_briefing">Daily Knowledge Briefing</option>
                <option value="weekly_project_review">Weekly Project Review</option>
                <option value="knowledge_maintenance">Knowledge Maintenance (10-framework audit)</option>
              </select>
            </div>
            <div>
              <label className="sb-field-label" htmlFor="op-cadence">Schedule</label>
              <select id="op-cadence" className="sb-input" value={cadence} onChange={(e) => setCadence(e.target.value)}>
                <option value="hourly">Hourly</option>
                <option value="every_4h">Every 4 hours</option>
                <option value="daily">Daily</option>
                <option value="weekly">Weekly</option>
                <option value="monthly">Monthly (calendar-accurate)</option>
                <option value="custom">Custom (5-field cron, UTC)</option>
              </select>
            </div>
            {cadence === "custom" && (
              <div>
                <label className="sb-field-label" htmlFor="op-cron">Cron expression (UTC)</label>
                <input
                  id="op-cron"
                  className="sb-input"
                  placeholder="0 9 * * 1-5"
                  value={cronExpr}
                  onChange={(e) => setCronExpr(e.target.value)}
                />
              </div>
            )}
            <div>
              <label className="sb-field-label" htmlFor="op-perm">Permission mode</label>
              <select id="op-perm" className="sb-input" value={permissionMode} onChange={(e) => setPermissionMode(e.target.value)}>
                <option value="read_only">Read-only (recommended default)</option>
                <option value="read_write_scoped">Scoped write (specific folder)</option>
                <option value="maintenance">Maintenance (excludes .context / attachments)</option>
              </select>
            </div>
            {permissionMode === "read_write_scoped" && (
              <div>
                <label className="sb-field-label" htmlFor="op-allowed">Authorized folder</label>
                <input id="op-allowed" className="sb-input" value={allowedFolder} onChange={(e) => setAllowedFolder(e.target.value)} />
              </div>
            )}
            <div>
              <label className="sb-field-label" htmlFor="op-out">Output folder</label>
              <input id="op-out" className="sb-input" value={outputFolder} onChange={(e) => setOutputFolder(e.target.value)} />
            </div>
          </div>
          <div>
            <label className="sb-field-label" htmlFor="op-obj">Objective</label>
            <input id="op-obj" className="sb-input" value={objective} onChange={(e) => setObjective(e.target.value)} />
          </div>
          <div style={{ display: "flex", gap: 8, justifyContent: "flex-end" }}>
            <button type="button" className="sb-btn" onClick={() => setShowCreate(false)}>Cancel</button>
            <button type="submit" className="sb-btn sb-btn-primary">Save operator</button>
          </div>
        </form>
      )}

      {operators.length === 0 ? (
        <section className="sb-dash-section">
          <p className="sb-settings-help" style={{ margin: 0 }}>
            No operators configured yet. Click <strong>Create operator</strong> to automate daily briefings, weekly project reviews, or vault health checks.
          </p>
        </section>
      ) : (
        <div className="sb-settings-list">
          {operators.map((op) => (
            <div key={op.id} className="sb-update-card" style={{ gap: 10 }}>
              <div className="sb-update-card-head">
                <strong>{op.name}</strong>
                <span className="sb-dash-usecase-pill">Deterministic (local)</span>
                <span className="sb-dash-usecase-pill">
                  {op.cadence === "custom" && op.cronExpr ? `cron: ${op.cronExpr}` : op.cadence}
                </span>
                <span className="sb-dash-usecase-pill">{op.permissionMode}</span>
                <span className="sb-dash-usecase-pill">{op.enabled ? "Active" : "Paused"}</span>
              </div>
              <p>{op.objective}</p>
              <div className="sb-mono-path">
                Last run: {op.lastRunMs ? `${new Date(op.lastRunMs).toLocaleString()} (${op.lastStatus ?? "unknown"})` : "Never"}
                {" · "}
                Next run: {op.enabled && op.nextRunMs ? new Date(op.nextRunMs).toLocaleString() : "Paused / unset"}
              </div>
              <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                <button type="button" className="sb-btn sb-btn-primary" disabled={busy} onClick={() => void handleRunNow(op)}>
                  <Play size={14} /> Run now
                </button>
                <button
                  type="button"
                  className="sb-btn"
                  disabled={busy}
                  onClick={async () => {
                    setBusy(true);
                    try {
                      await ipc.operatorSetEnabled(op.id, !op.enabled, epoch);
                      await loadAll();
                    } catch (err) {
                      setNotice({ text: String(err), ok: false });
                    } finally {
                      setBusy(false);
                    }
                  }}
                >
                  {op.enabled ? <Pause size={14} /> : <Play size={14} />}
                  {op.enabled ? "Pause" : "Resume"}
                </button>
                <button type="button" className="sb-btn" onClick={() => setPromptPreview(promptPreview?.id === op.id ? null : op)}>
                  Handoff spec
                </button>
                <button
                  type="button"
                  className="sb-btn sb-btn-danger"
                  disabled={busy}
                  onClick={async () => {
                    setBusy(true);
                    try {
                      await ipc.operatorDelete(op.id, epoch);
                      await loadAll();
                    } catch (err) {
                      setNotice({ text: String(err), ok: false });
                    } finally {
                      setBusy(false);
                    }
                  }}
                >
                  <Trash2 size={14} /> Delete
                </button>
              </div>
              {promptPreview?.id === op.id && (
                <div className="sb-settings-stack">
                  <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                    <span className="sb-section-label">External-Agent Handoff Specification</span>
                    <button
                      type="button"
                      className="sb-btn"
                      onClick={() => {
                        void navigator.clipboard?.writeText(op.prompt);
                        setNotice({ text: "Copied external-agent handoff spec to clipboard.", ok: true });
                      }}
                    >
                      Copy handoff
                    </button>
                  </div>
                  <pre className="sb-mono-box" style={{ maxHeight: 200, overflow: "auto", margin: 0 }}>
                    {op.prompt}
                  </pre>
                </div>
              )}
            </div>
          ))}
        </div>
      )}

      {runs.length > 0 && (
        <section className="sb-dash-section">
          <div className="sb-dash-section-head">
            <span className="sb-section-label">Execution History ({runs.length})</span>
          </div>
          <div className="sb-settings-list">
            {runs.map((r) => (
              <div key={r.id} className="sb-settings-row">
                <div style={{ minWidth: 0 }}>
                  <div style={{ display: "flex", gap: 8, alignItems: "center", flexWrap: "wrap" }}>
                    <span className="sb-dash-usecase-pill">{r.status}</span>
                    <span style={{ fontWeight: 600 }}>
                      {r.summary || r.error || r.status}
                    </span>
                  </div>
                  {r.error && r.summary && (
                    <div className="sb-mono-path" style={{ color: "var(--sb-danger)" }}>
                      Error: {r.error}
                    </div>
                  )}
                  <div className="sb-mono-path">
                    {new Date(r.startedMs).toLocaleString()} · reads {r.readsUsed} · writes {r.writesUsed}
                  </div>
                </div>
                {r.outputPath && (
                  <button
                    type="button"
                    className="sb-btn"
                    onClick={() =>
                      void selectFile({
                        path: r.outputPath!,
                        name: r.outputPath!.split("/").pop() || r.outputPath!,
                        isDir: false,
                        ext: "md",
                      })
                    }
                  >
                    Open report
                  </button>
                )}
              </div>
            ))}
          </div>
        </section>
      )}
    </div>
  );
};
