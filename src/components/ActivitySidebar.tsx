import React, { useEffect, useState } from "react";
import { ListTodo, Megaphone, RotateCcw, Trash2, X } from "lucide-react";
import { ipc } from "../api/ipc";

interface TrashCopyItem {
  stamp: string;
  relPath: string;
}

interface ActivitySidebarProps {
  epoch: number | null;
  onClose: () => void;
  onOpenTrash: () => void;
  onRestored?: () => void | Promise<void>;
}

export const ActivitySidebar: React.FC<ActivitySidebarProps> = ({
  epoch,
  onClose,
  onOpenTrash,
  onRestored,
}) => {
  const [tab, setTab] = useState<"activity" | "updates">("activity");
  const [items, setItems] = useState<TrashCopyItem[]>([]);
  const [notice, setNotice] = useState<{ text: string; ok: boolean } | null>(null);

  useEffect(() => {
    let cancelled = false;
    ipc
      .listTrashCopies(epoch)
      .then((rows) => {
        if (!cancelled) {
          setItems(Array.isArray(rows) ? (rows as TrashCopyItem[]) : []);
        }
      })
      .catch(() => {
        if (!cancelled) setItems([]);
      });
    return () => {
      cancelled = true;
    };
  }, [epoch]);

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
        ) : (
          <div className="sb-activity-empty">
            <Megaphone size={28} strokeWidth={1.6} className="sb-activity-empty-icon" />
            <strong>No updates yet.</strong>
            <p>Local workspace notices will appear here.</p>
          </div>
        )}
      </div>
    </aside>
  );
};
