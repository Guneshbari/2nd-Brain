import React, { useCallback, useEffect, useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  Info,
  ListTodo,
  Megaphone,
  RefreshCw,
  RotateCcw,
  Trash2,
  X,
} from "lucide-react";
import { ipc } from "../api/ipc";
import {
  clearWorkspaceUpdates,
  formatUpdateTime,
  loadWorkspaceUpdates,
  recordWorkspaceUpdate,
  WORKSPACE_UPDATE_EVENT,
  type WorkspaceUpdateEntry,
} from "../lib/workspaceUpdates";

interface TrashCopyItem {
  stamp: string;
  relPath: string;
}

interface VaultStatsNotice {
  notes?: { count?: number };
  links?: number;
  brokenLinks?: number;
  tags?: number;
  activity?: {
    modifiedLast7d?: number;
    modifiedLast30d?: number;
  };
}

interface ActivitySidebarProps {
  epoch: number | null;
  vaultPath?: string | null;
  onClose: () => void;
  onOpenTrash: () => void;
  onOpenGraph?: () => void;
  onOpenDashboards?: () => void;
  onRestored?: () => void | Promise<void>;
}

export const ActivitySidebar: React.FC<ActivitySidebarProps> = ({
  epoch,
  vaultPath,
  onClose,
  onOpenTrash,
  onOpenGraph,
  onOpenDashboards,
  onRestored,
}) => {
  const [tab, setTab] = useState<"activity" | "updates">("activity");
  const [items, setItems] = useState<TrashCopyItem[]>([]);
  const [stats, setStats] = useState<VaultStatsNotice | null>(null);
  const [updates, setUpdates] = useState<WorkspaceUpdateEntry[]>(() =>
    loadWorkspaceUpdates(vaultPath)
  );
  const [refreshing, setRefreshing] = useState(false);
  const [notice, setNotice] = useState<{ text: string; ok: boolean } | null>(null);

  const loadData = useCallback(async () => {
    setRefreshing(true);
    try {
      const [trashRows, st] = await Promise.all([
        ipc.listTrashCopies(epoch).catch(() => []),
        ipc.vaultStats([], null, epoch).catch(() => null),
      ]);
      setItems(Array.isArray(trashRows) ? (trashRows as TrashCopyItem[]) : []);
      setStats((st ?? null) as VaultStatsNotice | null);
    } finally {
      setRefreshing(false);
    }
  }, [epoch]);

  useEffect(() => {
    void loadData();
  }, [loadData]);

  useEffect(() => {
    setUpdates(loadWorkspaceUpdates(vaultPath));
    const onUpdate = () => setUpdates(loadWorkspaceUpdates(vaultPath));
    window.addEventListener(WORKSPACE_UPDATE_EVENT, onUpdate);
    return () => window.removeEventListener(WORKSPACE_UPDATE_EVENT, onUpdate);
  }, [vaultPath]);

  const noteCount = stats?.notes?.count ?? 0;
  const brokenLinks = stats?.brokenLinks ?? 0;
  const modified7d = stats?.activity?.modifiedLast7d ?? 0;
  const modified30d = stats?.activity?.modifiedLast30d ?? 0;

  const systemNotices: Array<{
    id: string;
    kind: "warning" | "info" | "success";
    title: string;
    detail: string;
    actionLabel?: string;
    onAction?: () => void;
  }> = [];

  if (stats !== null && noteCount === 0) {
    systemNotices.push({
      id: "empty-vault",
      kind: "info",
      title: "Vault is empty",
      detail: "Create a note or generate sample data to populate charts and links.",
      actionLabel: onOpenDashboards ? "Open Dashboards" : undefined,
      onAction: onOpenDashboards,
    });
  }

  if (brokenLinks > 0) {
    systemNotices.push({
      id: "broken-links",
      kind: "warning",
      title: `${brokenLinks} unresolved ${brokenLinks === 1 ? "link" : "links"}`,
      detail: "Some wikilinks point to missing notes in this vault.",
      actionLabel: onOpenGraph ? "Inspect Graph" : undefined,
      onAction: onOpenGraph,
    });
  }

  if (items.length > 0) {
    systemNotices.push({
      id: "trash-copies",
      kind: "info",
      title: `${items.length} recovery ${items.length === 1 ? "copy" : "copies"} in Trash`,
      detail: "Deleted notes can be previewed or restored anytime.",
      actionLabel: "Open Trash",
      onAction: onOpenTrash,
    });
  }

  if (stats !== null && noteCount > 0) {
    systemNotices.push({
      id: "workspace-summary",
      kind: brokenLinks === 0 ? "success" : "info",
      title: brokenLinks === 0 ? "Workspace looks healthy" : "Local workspace summary",
      detail: `${noteCount} notes · ${modified7d} updated in 7d · ${modified30d} in 30d`,
    });
  }

  const hasAnyUpdate = systemNotices.length > 0 || updates.length > 0;

  return (
    <aside className="sb-right-panel sb-activity-panel" aria-label="Activity sidebar">
      <div className="sb-activity-head">
        <div className="sb-activity-tabs" role="tablist" aria-label="Activity panels">
          <button
            type="button"
            role="tab"
            aria-selected={tab === "activity"}
            aria-label="Activity"
            title="Activity"
            className={`sb-activity-tab${tab === "activity" ? " active" : ""}`}
            onClick={() => setTab("activity")}
          >
            <ListTodo size={16} />
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === "updates"}
            aria-label="Updates"
            title="Updates"
            className={`sb-activity-tab${tab === "updates" ? " active" : ""}`}
            onClick={() => setTab("updates")}
          >
            <Megaphone size={16} />
          </button>
        </div>

        <h2 className="sb-activity-title">{tab === "activity" ? "Activity" : "Updates"}</h2>

        <button
          type="button"
          className="sb-icon-btn sb-icon-btn-sm"
          aria-label="Refresh sidebar"
          title="Refresh"
          onClick={() => void loadData()}
          disabled={refreshing}
        >
          <RefreshCw size={14} className={refreshing ? "sb-spin" : undefined} />
        </button>

        <button
          type="button"
          className="sb-icon-btn sb-dialog-close"
          aria-label="Close activity sidebar"
          title="Close activity sidebar"
          onClick={onClose}
        >
          <X size={16} />
        </button>
      </div>

      <div className="sb-activity-body">
        {tab === "activity" ? (
          items.length === 0 ? (
            <div className="sb-activity-empty">
              <ListTodo size={28} strokeWidth={1.6} className="sb-activity-empty-icon" />
              <strong>No activity yet.</strong>
              <p>Deleted notes and recovery copies will appear here.</p>
            </div>
          ) : (
            <div className="sb-activity-list">
              <div className="sb-activity-list-head">
                <span className="sb-section-label">Recovery copies ({items.length})</span>
                <button type="button" className="sb-home-link" onClick={onOpenTrash}>
                  Open Trash
                </button>
              </div>
              {notice && (
                <div
                  className={notice.ok ? "sb-success-banner" : "sb-error-banner"}
                  style={{ marginBottom: 8 }}
                >
                  {notice.text}
                </div>
              )}
              {items.slice(0, 30).map((item) => (
                <div key={`${item.stamp}/${item.relPath}`} className="sb-activity-item">
                  <button
                    type="button"
                    className="sb-activity-item-main"
                    onClick={onOpenTrash}
                  >
                    <Trash2 size={14} style={{ flexShrink: 0, opacity: 0.7 }} />
                    <span className="sb-activity-item-meta">
                      <span className="sb-activity-item-path">{item.relPath}</span>
                      <span className="sb-activity-item-stamp">{item.stamp}</span>
                    </span>
                  </button>
                  <button
                    type="button"
                    className="sb-icon-btn sb-activity-restore-btn"
                    aria-label={`Restore ${item.relPath}`}
                    title={`Restore ${item.relPath}`}
                    onClick={async () => {
                      setNotice(null);
                      try {
                        const restored = await ipc.restoreTrashCopy(
                          item.stamp,
                          item.relPath,
                          epoch
                        );
                        setItems((prev) =>
                          prev.filter(
                            (x) => !(x.stamp === item.stamp && x.relPath === item.relPath)
                          )
                        );
                        await onRestored?.();
                        recordWorkspaceUpdate(
                          {
                            kind: "success",
                            title: "Note restored",
                            detail: `Restored "${restored}" from Trash.`,
                          },
                          vaultPath
                        );
                        setNotice({ text: `Restored "${restored}".`, ok: true });
                      } catch (err) {
                        setNotice({ text: String(err), ok: false });
                      }
                    }}
                  >
                    <RotateCcw size={14} />
                  </button>
                </div>
              ))}
            </div>
          )
        ) : !hasAnyUpdate ? (
          <div className="sb-activity-empty">
            <Megaphone size={28} strokeWidth={1.6} className="sb-activity-empty-icon" />
            <strong>No updates yet.</strong>
            <p>Local workspace notices will appear here.</p>
          </div>
        ) : (
          <div className="sb-activity-list">
            {systemNotices.length > 0 && (
              <>
                <div className="sb-activity-list-head">
                  <span className="sb-section-label">Workspace status</span>
                </div>
                {systemNotices.map((n) => (
                  <div key={n.id} className={`sb-update-card is-${n.kind}`}>
                    <div className="sb-update-card-head">
                      {n.kind === "warning" ? (
                        <AlertTriangle size={15} />
                      ) : n.kind === "success" ? (
                        <CheckCircle2 size={15} />
                      ) : (
                        <Info size={15} />
                      )}
                      <strong>{n.title}</strong>
                    </div>
                    <p>{n.detail}</p>
                    {n.actionLabel && n.onAction && (
                      <button
                        type="button"
                        className="sb-btn"
                        style={{ height: 30, fontSize: "var(--sb-text-xs)", alignSelf: "flex-start" }}
                        onClick={n.onAction}
                      >
                        {n.actionLabel}
                      </button>
                    )}
                  </div>
                ))}
              </>
            )}

            {updates.length > 0 && (
              <>
                <div className="sb-activity-list-head" style={{ marginTop: 10 }}>
                  <span className="sb-section-label">Recent events ({updates.length})</span>
                  <button
                    type="button"
                    className="sb-home-link"
                    onClick={() => clearWorkspaceUpdates(vaultPath)}
                  >
                    Clear
                  </button>
                </div>
                {updates.map((u) => (
                  <div key={u.id} className={`sb-update-card is-${u.kind}`}>
                    <div className="sb-update-card-head">
                      <strong>{u.title}</strong>
                      <span className="sb-update-time">{formatUpdateTime(u.timestamp)}</span>
                    </div>
                    <p>{u.detail}</p>
                  </div>
                ))}
              </>
            )}
          </div>
        )}
      </div>
    </aside>
  );
};
