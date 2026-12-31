import React, { useCallback, useEffect, useMemo, useState } from "react";
import {
  Activity,
  AlertTriangle,
  Bot,
  CheckCircle2,
  FolderKanban,
  GitBranch,
  Milestone,
  Plus,
  RefreshCw,
  Search,
} from "lucide-react";
import { ipc } from "../api/ipc";
import { useAppState } from "../state/appStore";
import { SyncPanel } from "./SyncPanel";

interface ProjectRecord {
  id: string;
  slug: string;
  name: string;
  description: string;
  status: "planned" | "active" | "blocked" | "paused" | "completed" | "archived";
  priority: string;
  owner: string | null;
  goals: string[];
  repoLinks: string[];
  stack: string[];
  folderPath: string;
  version: number;
  updatedMs: number;
  updatedBy: string;
}

interface TaskRecord {
  id: string;
  projectId: string;
  milestoneId: string | null;
  title: string;
  description: string;
  status: "open" | "in_progress" | "blocked" | "done";
  priority: string;
  version: number;
  updatedMs: number;
  updatedBy: string;
}

interface MilestoneRecord {
  id: string;
  title: string;
  targetDate: string | null;
  completionCriteria: string;
  status: string;
  updatedMs: number;
  updatedBy: string;
}

interface DecisionRecord {
  id: string;
  title: string;
  decision: string;
  rationale: string;
  alternatives: string;
  consequences: string;
  author: string;
  tsMs: number;
  status?: string;
  supersededById?: string | null;
  supersedesId?: string | null;
}

interface ProgressEvent {
  id: string;
  projectId: string;
  eventType: string;
  summary: string;
  detail: string | null;
  actor: string;
  transport?: string;
  agentId?: string | null;
  sessionId: string;
  tsMs: number;
}

interface SessionHandoff {
  id: string;
  completedWork: string[];
  currentState: string;
  changedFiles: string[];
  tests: string;
  unresolvedIssues: string[];
  nextSteps: string[];
  actor: string;
  sessionId: string;
  tsMs: number;
}

interface AuditLogEntry {
  id: number;
  tsMs: number;
  actor: string;
  transport?: string;
  agentId?: string | null;
  module: string;
  action: string;
  targetPath: string | null;
  decision: string;
  outcome: string;
  detail: string | null;
}

interface WorkspaceProjectSummary {
  id: string;
  slug: string;
  name: string;
  status: string;
  openTasks: number;
  blockedTasks: number;
}

interface WorkspaceContextResponse {
  activeProjects: WorkspaceProjectSummary[];
  blockedProjects: WorkspaceProjectSummary[];
  totalAccessibleProjects: number;
  openTasksTotal?: number;
  blockedTasksTotal?: number;
  plannedProjectsCount?: number;
  pausedProjectsCount?: number;
  completedProjectsCount?: number;
  archivedProjectsCount?: number;
}

interface ProjectContextResponse {
  projectIdentity: ProjectRecord;
  completedWork: TaskRecord[];
  currentTasks: TaskRecord[];
  blockers: TaskRecord[];
  milestones: MilestoneRecord[];
  decisions: DecisionRecord[];
  recentActivity: ProgressEvent[];
  latestHandoff: SessionHandoff | null;
}

type DetailTab = "overview" | "tasks" | "milestones" | "decisions" | "handoffs" | "timeline";
type TimelineFilter =
  | "all"
  | "desktop"
  | "external"
  | "mcp"
  | "cli"
  | "unknown"
  | "progress"
  | "audit";

function resolveTransport(transport: string | undefined, actor: string): string {
  const structured = transport?.trim().toLowerCase();
  if (structured) return structured;
  const trimmed = actor.trim();
  const idx = trimmed.indexOf(":");
  if (idx === -1) return "unknown";
  const prefix = trimmed.slice(0, idx).toLowerCase();
  if (prefix === "desktop") return "desktop";
  if (prefix === "mcp-stdio" || prefix === "mcp-http" || prefix === "mcp") return "mcp";
  if (prefix === "cli") return "cli";
  if (prefix === "operator") return "operator";
  return "unknown";
}

export const ProjectIntelligenceView: React.FC = () => {
  const { vault } = useAppState();
  const epoch = vault?.epoch ?? null;

  const [projects, setProjects] = useState<ProjectRecord[]>([]);
  const [wsCtx, setWsCtx] = useState<WorkspaceContextResponse | null>(null);
  const [workspaceAuditLogs, setWorkspaceAuditLogs] = useState<AuditLogEntry[]>([]);
  const [projectAuditLogs, setProjectAuditLogs] = useState<AuditLogEntry[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [detail, setDetail] = useState<ProjectContextResponse | null>(null);
  const [detailTab, setDetailTab] = useState<DetailTab>("overview");
  const [confirmArchive, setConfirmArchive] = useState(false);
  const [confirmDeleteTaskId, setConfirmDeleteTaskId] = useState<string | null>(null);
  const [editingTaskId, setEditingTaskId] = useState<string | null>(null);
  const [editTaskTitle, setEditTaskTitle] = useState("");
  const [editTaskDesc, setEditTaskDesc] = useState("");
  const [editTaskPriority, setEditTaskPriority] = useState("normal");
  const [editTaskMilestoneId, setEditTaskMilestoneId] = useState("");
  const [editTaskVersion, setEditTaskVersion] = useState<number>(1);
  const [editTaskError, setEditTaskError] = useState<string | null>(null);
  const [editTaskConflict, setEditTaskConflict] = useState(false);
  const [editTaskSaving, setEditTaskSaving] = useState(false);
  const [supersedeTargetId, setSupersedeTargetId] = useState<string | null>(null);
  const [handoffHistory, setHandoffHistory] = useState<SessionHandoff[]>([]);
  const [statusFilter, setStatusFilter] = useState<string>("all");
  const [searchQuery, setSearchQuery] = useState("");
  const [timelineFilter, setTimelineFilter] = useState<TimelineFilter>("all");
  const [loading, setLoading] = useState(false);
  const [lastRefreshed, setLastRefreshed] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const [showCreateProject, setShowCreateProject] = useState(false);
  const [projName, setProjName] = useState("");
  const [projDesc, setProjDesc] = useState("");
  const [projGoals, setProjGoals] = useState("");
  const [projStack, setProjStack] = useState("");

  const [newTaskTitle, setNewTaskTitle] = useState("");
  const [newTaskPriority, setNewTaskPriority] = useState("normal");
  const [newMsTitle, setNewMsTitle] = useState("");
  const [newMsDate, setNewMsDate] = useState("");
  const [newDecTitle, setNewDecTitle] = useState("");
  const [newDecText, setNewDecText] = useState("");
  const [newDecRationale, setNewDecRationale] = useState("");
  const [newHandoffState, setNewHandoffState] = useState("");
  const [newHandoffNext, setNewHandoffNext] = useState("");
  const [busy, setBusy] = useState(false);

  const loadWorkspace = useCallback(async () => {
    if (!vault) return;
    setLoading(true);
    setError(null);
    try {
      const [listRes, ctxRes, auditRes] = await Promise.all([
        ipc.projectsList(epoch),
        ipc.projectsWorkspaceContext(epoch),
        ipc.workspaceListAuditLog(80, epoch),
      ]);
      const pList = Array.isArray(listRes) ? (listRes as ProjectRecord[]) : [];
      setProjects(pList);
      setWsCtx(ctxRes as WorkspaceContextResponse);
      setWorkspaceAuditLogs(Array.isArray(auditRes) ? (auditRes as AuditLogEntry[]) : []);
      setLastRefreshed(Date.now());
      setSelectedId((prev) =>
        prev && pList.some((p) => p.id === prev) ? prev : (pList[0]?.id ?? null)
      );
    } catch (err) {
      setError(`Failed to refresh Project Intelligence: ${String(err)}`);
    } finally {
      setLoading(false);
    }
  }, [vault, epoch]);

  const loadDetail = useCallback(
    async (projectId: string | null) => {
      if (!vault || !projectId) {
        setDetail(null);
        setProjectAuditLogs([]);
        return;
      }
      try {
        const [ctxRes, auditRes, handoffsRes] = await Promise.all([
          ipc.projectsGetContext(
            projectId,
            { mode: "detailed", maxBytes: 65536, maxNotes: 12, historyLimit: 50 },
            epoch
          ),
          ipc.projectsListAuditLog(projectId, 80, epoch),
          ipc.projectsListHandoffs(projectId, 20, epoch).catch(() => []),
        ]);
        setDetail(ctxRes as ProjectContextResponse);
        setProjectAuditLogs(Array.isArray(auditRes) ? (auditRes as AuditLogEntry[]) : []);
        setHandoffHistory(Array.isArray(handoffsRes) ? (handoffsRes as SessionHandoff[]) : []);
      } catch (err) {
        setError(`Failed to load project detail: ${String(err)}`);
      }
    },
    [vault, epoch]
  );

  useEffect(() => {
    void loadWorkspace();
  }, [loadWorkspace]);

  useEffect(() => {
    void loadDetail(selectedId);
  }, [selectedId, loadDetail]);

  // Refresh on window focus and lightweight 30s polling to pick up external MCP/CLI updates.
  useEffect(() => {
    const onFocus = () => {
      void loadWorkspace();
      if (selectedId) void loadDetail(selectedId);
    };
    window.addEventListener("focus", onFocus);
    const id = window.setInterval(() => {
      void loadWorkspace();
      if (selectedId) void loadDetail(selectedId);
    }, 30_000);
    return () => {
      window.removeEventListener("focus", onFocus);
      window.clearInterval(id);
    };
  }, [loadWorkspace, loadDetail, selectedId]);

  const filteredProjects = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    return projects.filter((p) => {
      if (statusFilter === "completed") {
        if (p.status !== "completed" && p.status !== "archived") return false;
      } else if (statusFilter !== "all" && p.status !== statusFilter) {
        return false;
      }
      if (!q) return true;
      return (
        p.name.toLowerCase().includes(q) ||
        p.description.toLowerCase().includes(q) ||
        p.slug.toLowerCase().includes(q)
      );
    });
  }, [projects, statusFilter, searchQuery]);

  const openTasksTotal = useMemo(() => {
    if (!wsCtx || typeof wsCtx.openTasksTotal !== "number") return null;
    return wsCtx.openTasksTotal;
  }, [wsCtx]);

  const blockedTasksTotal = useMemo(() => {
    if (!wsCtx || typeof wsCtx.blockedTasksTotal !== "number") return null;
    return wsCtx.blockedTasksTotal;
  }, [wsCtx]);

  const allTasks = useMemo(() => {
    if (!detail) return [];
    return [...detail.blockers, ...detail.currentTasks, ...detail.completedWork];
  }, [detail]);

  // Project-scoped timeline: merges ONLY the selected project's progress events and
  // audit entries strictly attributed to the selected project's canonical folder path.
  const timelineItems = useMemo(() => {
    const merged: Array<{
      key: string;
      source: "progress" | "audit";
      tsMs: number;
      actor: string;
      transport: string;
      category: string;
      summary: string;
      outcome: string;
    }> = [];
    for (const ev of detail?.recentActivity ?? []) {
      merged.push({
        key: `prog-${ev.id}`,
        source: "progress",
        tsMs: ev.tsMs,
        actor: ev.actor,
        transport: resolveTransport(ev.transport, ev.actor),
        category: ev.eventType,
        summary: ev.summary,
        outcome: "ok",
      });
    }
    for (const log of projectAuditLogs) {
      merged.push({
        key: `audit-${log.id}`,
        source: "audit",
        tsMs: log.tsMs,
        actor: log.actor,
        transport: resolveTransport(log.transport, log.actor),
        category: `${log.module}:${log.action}`,
        summary: log.targetPath ? `${log.action} → ${log.targetPath}` : log.action,
        outcome: log.decision === "deny" ? "denied" : log.outcome,
      });
    }
    merged.sort((a, b) => b.tsMs - a.tsMs);
    return merged.filter((item) => {
      if (timelineFilter === "all") return true;
      if (timelineFilter === "progress") return item.source === "progress";
      if (timelineFilter === "audit") return item.source === "audit";
      if (timelineFilter === "desktop") return item.transport === "desktop";
      if (timelineFilter === "mcp") return item.transport === "mcp";
      if (timelineFilter === "cli") return item.transport === "cli";
      if (timelineFilter === "unknown") return item.transport === "unknown";
      if (timelineFilter === "external") return item.transport === "mcp" || item.transport === "cli";
      return true;
    });
  }, [detail, projectAuditLogs, timelineFilter]);

  const handleCreateProject = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!projName.trim() || busy) return;
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const created = (await ipc.projectsCreate(
        {
          name: projName.trim(),
          description: projDesc.trim(),
          status: "active",
          priority: "normal",
          owner: null,
          goals: projGoals
            .split("\n")
            .map((s) => s.trim())
            .filter(Boolean),
          repoLinks: [],
          stack: projStack
            .split(",")
            .map((s) => s.trim())
            .filter(Boolean),
        },
        epoch
      )) as ProjectRecord;
      setProjName("");
      setProjDesc("");
      setProjGoals("");
      setProjStack("");
      setShowCreateProject(false);
      await loadWorkspace();
      setSelectedId(created.id);
      setNotice(`Created project "${created.name}".`);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleUpdateProjectStatus = async (status: string) => {
    if (!detail || busy) return;
    setBusy(true);
    setError(null);
    try {
      await ipc.projectsUpdateStatus(
        detail.projectIdentity.id,
        status,
        detail.projectIdentity.version,
        epoch
      );
      await Promise.all([loadWorkspace(), loadDetail(detail.projectIdentity.id)]);
      setNotice(`Updated project status to "${status}".`);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleCreateTask = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!detail || !newTaskTitle.trim() || busy) return;
    setBusy(true);
    setError(null);
    try {
      await ipc.projectsCreateTask(
        detail.projectIdentity.id,
        newTaskTitle.trim(),
        "",
        null,
        newTaskPriority,
        epoch
      );
      setNewTaskTitle("");
      await Promise.all([loadWorkspace(), loadDetail(detail.projectIdentity.id)]);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleUpdateTask = async (task: TaskRecord, nextStatus: string) => {
    if (!detail || busy) return;
    setBusy(true);
    setError(null);
    try {
      await ipc.projectsUpdateTaskStatus(
        detail.projectIdentity.id,
        task.id,
        nextStatus,
        task.version,
        epoch
      );
      await Promise.all([loadWorkspace(), loadDetail(detail.projectIdentity.id)]);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleCreateMilestone = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!detail || !newMsTitle.trim() || busy) return;
    setBusy(true);
    setError(null);
    try {
      await ipc.projectsCreateMilestone(
        detail.projectIdentity.id,
        newMsTitle.trim(),
        newMsDate.trim() || null,
        "",
        epoch
      );
      setNewMsTitle("");
      setNewMsDate("");
      await loadDetail(detail.projectIdentity.id);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleRecordDecision = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!detail || !newDecTitle.trim() || !newDecText.trim() || busy) return;
    setBusy(true);
    setError(null);
    try {
      await ipc.projectsRecordDecision(
        detail.projectIdentity.id,
        newDecTitle.trim(),
        newDecText.trim(),
        newDecRationale.trim(),
        "",
        "",
        epoch
      );
      setNewDecTitle("");
      setNewDecText("");
      setNewDecRationale("");
      await loadDetail(detail.projectIdentity.id);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleCreateHandoff = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!detail || !newHandoffState.trim() || busy) return;
    setBusy(true);
    setError(null);
    try {
      await ipc.projectsCreateHandoff(
        detail.projectIdentity.id,
        {
          id: "",
          projectId: detail.projectIdentity.id,
          completedWork: detail.completedWork.map((t) => t.title),
          currentState: newHandoffState.trim(),
          changedFiles: [],
          tests: "",
          unresolvedIssues: detail.blockers.map((t) => t.title),
          nextSteps: newHandoffNext
            .split("\n")
            .map((s) => s.trim())
            .filter(Boolean),
          actor: "",
          sessionId: "",
          tsMs: 0,
        },
        epoch
      );
      setNewHandoffState("");
      setNewHandoffNext("");
      await loadDetail(detail.projectIdentity.id);
      setNotice("Session handoff saved and synced to project.json.");
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="sb-page" style={{ maxWidth: 1200 }}>
      <div className="sb-page-header">
        <div>
          <h2 className="sb-page-title" style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <FolderKanban size={22} style={{ color: "var(--sb-accent)" }} />
            Project Intelligence
          </h2>
          <p className="sb-page-subtitle">
            Unified view of canonical projects, tasks, decisions, handoffs, and external-agent
            activity. Auto-refreshes every 30s &amp; on window focus.
            {lastRefreshed ? ` · Last updated ${new Date(lastRefreshed).toLocaleTimeString()}` : ""}
          </p>
        </div>
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          <button
            type="button"
            className="sb-btn"
            disabled={loading}
            onClick={() => {
              void loadWorkspace();
              if (selectedId) void loadDetail(selectedId);
            }}
          >
            <RefreshCw size={15} className={loading ? "sb-spin" : undefined} />
            Refresh
          </button>
          <button
            type="button"
            className="sb-btn sb-btn-primary"
            onClick={() => setShowCreateProject((v) => !v)}
          >
            <Plus size={15} /> New project
          </button>
        </div>
      </div>

      {error && <div className="sb-error-banner">{error}</div>}
      {notice && <div className="sb-success-banner">{notice}</div>}

      <div className="sb-dash-kpis">
        <div className="sb-dash-kpi-card" style={{ borderTop: "3px solid var(--sb-accent)" }}>
          <span className="sb-section-label">Projects</span>
          <strong style={{ fontSize: 28 }}>{projects.length}</strong>
        </div>
        <div className="sb-dash-kpi-card" style={{ borderTop: "3px solid var(--sb-folder-2)" }}>
          <span className="sb-section-label">Active</span>
          <strong style={{ fontSize: 28 }}>
            {projects.filter((p) => p.status === "active").length}
          </strong>
        </div>
        <div className="sb-dash-kpi-card" style={{ borderTop: "3px solid var(--sb-danger)" }}>
          <span className="sb-section-label">Blocked</span>
          <strong style={{ fontSize: 28 }}>
            {projects.filter((p) => p.status === "blocked").length}
          </strong>
        </div>
        <div className="sb-dash-kpi-card" style={{ borderTop: "3px solid var(--sb-folder-4)" }}>
          <span className="sb-section-label">Open Tasks (All Projects)</span>
          <strong style={{ fontSize: 28 }}>{openTasksTotal ?? "—"}</strong>
        </div>
        <div className="sb-dash-kpi-card" style={{ borderTop: "3px solid var(--sb-warning)" }}>
          <span className="sb-section-label">Blocked Tasks (All Projects)</span>
          <strong style={{ fontSize: 28 }}>{blockedTasksTotal ?? "—"}</strong>
        </div>
      </div>

      {showCreateProject && (
        <form onSubmit={(e) => void handleCreateProject(e)} className="sb-dash-section sb-settings-stack">
          <div className="sb-dash-layout">
            <div>
              <label className="sb-field-label" htmlFor="pi-name">Project name</label>
              <input
                id="pi-name"
                className="sb-input"
                value={projName}
                onChange={(e) => setProjName(e.target.value)}
                required
              />
            </div>
            <div>
              <label className="sb-field-label" htmlFor="pi-stack">Stack (comma-separated)</label>
              <input
                id="pi-stack"
                className="sb-input"
                placeholder="Rust, React, SQLite"
                value={projStack}
                onChange={(e) => setProjStack(e.target.value)}
              />
            </div>
          </div>
          <div>
            <label className="sb-field-label" htmlFor="pi-desc">Description</label>
            <input
              id="pi-desc"
              className="sb-input"
              value={projDesc}
              onChange={(e) => setProjDesc(e.target.value)}
            />
          </div>
          <div>
            <label className="sb-field-label" htmlFor="pi-goals">Goals (one per line)</label>
            <textarea
              id="pi-goals"
              className="sb-textarea"
              rows={2}
              value={projGoals}
              onChange={(e) => setProjGoals(e.target.value)}
            />
          </div>
          <div style={{ display: "flex", gap: 8, justifyContent: "flex-end" }}>
            <button type="button" className="sb-btn" onClick={() => setShowCreateProject(false)}>
              Cancel
            </button>
            <button type="submit" className="sb-btn sb-btn-primary" disabled={busy}>
              Create project
            </button>
          </div>
        </form>
      )}

      <div className="sb-dash-layout" style={{ alignItems: "start" }}>
        <section className="sb-dash-section" style={{ minWidth: 260 }}>
          <div style={{ display: "flex", gap: 8, alignItems: "center", marginBottom: 8 }}>
            <Search size={14} style={{ color: "var(--sb-muted)" }} />
            <input
              className="sb-input"
              placeholder="Search projects..."
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
            />
          </div>
          <div style={{ display: "flex", gap: 6, flexWrap: "wrap", marginBottom: 10 }}>
            {(["all", "active", "blocked", "completed", "archived"] as const).map((st) => (
              <button
                key={st}
                type="button"
                className={`sb-btn${statusFilter === st ? " sb-btn-primary" : ""}`}
                style={{ height: 28, padding: "0 10px", fontSize: 12, borderRadius: 999 }}
                onClick={() => setStatusFilter(st)}
              >
                {st}
              </button>
            ))}
          </div>
          {filteredProjects.length === 0 ? (
            <p className="sb-settings-help" style={{ margin: 0 }}>
              No projects found. Create one above or via MCP/CLI.
            </p>
          ) : (
            <div className="sb-settings-list">
              {filteredProjects.map((p) => (
                <button
                  key={p.id}
                  type="button"
                  className={`sb-update-card${selectedId === p.id ? " active" : ""}`}
                  style={{
                    textAlign: "left",
                    width: "100%",
                    cursor: "pointer",
                    borderColor: selectedId === p.id ? "var(--sb-accent)" : undefined,
                  }}
                  onClick={() => setSelectedId(p.id)}
                >
                  <div className="sb-update-card-head">
                    <strong>{p.name}</strong>
                    <span className="sb-dash-usecase-pill">{p.status}</span>
                  </div>
                  <p style={{ margin: 0 }}>{p.description || "No description"}</p>
                  <span className="sb-mono-path">
                    {p.updatedBy} · v{p.version}
                  </span>
                </button>
              ))}
            </div>
          )}
        </section>

        <section className="sb-dash-section" style={{ flex: 2 }}>
          {!detail ? (
            <p className="sb-settings-help" style={{ margin: 0 }}>
              Select a project to inspect tasks, milestones, decisions, handoffs, and agent activity.
            </p>
          ) : (
            <>
              <div className="sb-dash-section-head">
                <div>
                  <h3 style={{ margin: 0 }}>{detail.projectIdentity.name}</h3>
                  <div className="sb-mono-path">
                    {detail.projectIdentity.folderPath} · updated by {detail.projectIdentity.updatedBy}
                  </div>
                </div>
                <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
                  <select
                    className="sb-input"
                    style={{ width: 150 }}
                    aria-label="Project status"
                    value={detail.projectIdentity.status}
                    onChange={(e) => {
                      setConfirmArchive(false);
                      void handleUpdateProjectStatus(e.target.value);
                    }}
                  >
                    <option value="planned">planned</option>
                    <option value="active">active</option>
                    <option value="blocked">blocked</option>
                    <option value="paused">paused</option>
                    <option value="completed">completed</option>
                    <option value="archived">archived</option>
                  </select>
                  {detail.projectIdentity.status !== "archived" &&
                    (confirmArchive ? (
                      <>
                        <button
                          type="button"
                          className="sb-btn sb-btn-primary"
                          onClick={() => {
                            setConfirmArchive(false);
                            void handleUpdateProjectStatus("archived");
                          }}
                        >
                          Confirm archive
                        </button>
                        <button
                          type="button"
                          className="sb-btn"
                          onClick={() => setConfirmArchive(false)}
                        >
                          Cancel
                        </button>
                      </>
                    ) : (
                      <button
                        type="button"
                        className="sb-btn"
                        onClick={() => setConfirmArchive(true)}
                      >
                        Archive project
                      </button>
                    ))}
                </div>
              </div>

              <nav className="sb-pref-tabs" style={{ marginBottom: 14 }} aria-label="Project sections">
                {(
                  [
                    { id: "overview", label: "Overview" },
                    { id: "tasks", label: `Tasks (${allTasks.length})` },
                    { id: "milestones", label: `Milestones (${detail.milestones.length})` },
                    { id: "decisions", label: `Decisions (${detail.decisions.length})` },
                    { id: "handoffs", label: "Handoffs" },
                    { id: "timeline", label: "Activity Timeline" },
                  ] as const
                ).map((t) => (
                  <button
                    key={t.id}
                    type="button"
                    className={`sb-pref-tab${detailTab === t.id ? " active" : ""}`}
                    onClick={() => setDetailTab(t.id)}
                  >
                    <span>{t.label}</span>
                  </button>
                ))}
              </nav>

              {detailTab === "overview" && (
                <div className="sb-settings-stack">
                  <p style={{ margin: 0 }}>{detail.projectIdentity.description || "No description recorded."}</p>
                  {detail.projectIdentity.goals.length > 0 && (
                    <div>
                      <span className="sb-section-label">Objectives</span>
                      <ul>
                        {detail.projectIdentity.goals.map((g, i) => (
                          <li key={i}>{g}</li>
                        ))}
                      </ul>
                    </div>
                  )}
                  {detail.projectIdentity.stack.length > 0 && (
                    <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                      {detail.projectIdentity.stack.map((s) => (
                        <span key={s} className="sb-dash-usecase-pill">
                          {s}
                        </span>
                      ))}
                    </div>
                  )}
                  {detail.projectIdentity.repoLinks.length > 0 && (
                    <div>
                      <span className="sb-section-label">Repositories</span>
                      <ul>
                        {detail.projectIdentity.repoLinks.map((r) => (
                          <li key={r} className="sb-mono-path">
                            <GitBranch size={12} /> {r}
                          </li>
                        ))}
                      </ul>
                    </div>
                  )}
                </div>
              )}

              {detailTab === "tasks" && (
                <div className="sb-settings-stack">
                  <form onSubmit={(e) => void handleCreateTask(e)} style={{ display: "flex", gap: 8 }}>
                    <input
                      className="sb-input"
                      placeholder="New task title..."
                      value={newTaskTitle}
                      onChange={(e) => setNewTaskTitle(e.target.value)}
                    />
                    <select
                      className="sb-input"
                      style={{ width: 120 }}
                      value={newTaskPriority}
                      onChange={(e) => setNewTaskPriority(e.target.value)}
                    >
                      <option value="low">low</option>
                      <option value="normal">normal</option>
                      <option value="high">high</option>
                    </select>
                    <button type="submit" className="sb-btn sb-btn-primary" disabled={busy}>
                      Add task
                    </button>
                  </form>
                  {allTasks.length === 0 ? (
                    <p className="sb-settings-help" style={{ margin: 0 }}>No tasks yet.</p>
                  ) : (
                    <div className="sb-settings-list">
                      {allTasks.map((task) => {
                        const isEditing = editingTaskId === task.id;
                        return (
                          <div key={task.id} className="sb-settings-row" style={{ flexDirection: "column", alignItems: "stretch", gap: 8 }}>
                            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 8, width: "100%" }}>
                              <div style={{ minWidth: 0 }}>
                                <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
                                  {task.status === "blocked" ? (
                                    <AlertTriangle size={14} style={{ color: "var(--sb-danger)" }} />
                                  ) : task.status === "done" ? (
                                    <CheckCircle2 size={14} style={{ color: "var(--sb-folder-2)" }} />
                                  ) : null}
                                  <strong>{task.title}</strong>
                                  <span className="sb-dash-usecase-pill">{task.priority}</span>
                                </div>
                                {task.description && (
                                  <div className="sb-settings-help" style={{ margin: "2px 0" }}>
                                    {task.description}
                                  </div>
                                )}
                                <div className="sb-mono-path">
                                  {task.updatedBy} · v{task.version}
                                </div>
                              </div>
                              <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
                                <select
                                  className="sb-input"
                                  style={{ width: 140 }}
                                  aria-label={`Status for ${task.title}`}
                                  value={task.status}
                                  onChange={(e) => void handleUpdateTask(task, e.target.value)}
                                >
                                  <option value="open">open</option>
                                  <option value="in_progress">in_progress</option>
                                  <option value="blocked">blocked</option>
                                  <option value="done">done</option>
                                </select>
                                <button
                                  type="button"
                                  className="sb-btn"
                                  aria-label={`Edit ${task.title}`}
                                  onClick={() => {
                                    if (isEditing) {
                                      setEditingTaskId(null);
                                      setEditTaskError(null);
                                      setEditTaskConflict(false);
                                    } else {
                                      setEditingTaskId(task.id);
                                      setEditTaskTitle(task.title);
                                      setEditTaskDesc(task.description ?? "");
                                      setEditTaskPriority(task.priority);
                                      setEditTaskMilestoneId(task.milestoneId ?? "");
                                      setEditTaskVersion(task.version);
                                      setEditTaskError(null);
                                      setEditTaskConflict(false);
                                    }
                                  }}
                                >
                                  {isEditing ? "Close" : "Edit"}
                                </button>
                                {confirmDeleteTaskId === task.id ? (
                                  <>
                                    <button
                                      type="button"
                                      className="sb-btn sb-btn-primary"
                                      disabled={busy}
                                      onClick={async () => {
                                        setConfirmDeleteTaskId(null);
                                        setBusy(true);
                                        setError(null);
                                        try {
                                          await ipc.projectsDeleteTask(task.id, task.version, true, epoch);
                                          if (selectedId) await loadDetail(selectedId);
                                        } catch (err) {
                                          setError(String(err));
                                        } finally {
                                          setBusy(false);
                                        }
                                      }}
                                    >
                                      Confirm
                                    </button>
                                    <button
                                      type="button"
                                      className="sb-btn"
                                      onClick={() => setConfirmDeleteTaskId(null)}
                                    >
                                      Cancel
                                    </button>
                                  </>
                                ) : (
                                  <button
                                    type="button"
                                    className="sb-btn"
                                    aria-label={`Delete ${task.title}`}
                                    onClick={() => setConfirmDeleteTaskId(task.id)}
                                  >
                                    Delete
                                  </button>
                                )}
                              </div>
                            </div>
                            {isEditing && (
                              <form
                                className="sb-settings-stack"
                                aria-label={`Edit task form for ${task.title}`}
                                style={{ paddingTop: 8, borderTop: "1px solid var(--sb-border)" }}
                                onSubmit={async (e) => {
                                  e.preventDefault();
                                  if (editTaskSaving) return;
                                  if (!editTaskTitle.trim()) {
                                    setEditTaskError("Task title is required.");
                                    setEditTaskConflict(false);
                                    return;
                                  }
                                  setEditTaskSaving(true);
                                  setEditTaskError(null);
                                  setEditTaskConflict(false);
                                  try {
                                    await ipc.projectsUpdateTask(
                                      task.id,
                                      {
                                        title: editTaskTitle.trim(),
                                        description: editTaskDesc.trim(),
                                        priority: editTaskPriority,
                                        milestoneId: editTaskMilestoneId || null,
                                        expectedVersion: editTaskVersion,
                                      },
                                      epoch
                                    );
                                    setEditingTaskId(null);
                                    setNotice(`Updated task "${editTaskTitle.trim()}".`);
                                    if (selectedId) await loadDetail(selectedId);
                                  } catch (err) {
                                    const msg = String(err);
                                    const isConflict = /conflict|version mismatch/i.test(msg);
                                    setEditTaskConflict(isConflict);
                                    setEditTaskError(
                                      isConflict
                                        ? `This task changed since you opened it (conflict). Your edits are preserved. ${msg}`
                                        : msg
                                    );
                                  } finally {
                                    setEditTaskSaving(false);
                                  }
                                }}
                              >
                                <div className="sb-dash-layout">
                                  <input
                                    className="sb-input"
                                    aria-label="Edit task title"
                                    placeholder="Task title"
                                    value={editTaskTitle}
                                    onChange={(e) => setEditTaskTitle(e.target.value)}
                                  />
                                  <select
                                    className="sb-input"
                                    aria-label="Edit task priority"
                                    value={editTaskPriority}
                                    onChange={(e) => setEditTaskPriority(e.target.value)}
                                  >
                                    <option value="low">low</option>
                                    <option value="normal">normal</option>
                                    <option value="high">high</option>
                                    <option value="critical">critical</option>
                                  </select>
                                </div>
                                <textarea
                                  className="sb-textarea"
                                  rows={2}
                                  aria-label="Edit task description"
                                  placeholder="Task description"
                                  value={editTaskDesc}
                                  onChange={(e) => setEditTaskDesc(e.target.value)}
                                />
                                <select
                                  className="sb-input"
                                  aria-label="Edit task milestone"
                                  value={editTaskMilestoneId}
                                  onChange={(e) => setEditTaskMilestoneId(e.target.value)}
                                >
                                  <option value="">No milestone</option>
                                  {detail.milestones.map((ms) => (
                                    <option key={ms.id} value={ms.id}>
                                      {ms.title}
                                    </option>
                                  ))}
                                </select>
                                {editTaskError && (
                                  <div className="sb-error-banner" role="alert">
                                    {editTaskError}
                                  </div>
                                )}
                                <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
                                  <button
                                    type="submit"
                                    className="sb-btn sb-btn-primary"
                                    disabled={editTaskSaving}
                                  >
                                    {editTaskSaving ? "Saving..." : "Save task"}
                                  </button>
                                  {editTaskConflict && (
                                    <button
                                      type="button"
                                      className="sb-btn"
                                      onClick={async () => {
                                        if (selectedId) await loadDetail(selectedId);
                                        setEditTaskConflict(false);
                                        setEditTaskError(null);
                                        setEditingTaskId(null);
                                      }}
                                    >
                                      Reload latest
                                    </button>
                                  )}
                                  <button
                                    type="button"
                                    className="sb-btn"
                                    onClick={() => {
                                      setEditingTaskId(null);
                                      setEditTaskError(null);
                                      setEditTaskConflict(false);
                                    }}
                                  >
                                    Cancel edit
                                  </button>
                                </div>
                              </form>
                            )}
                          </div>
                        );
                      })}
                    </div>
                  )}
                </div>
              )}

              {detailTab === "milestones" && (
                <div className="sb-settings-stack">
                  <form onSubmit={(e) => void handleCreateMilestone(e)} style={{ display: "flex", gap: 8 }}>
                    <input
                      className="sb-input"
                      placeholder="Milestone title..."
                      value={newMsTitle}
                      onChange={(e) => setNewMsTitle(e.target.value)}
                    />
                    <input
                      className="sb-input"
                      style={{ width: 160 }}
                      placeholder="YYYY-MM-DD"
                      value={newMsDate}
                      onChange={(e) => setNewMsDate(e.target.value)}
                    />
                    <button type="submit" className="sb-btn sb-btn-primary" disabled={busy}>
                      Add milestone
                    </button>
                  </form>
                  {detail.milestones.length === 0 ? (
                    <p className="sb-settings-help" style={{ margin: 0 }}>No milestones yet.</p>
                  ) : (
                    <div className="sb-settings-list">
                      {detail.milestones.map((m) => (
                        <div key={m.id} className="sb-update-card">
                          <div className="sb-update-card-head">
                            <Milestone size={14} />
                            <strong>{m.title}</strong>
                            <select
                              className="sb-input"
                              style={{ width: 140, marginLeft: "auto" }}
                              aria-label={`Status for milestone ${m.title}`}
                              value={m.status}
                              onChange={async (e) => {
                                setBusy(true);
                                setError(null);
                                try {
                                  await ipc.projectsUpdateMilestoneStatus(m.id, e.target.value, epoch);
                                  if (selectedId) await loadDetail(selectedId);
                                } catch (err) {
                                  setError(String(err));
                                } finally {
                                  setBusy(false);
                                }
                              }}
                            >
                              <option value="planned">planned</option>
                              <option value="in_progress">in_progress</option>
                              <option value="completed">completed</option>
                              <option value="cancelled">cancelled</option>
                            </select>
                            {m.targetDate && <span className="sb-mono-path">due {m.targetDate}</span>}
                          </div>
                          {m.completionCriteria && <p>{m.completionCriteria}</p>}
                          <span className="sb-mono-path">{m.updatedBy}</span>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              )}

              {detailTab === "decisions" && (
                <div className="sb-settings-stack">
                  <form onSubmit={(e) => void handleRecordDecision(e)} className="sb-settings-stack">
                    <div className="sb-dash-layout">
                      <input
                        className="sb-input"
                        placeholder="Decision title"
                        value={newDecTitle}
                        onChange={(e) => setNewDecTitle(e.target.value)}
                      />
                      <input
                        className="sb-input"
                        placeholder="Decision made"
                        value={newDecText}
                        onChange={(e) => setNewDecText(e.target.value)}
                      />
                    </div>
                    <input
                      className="sb-input"
                      placeholder="Rationale"
                      value={newDecRationale}
                      onChange={(e) => setNewDecRationale(e.target.value)}
                    />
                    <div>
                      <button type="submit" className="sb-btn sb-btn-primary" disabled={busy}>
                        Record decision
                      </button>
                    </div>
                  </form>
                  {detail.decisions.length === 0 ? (
                    <p className="sb-settings-help" style={{ margin: 0 }}>No decisions recorded yet.</p>
                  ) : (
                    <div className="sb-settings-list">
                      {detail.decisions.map((d) => (
                        <div key={d.id} className="sb-update-card">
                          <div className="sb-update-card-head">
                            <strong>{d.title}</strong>
                            <span className="sb-dash-usecase-pill">{d.status ?? "active"}</span>
                            <span className="sb-mono-path">
                              {d.author} · {new Date(d.tsMs).toLocaleString()}
                            </span>
                            {(d.status ?? "active") === "active" && (
                              <button
                                type="button"
                                className="sb-btn"
                                style={{ marginLeft: "auto" }}
                                onClick={() => setSupersedeTargetId(supersedeTargetId === d.id ? null : d.id)}
                              >
                                {supersedeTargetId === d.id ? "Cancel" : "Supersede"}
                              </button>
                            )}
                          </div>
                          {d.supersedesId && (
                            <div className="sb-mono-path">Supersedes decision {d.supersedesId.slice(0, 8)}</div>
                          )}
                          {d.supersededById && (
                            <div className="sb-mono-path">Superseded by {d.supersededById.slice(0, 8)}</div>
                          )}
                          <p><strong>Decision:</strong> {d.decision}</p>
                          <p><strong>Rationale:</strong> {d.rationale}</p>
                          {d.alternatives && <p><strong>Alternatives:</strong> {d.alternatives}</p>}
                          {supersedeTargetId === d.id && (
                            <form
                              className="sb-settings-stack"
                              style={{ marginTop: 8 }}
                              onSubmit={async (e) => {
                                e.preventDefault();
                                if (!newDecTitle.trim() || !newDecText.trim()) return;
                                setBusy(true);
                                setError(null);
                                try {
                                  await ipc.projectsSupersedeDecision(
                                    d.id,
                                    newDecTitle.trim(),
                                    newDecText.trim(),
                                    newDecRationale.trim(),
                                    null,
                                    null,
                                    epoch
                                  );
                                  setSupersedeTargetId(null);
                                  setNewDecTitle("");
                                  setNewDecText("");
                                  setNewDecRationale("");
                                  if (selectedId) await loadDetail(selectedId);
                                } catch (err) {
                                  setError(String(err));
                                } finally {
                                  setBusy(false);
                                }
                              }}
                            >
                              <div className="sb-mono-path">
                                Enter replacement title, decision, and rationale in the form above, then confirm:
                              </div>
                              <button type="submit" className="sb-btn sb-btn-primary" disabled={busy}>
                                Confirm supersede
                              </button>
                            </form>
                          )}
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              )}

              {detailTab === "handoffs" && (
                <div className="sb-settings-stack">
                  {detail.latestHandoff ? (
                    <div className="sb-update-card">
                      <div className="sb-update-card-head">
                        <Bot size={14} />
                        <strong>Latest Session Handoff</strong>
                        <span className="sb-mono-path">
                          {detail.latestHandoff.actor} · session {detail.latestHandoff.sessionId}
                        </span>
                      </div>
                      <p><strong>State:</strong> {detail.latestHandoff.currentState}</p>
                      {detail.latestHandoff.nextSteps.length > 0 && (
                        <p><strong>Next steps:</strong> {detail.latestHandoff.nextSteps.join(" · ")}</p>
                      )}
                      {detail.latestHandoff.unresolvedIssues.length > 0 && (
                        <p><strong>Unresolved:</strong> {detail.latestHandoff.unresolvedIssues.join(" · ")}</p>
                      )}
                    </div>
                  ) : (
                    <p className="sb-settings-help" style={{ margin: 0 }}>No session handoffs yet.</p>
                  )}
                  {handoffHistory.length > 1 && (
                    <div className="sb-settings-list">
                      {handoffHistory.slice(1).map((h) => (
                        <div key={h.id} className="sb-update-card">
                          <div className="sb-update-card-head">
                            <Bot size={14} />
                            <span className="sb-mono-path">
                              {h.actor} · session {h.sessionId} · {new Date(h.tsMs).toLocaleString()}
                            </span>
                          </div>
                          <p><strong>State:</strong> {h.currentState}</p>
                        </div>
                      ))}
                    </div>
                  )}
                  <form onSubmit={(e) => void handleCreateHandoff(e)} className="sb-settings-stack">
                    <input
                      className="sb-input"
                      placeholder="Current project state summary..."
                      value={newHandoffState}
                      onChange={(e) => setNewHandoffState(e.target.value)}
                    />
                    <textarea
                      className="sb-textarea"
                      rows={2}
                      placeholder="Next steps (one per line)"
                      value={newHandoffNext}
                      onChange={(e) => setNewHandoffNext(e.target.value)}
                    />
                    <div>
                      <button type="submit" className="sb-btn sb-btn-primary" disabled={busy}>
                        Create handoff
                      </button>
                    </div>
                  </form>
                </div>
              )}

              {detailTab === "timeline" && (
                <div className="sb-settings-stack">
                  <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                    {(
                      [
                        "all",
                        "desktop",
                        "external",
                        "mcp",
                        "cli",
                        "unknown",
                        "progress",
                        "audit",
                      ] as const
                    ).map((f) => (
                      <button
                        key={f}
                        type="button"
                        className={`sb-btn${timelineFilter === f ? " sb-btn-primary" : ""}`}
                        style={{ height: 28, padding: "0 10px", fontSize: 12, borderRadius: 999 }}
                        onClick={() => setTimelineFilter(f)}
                      >
                        {f}
                      </button>
                    ))}
                  </div>
                  {timelineItems.length === 0 ? (
                    <p className="sb-settings-help" style={{ margin: 0 }}>
                      No project-scoped activity matching this filter.
                    </p>
                  ) : (
                    <div className="sb-settings-list">
                      {timelineItems.map((item) => (
                        <div key={item.key} className="sb-update-card">
                          <div className="sb-update-card-head">
                            <Activity size={13} />
                            <span className="sb-dash-usecase-pill">{item.source}</span>
                            <span className="sb-dash-usecase-pill">{item.transport}</span>
                            <span className="sb-dash-usecase-pill">{item.actor}</span>
                            <span className="sb-dash-usecase-pill">{item.outcome}</span>
                            <span className="sb-mono-path">{new Date(item.tsMs).toLocaleString()}</span>
                          </div>
                          <p style={{ margin: 0 }}>
                            <strong>{item.category}:</strong> {item.summary}
                          </p>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              )}
            </>
          )}
        </section>
      </div>

      <SyncPanel />

      <section className="sb-dash-section" aria-label="Workspace-wide audit activity">
        <div className="sb-dash-section-head">
          <div>
            <h3 style={{ margin: 0 }}>Workspace Activity</h3>
            <p className="sb-settings-help" style={{ margin: 0 }}>
              Workspace-wide audit entries across all accessible folders and unassociated operations.
            </p>
          </div>
          <span className="sb-dash-usecase-pill">{workspaceAuditLogs.length} events</span>
        </div>
        {workspaceAuditLogs.length === 0 ? (
          <p className="sb-settings-help" style={{ margin: 0 }}>
            No workspace audit entries yet.
          </p>
        ) : (
          <div className="sb-settings-list">
            {workspaceAuditLogs.slice(0, 20).map((log) => (
              <div key={`ws-audit-${log.id}`} className="sb-update-card">
                <div className="sb-update-card-head">
                  <Activity size={13} />
                  <span className="sb-dash-usecase-pill">
                    {resolveTransport(log.transport, log.actor)}
                  </span>
                  <span className="sb-dash-usecase-pill">{log.actor}</span>
                  <span className="sb-dash-usecase-pill">
                    {log.decision === "deny" ? "denied" : log.outcome}
                  </span>
                  <span className="sb-mono-path">{new Date(log.tsMs).toLocaleString()}</span>
                </div>
                <p style={{ margin: 0 }}>
                  <strong>
                    {log.module}:{log.action}:
                  </strong>{" "}
                  {log.targetPath ? `${log.action} → ${log.targetPath}` : log.action}
                </p>
              </div>
            ))}
          </div>
        )}
      </section>
    </div>
  );
};
