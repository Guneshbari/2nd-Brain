import React, { useEffect, useMemo, useState } from "react";
import { FileText, Folder, Hash, Link2, Plus, Sparkles } from "lucide-react";
import { ipc } from "../api/ipc";
import { useAppState } from "../state/appStore";

export type DashboardCategory = "All styles" | "Minimal" | "Workspace OS" | "Colorful" | "Dark";

export interface BuiltInDashboardDef {
  id: string;
  name: string;
  category: Exclude<DashboardCategory, "All styles">;
  description: string;
  surface: string;
  accent: string;
  bars: string[];
}

export const BUILT_IN_DASHBOARDS: BuiltInDashboardDef[] = [
  {
    id: "overview-pulse",
    name: "Overview Pulse",
    category: "Minimal",
    description: "Clean KPI summary, recent notes, and folder breakdown.",
    surface: "#f8fafc",
    accent: "#3b82f6",
    bars: ["#3b82f6", "#60a5fa", "#93c5fd", "#2563eb"],
  },
  {
    id: "knowledge-os",
    name: "Knowledge OS",
    category: "Workspace OS",
    description: "Mission-control dark cockpit with quick actions and health.",
    surface: "#0d1117",
    accent: "#5260e6",
    bars: ["#5260e6", "#34d399", "#38bdf8", "#a78bfa"],
  },
  {
    id: "analytics-pro",
    name: "Analytics Pro",
    category: "Colorful",
    description: "Vibrant multi-metric cards with link and tag distribution.",
    surface: "#ffffff",
    accent: "#059669",
    bars: ["#059669", "#f59e0b", "#ec4899", "#3b82f6"],
  },
  {
    id: "focus-studio",
    name: "Focus Studio",
    category: "Minimal",
    description: "Calm writer layout centered on active drafts and tags.",
    surface: "#fefdf8",
    accent: "#d97706",
    bars: ["#d97706", "#f59e0b", "#84cc16", "#78716c"],
  },
  {
    id: "midnight-deck",
    name: "Midnight Deck",
    category: "Dark",
    description: "High-contrast dark command deck for deep vault overview.",
    surface: "#121318",
    accent: "#a855f7",
    bars: ["#a855f7", "#ec4899", "#22d3ee", "#10b981"],
  },
  {
    id: "project-hub",
    name: "Project Hub",
    category: "Colorful",
    description: "Folder-grouped workspace cards for fast note navigation.",
    surface: "#f3f6fb",
    accent: "#0891b2",
    bars: ["#0891b2", "#6366f1", "#10b981", "#f43f5e"],
  },
];

const ACTIVE_DASH_KEY = "sb.activeDashboard.v1";

export function getActiveDashboardId(): string {
  try {
    const saved = localStorage.getItem(ACTIVE_DASH_KEY);
    if (saved && BUILT_IN_DASHBOARDS.some((d) => d.id === saved)) return saved;
  } catch {
    // ignore
  }
  return BUILT_IN_DASHBOARDS[0].id;
}

export function setActiveDashboardId(id: string): void {
  try {
    localStorage.setItem(ACTIVE_DASH_KEY, id);
  } catch {
    // ignore
  }
}

export const DashboardThumbnail: React.FC<{ dash: BuiltInDashboardDef }> = ({ dash }) => {
  const isDark = dash.category === "Dark" || dash.category === "Workspace OS";
  const cardBg = isDark ? "rgba(255,255,255,0.06)" : "rgba(15,23,42,0.05)";
  const lineBg = isDark ? "rgba(255,255,255,0.16)" : "rgba(15,23,42,0.14)";
  return (
    <div className="sb-dash-thumb" style={{ background: dash.surface }}>
      <div className="sb-dash-thumb-row">
        {dash.bars.slice(0, 3).map((c, i) => (
          <div key={i} className="sb-dash-thumb-kpi" style={{ background: cardBg }}>
            <span className="sb-dash-thumb-dot" style={{ background: c }} />
            <span className="sb-dash-thumb-line" style={{ background: lineBg }} />
          </div>
        ))}
      </div>
      <div className="sb-dash-thumb-main" style={{ background: cardBg }}>
        <div className="sb-dash-thumb-bars">
          {dash.bars.map((c, i) => (
            <span
              key={i}
              style={{
                background: c,
                height: `${38 + ((i * 19 + dash.name.length * 7) % 52)}%`,
              }}
            />
          ))}
        </div>
        <div className="sb-dash-thumb-side">
          <span style={{ background: lineBg }} />
          <span style={{ background: lineBg, width: "75%" }} />
          <span style={{ background: lineBg, width: "58%" }} />
        </div>
      </div>
    </div>
  );
};

interface VaultStatsLite {
  notes?: { count?: number };
  links?: number;
  brokenLinks?: number;
  tags?: number;
  attachments?: { count?: number };
}

export const BuiltInDashboardView: React.FC = () => {
  const { vault, tree, selectFile, createNoteInVault, setShowVaultSettings } = useAppState();
  const [activeId, setActiveId] = useState<string>(getActiveDashboardId);
  const [stats, setStats] = useState<VaultStatsLite | null>(null);
  const [tags, setTags] = useState<string[]>([]);

  const dash = useMemo(
    () => BUILT_IN_DASHBOARDS.find((d) => d.id === activeId) ?? BUILT_IN_DASHBOARDS[0],
    [activeId]
  );

  useEffect(() => {
    setActiveId(getActiveDashboardId());
  }, [vault?.path]);

  useEffect(() => {
    if (!vault) return;
    const epoch = vault.epoch ?? null;
    void Promise.all([
      ipc.vaultStats([], null, epoch).catch(() => null),
      ipc.listTags(epoch).catch(() => []),
    ]).then(([st, tg]) => {
      setStats((st ?? null) as VaultStatsLite | null);
      setTags(Array.isArray(tg) ? tg.slice(0, 12) : []);
    });
  }, [vault]);

  const notes = useMemo(() => tree.filter((e) => !e.isDir), [tree]);
  const folders = useMemo(() => {
    const map = new Map<string, typeof notes>();
    for (const n of notes) {
      const top = n.path.includes("/") ? n.path.split("/")[0] : "Root";
      const list = map.get(top) ?? [];
      list.push(n);
      map.set(top, list);
    }
    return Array.from(map.entries()).sort((a, b) => b[1].length - a[1].length);
  }, [notes]);

  const maxFolderCount = Math.max(1, ...folders.map(([, list]) => list.length));

  return (
    <div className="sb-page" style={{ maxWidth: 1080 }}>
      <div className="sb-page-header">
        <div>
          <h2 className="sb-page-title" style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <Sparkles size={20} style={{ color: dash.accent }} />
            {dash.name}
          </h2>
          <p className="sb-page-subtitle">{dash.description}</p>
        </div>
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          <button
            type="button"
            className="sb-btn"
            onClick={() => setShowVaultSettings(true, "dashboards")}
          >
            Switch template
          </button>
          <button
            type="button"
            className="sb-btn sb-btn-primary"
            onClick={() => void createNoteInVault("", `Note ${notes.length + 1}`)}
          >
            <Plus size={14} /> New note
          </button>
        </div>
      </div>

      <div className="sb-dash-kpis">
        {[
          { label: "Notes", val: stats?.notes?.count ?? notes.length, Icon: FileText, color: dash.bars[0] },
          { label: "Links", val: stats?.links ?? 0, Icon: Link2, color: dash.bars[1] },
          { label: "Tags", val: stats?.tags ?? tags.length, Icon: Hash, color: dash.bars[2] },
          { label: "Folders", val: folders.length, Icon: Folder, color: dash.bars[3] },
        ].map(({ label, val, Icon, color }) => (
          <div key={label} className="sb-dash-kpi-card" style={{ borderTop: `3px solid ${color}` }}>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", color: "var(--sb-muted)", fontSize: 13 }}>
              <span>{label}</span>
              <Icon size={15} style={{ color }} />
            </div>
            <strong style={{ fontSize: 28, fontVariantNumeric: "tabular-nums" }}>{val}</strong>
          </div>
        ))}
      </div>

      <div className="sb-dash-layout">
        <section className="sb-dash-section">
          <div className="sb-section-label" style={{ marginBottom: 10 }}>
            Folder Distribution
          </div>
          {folders.length === 0 ? (
            <p className="sb-settings-help">No notes in this vault yet.</p>
          ) : (
            <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
              {folders.slice(0, 6).map(([name, list], idx) => (
                <div key={name} style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                  <div style={{ display: "flex", justifyContent: "space-between", fontSize: 13.5 }}>
                    <strong>{name}</strong>
                    <span style={{ color: "var(--sb-muted)" }}>{list.length}</span>
                  </div>
                  <div className="sb-dash-bar-track">
                    <div
                      className="sb-dash-bar-fill"
                      style={{
                        width: `${(list.length / maxFolderCount) * 100}%`,
                        background: dash.bars[idx % dash.bars.length],
                      }}
                    />
                  </div>
                </div>
              ))}
            </div>
          )}
        </section>

        <section className="sb-dash-section">
          <div className="sb-section-label" style={{ marginBottom: 10 }}>
            Quick Open Notes
          </div>
          <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
            {notes.slice(0, 6).map((n) => (
              <button
                key={n.path}
                type="button"
                className="sb-settings-row"
                style={{ width: "100%", cursor: "pointer", textAlign: "left" }}
                onClick={() => void selectFile(n)}
              >
                <span style={{ fontSize: 14, fontWeight: 500, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                  {(n.name || n.path).replace(/\.(md|markdown)$/i, "")}
                </span>
                <span style={{ fontSize: 12, color: "var(--sb-muted)", flexShrink: 0 }}>Open →</span>
              </button>
            ))}
          </div>
        </section>
      </div>
    </div>
  );
};
