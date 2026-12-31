import React, { useEffect, useState } from "react";
import { Check, Download, Play, RefreshCw, ShieldCheck } from "lucide-react";
import { ipc } from "../api/ipc";
import { recordWorkspaceUpdate } from "../lib/workspaceUpdates";
import { useAppState } from "../state/appStore";

interface FrameworkSummary {
  code: string;
  name: string;
  fail: number;
  warn: number;
  info: number;
}

interface OptimizerFinding {
  id: string;
  framework: string;
  frameworkName: string;
  severity: "fail" | "warn" | "info";
  relPath: string;
  line: number | null;
  title: string;
  evidence: string;
  proposedFix: string;
  deterministic: boolean;
  canAutoApply: boolean;
  expectedSha256: string | null;
  proposedContent: string | null;
}

interface OptimizerRunSummary {
  id: string;
  tsMs: number;
  scope: string;
  totalFiles: number;
  totalBytes: number;
  failCount: number;
  warnCount: number;
  infoCount: number;
  score: number;
}

interface OptimizerAuditReport {
  run: OptimizerRunSummary;
  frameworks: FrameworkSummary[];
  findings: OptimizerFinding[];
}

export const OptimizerView: React.FC = () => {
  const { vault, refreshTree, selectFile } = useAppState();
  const epoch = vault?.epoch ?? null;

  const [report, setReport] = useState<OptimizerAuditReport | null>(null);
  const [history, setHistory] = useState<OptimizerRunSummary[]>([]);
  const [frameworkFilter, setFrameworkFilter] = useState<string>("ALL");
  const [severityFilter, setSeverityFilter] = useState<string>("ALL");
  const [scope, setScope] = useState("");
  const [running, setRunning] = useState(false);
  const [loadingHistory, setLoadingHistory] = useState(false);
  const [pendingApprovalId, setPendingApprovalId] = useState<string | null>(null);
  const [appliedKeys, setAppliedKeys] = useState<string[]>([]);
  const [message, setMessage] = useState<{ text: string; ok: boolean } | null>(null);

  const loadHistory = async () => {
    if (!vault) return;
    setLoadingHistory(true);
    try {
      const rows = await ipc.optimizerListRuns(15, epoch);
      setHistory(Array.isArray(rows) ? (rows as OptimizerRunSummary[]) : []);
    } catch (err) {
      setMessage({ text: `Failed to load audit history: ${String(err)}`, ok: false });
    } finally {
      setLoadingHistory(false);
    }
  };

  useEffect(() => {
    void loadHistory();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [vault?.path]);

  const runAudit = async () => {
    if (!vault || running) return;
    setRunning(true);
    setMessage(null);
    try {
      const res = (await ipc.optimizerRunAudit(scope.trim() || null, epoch)) as OptimizerAuditReport;
      setReport(res);
      await loadHistory();
      setMessage({
        text: `Audit complete — Health Score ${res.run.score}/100 across ${res.run.totalFiles} notes.`,
        ok: true,
      });
    } catch (err) {
      setMessage({ text: String(err), ok: false });
    } finally {
      setRunning(false);
    }
  };

  const applyFix = async (f: OptimizerFinding) => {
    if (!vault || !f.canAutoApply || !f.expectedSha256 || !f.proposedContent) return;
    setMessage(null);
    try {
      await ipc.optimizerApplyFix(
        f.relPath,
        f.expectedSha256,
        f.proposedContent,
        f.framework,
        f.title,
        epoch
      );
      await refreshTree();
      recordWorkspaceUpdate(
        { kind: "success", title: `Applied ${f.framework} fix`, detail: `${f.relPath} — ${f.title}` },
        vault.path
      );
      setPendingApprovalId(null);
      setAppliedKeys((prev) => (prev.includes(`${f.framework}:${f.relPath}:${f.title}`) ? prev : [...prev, `${f.framework}:${f.relPath}:${f.title}`]));
      setMessage({ text: `Applied fix to "${f.relPath}" (backup saved in Trash).`, ok: true });
      await runAudit();
    } catch (err) {
      setMessage({ text: String(err), ok: false });
    }
  };

  const exportHtml = async () => {
    if (!vault) return;
    try {
      const rel = await ipc.optimizerExportHtml(scope.trim() || null, epoch);
      await refreshTree();
      await selectFile({
        path: rel,
        name: rel.split("/").pop() || rel,
        isDir: false,
        ext: "html",
      });
    } catch (err) {
      setMessage({ text: String(err), ok: false });
    }
  };

  const filtered = (report?.findings ?? []).filter((f) => {
    if (frameworkFilter !== "ALL" && f.framework !== frameworkFilter) return false;
    if (severityFilter !== "ALL" && f.severity !== severityFilter) return false;
    return true;
  });

  return (
    <div className="sb-page" style={{ maxWidth: 1120 }}>
      <div className="sb-page-header">
        <div>
          <h2 className="sb-page-title" style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <ShieldCheck size={22} style={{ color: "var(--sb-accent)" }} />
            Knowledge Health &amp; Optimizer
          </h2>
          <p className="sb-page-subtitle">
            Runs all 10 source audit frameworks (F1–F6, G7, F8, F9, F10) locally with Trash-backed safe fixes.
          </p>
        </div>
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
          <input
            className="sb-input"
            style={{ width: 170 }}
            placeholder="Scope folder (optional)"
            value={scope}
            onChange={(e) => setScope(e.target.value)}
          />
          <button type="button" className="sb-btn sb-btn-primary" onClick={() => void runAudit()} disabled={running}>
            {running ? <RefreshCw size={15} className="sb-spin" /> : <Play size={15} />}
            {running ? "Auditing..." : "Run 10-framework audit"}
          </button>
          <button type="button" className="sb-btn" onClick={() => void exportHtml()}>
            <Download size={15} /> HTML Report
          </button>
        </div>
      </div>

      {message && <div className={message.ok ? "sb-success-banner" : "sb-error-banner"}>{message.text}</div>}

      {!report && !running && (
        <section className="sb-dash-section">
          <p className="sb-settings-help" style={{ margin: 0 }}>
            No audit report loaded yet. Click <strong>Run 10-framework audit</strong> to run deterministic checks (F1–F6, G7, F8, F9, F10) locally. No semantic or AI analysis is performed.
          </p>
        </section>
      )}

      {history.length >= 2 && (
        <section className="sb-dash-section" aria-label="Before and after comparison">
          <div className="sb-dash-section-head">
            <span className="sb-section-label">Latest vs Previous Audit Delta</span>
            <span className="sb-dash-usecase-pill">
              Score {history[0].score - history[1].score >= 0 ? "+" : ""}
              {history[0].score - history[1].score}
            </span>
          </div>
          <p className="sb-settings-help" style={{ margin: 0 }}>
            Fail: {history[1].failCount} → {history[0].failCount} · Warn: {history[1].warnCount} →{" "}
            {history[0].warnCount} · Info: {history[1].infoCount} → {history[0].infoCount}
          </p>
        </section>
      )}

      {report && (
        <>
          <div className="sb-dash-kpis">
            <div className="sb-dash-kpi-card" style={{ borderTop: "3px solid var(--sb-accent)" }}>
              <span className="sb-section-label">Health Score</span>
              <strong style={{ fontSize: 30 }}>{report.run.score}/100</strong>
            </div>
            <div className="sb-dash-kpi-card" style={{ borderTop: "3px solid var(--sb-danger)" }}>
              <span className="sb-section-label">Fail</span>
              <strong style={{ fontSize: 30 }}>{report.run.failCount}</strong>
            </div>
            <div className="sb-dash-kpi-card" style={{ borderTop: "3px solid var(--sb-warning)" }}>
              <span className="sb-section-label">Warn</span>
              <strong style={{ fontSize: 30 }}>{report.run.warnCount}</strong>
            </div>
            <div className="sb-dash-kpi-card" style={{ borderTop: "3px solid var(--sb-folder-4)" }}>
              <span className="sb-section-label">Info</span>
              <strong style={{ fontSize: 30 }}>{report.run.infoCount}</strong>
            </div>
          </div>

          <section className="sb-dash-section">
            <div className="sb-dash-section-head">
              <span className="sb-section-label">10 Frameworks</span>
              <button type="button" className="sb-home-link" onClick={() => setFrameworkFilter("ALL")}>
                Show all
              </button>
            </div>
            <div className="sb-font-picker-grid" style={{ gridTemplateColumns: "repeat(auto-fill, minmax(190px, 1fr))" }}>
              {report.frameworks.map((fw) => (
                <button
                  key={fw.code}
                  type="button"
                  className={`sb-font-option${frameworkFilter === fw.code ? " active" : ""}`}
                  onClick={() => setFrameworkFilter(frameworkFilter === fw.code ? "ALL" : fw.code)}
                >
                  <strong>{fw.code} · {fw.name}</strong>
                  <span className="sb-font-option-sample">
                    {fw.fail} fail · {fw.warn} warn · {fw.info} info
                  </span>
                </button>
              ))}
            </div>
          </section>

          <section className="sb-dash-section">
            <div className="sb-dash-section-head">
              <span className="sb-section-label">Findings ({filtered.length})</span>
              <div style={{ display: "flex", gap: 6 }}>
                {(["ALL", "fail", "warn", "info"] as const).map((sev) => (
                  <button
                    key={sev}
                    type="button"
                    className={`sb-btn${severityFilter === sev ? " sb-btn-primary" : ""}`}
                    style={{ height: 30, padding: "0 12px", borderRadius: 999 }}
                    onClick={() => setSeverityFilter(sev)}
                  >
                    {sev.toUpperCase()}
                  </button>
                ))}
              </div>
            </div>
            {filtered.length === 0 ? (
              <p className="sb-settings-help" style={{ margin: 0 }}>No findings match the current filter.</p>
            ) : (
              <div className="sb-settings-list">
                {filtered.map((f) => {
                  const fixKey = `${f.framework}:${f.relPath}:${f.title}`;
                  const wasApplied = appliedKeys.includes(fixKey);
                  return (
                    <div key={f.id} className="sb-update-card" style={{ gap: 8 }}>
                      <div className="sb-update-card-head">
                        <span className="sb-dash-usecase-pill">{f.framework}</span>
                        <span className="sb-dash-usecase-pill">{f.severity.toUpperCase()}</span>
                        <span className="sb-dash-usecase-pill">
                          {wasApplied
                            ? "Completed remediation"
                            : f.canAutoApply
                              ? "Auto-safe · approval required"
                              : "Manual recommendation"}
                        </span>
                        <strong style={{ marginLeft: 4 }}>{f.title}</strong>
                        <span className="sb-mono-path">{f.relPath}{f.line ? `:${f.line}` : ""}</span>
                      </div>
                      <p><strong>Evidence:</strong> {f.evidence}</p>
                      <p>
                        <strong>Recommended remediation:</strong> {f.proposedFix} (
                        {f.deterministic ? "deterministic check" : "manual review"})
                      </p>
                      <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
                        <button
                          type="button"
                          className="sb-btn"
                          onClick={() =>
                            void selectFile({
                              path: f.relPath,
                              name: f.relPath.split("/").pop() || f.relPath,
                              isDir: false,
                              ext: f.relPath.split(".").pop() || "md",
                            })
                          }
                        >
                          Open file
                        </button>
                        {f.canAutoApply && !wasApplied && (
                          pendingApprovalId === f.id ? (
                            <>
                              <button
                                type="button"
                                className="sb-btn sb-btn-primary"
                                disabled={running}
                                onClick={() => void applyFix(f)}
                              >
                                <Check size={14} /> Confirm &amp; apply (Trash backup)
                              </button>
                              <button
                                type="button"
                                className="sb-btn"
                                onClick={() => setPendingApprovalId(null)}
                              >
                                Cancel
                              </button>
                            </>
                          ) : (
                            <button
                              type="button"
                              className="sb-btn sb-btn-primary"
                              onClick={() => setPendingApprovalId(f.id)}
                            >
                              <Check size={14} /> Approve &amp; apply fix
                            </button>
                          )
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </section>
        </>
      )}

      {loadingHistory ? (
        <section className="sb-dash-section">
          <p className="sb-settings-help" style={{ margin: 0 }}>Loading audit history...</p>
        </section>
      ) : history.length > 0 && (
        <section className="sb-dash-section">
          <div className="sb-dash-section-head">
            <span className="sb-section-label">Audit History ({history.length})</span>
          </div>
          <div className="sb-settings-list">
            {history.map((h) => (
              <div key={h.id} className="sb-settings-row">
                <div>
                  <strong>Score {h.score}/100</strong>
                  <div className="sb-mono-path">
                    {h.scope} · {new Date(h.tsMs).toLocaleString()}
                  </div>
                </div>
                <span className="sb-settings-help" style={{ margin: 0 }}>
                  {h.totalFiles} files · {h.failCount} fail · {h.warnCount} warn · {h.infoCount} info
                </span>
              </div>
            ))}
          </div>
        </section>
      )}
    </div>
  );
};
