import React, { useEffect, useMemo, useState } from "react";
import {
  Activity,
  CheckCircle2,
  Database,
  FileText,
  Folder,
  Hash,
  Link2,
  Plus,
  Sparkles,
} from "lucide-react";
import { ipc } from "../api/ipc";
import { seedSampleDashboardData } from "../lib/sampleDashboardData";
import { useAppState } from "../state/appStore";

export type DashboardCategory = "All styles" | "Minimal" | "Workspace OS" | "Colorful" | "Dark";

export interface BuiltInDashboardDef {
  id: string;
  name: string;
  category: Exclude<DashboardCategory, "All styles">;
  description: string;
  surface: string;
  cardBg: string;
  accent: string;
  isDark: boolean;
  bars: string[];
  layout: "analytics" | "cockpit" | "editorial" | "colorful" | "deck" | "hub";
}

export const BUILT_IN_DASHBOARDS: BuiltInDashboardDef[] = [
  {
    id: "overview-pulse",
    name: "Overview Pulse",
    category: "Minimal",
    description: "Clean KPI cards, weekly activity area chart, and folder distribution.",
    surface: "#f8fafc",
    cardBg: "#ffffff",
    accent: "#3b82f6",
    isDark: false,
    bars: ["#3b82f6", "#10b981", "#f59e0b", "#6366f1"],
    layout: "analytics",
  },
  {
    id: "knowledge-os",
    name: "Knowledge OS",
    category: "Workspace OS",
    description: "Dark mission-control cockpit with activity trend, health gauge, and quick actions.",
    surface: "#0d1117",
    cardBg: "#161b22",
    accent: "#5260e6",
    isDark: true,
    bars: ["#5260e6", "#34d399", "#38bdf8", "#a78bfa"],
    layout: "cockpit",
  },
  {
    id: "analytics-pro",
    name: "Analytics Pro",
    category: "Colorful",
    description: "Vibrant multi-color KPI banners with knowledge donut and bar visualizations.",
    surface: "#ffffff",
    cardBg: "#f8fafc",
    accent: "#059669",
    isDark: false,
    bars: ["#2563eb", "#10b981", "#f59e0b", "#ef4444"],
    layout: "colorful",
  },
  {
    id: "focus-studio",
    name: "Focus Studio",
    category: "Minimal",
    description: "Warm editorial layout focused on writing cadence, tags, and recent notes.",
    surface: "#fdfbf7",
    cardBg: "#ffffff",
    accent: "#d97706",
    isDark: false,
    bars: ["#d97706", "#059669", "#0891b2", "#78716c"],
    layout: "editorial",
  },
  {
    id: "midnight-deck",
    name: "Midnight Deck",
    category: "Dark",
    description: "High-contrast dark command deck for deep link, tag, and storage insights.",
    surface: "#121318",
    cardBg: "#1b1d24",
    accent: "#a855f7",
    isDark: true,
    bars: ["#a855f7", "#ec4899", "#22d3ee", "#10b981"],
    layout: "deck",
  },
  {
    id: "project-hub",
    name: "Project Hub",
    category: "Colorful",
    description: "Folder-grouped workspace cards with note counts and one-click note creation.",
    surface: "#f3f6fb",
    cardBg: "#ffffff",
    accent: "#0891b2",
    isDark: false,
    bars: ["#0891b2", "#6366f1", "#10b981", "#f43f5e"],
    layout: "hub",
  },
];

const ACTIVE_DASH_KEY = "sb.activeDashboard.v1";

export const DASHBOARD_CHANGE_EVENT = "sb-dashboard-changed";

export function getPinnedDashboardId(): string | null {
  try {
    const saved = localStorage.getItem(ACTIVE_DASH_KEY);
    if (saved && BUILT_IN_DASHBOARDS.some((d) => d.id === saved)) return saved;
  } catch {
    // ignore
  }
  return null;
}

export function getActiveDashboardId(): string {
  return getPinnedDashboardId() ?? BUILT_IN_DASHBOARDS[0].id;
}

export function setActiveDashboardId(id: string): void {
  try {
    localStorage.setItem(ACTIVE_DASH_KEY, id);
  } catch {
    // ignore
  }
  if (typeof window !== "undefined") {
    window.dispatchEvent(new CustomEvent(DASHBOARD_CHANGE_EVENT, { detail: id }));
  }
}

export function clearActiveDashboardId(): void {
  try {
    localStorage.removeItem(ACTIVE_DASH_KEY);
  } catch {
    // ignore
  }
  if (typeof window !== "undefined") {
    window.dispatchEvent(new CustomEvent(DASHBOARD_CHANGE_EVENT, { detail: null }));
  }
}

export const DashboardThumbnail: React.FC<{ dash: BuiltInDashboardDef }> = ({ dash }) => {
  const muted = dash.isDark ? "rgba(255,255,255,0.14)" : "rgba(15,23,42,0.10)";
  const panel = dash.isDark ? "rgba(255,255,255,0.06)" : "rgba(15,23,42,0.045)";
  const isColorful = dash.layout === "colorful";
  return (
    <div className="sb-dash-thumb" style={{ background: dash.surface }}>
      <div className="sb-dash-thumb-row">
        {dash.bars.slice(0, 4).map((c, i) => (
          <div
            key={i}
            className="sb-dash-thumb-kpi"
            style={{ background: isColorful ? c : panel }}
          >
            <span
              className="sb-dash-thumb-dot"
              style={{ background: isColorful ? "rgba(255,255,255,0.85)" : c }}
            />
            <span
              className="sb-dash-thumb-line"
              style={{ background: isColorful ? "rgba(255,255,255,0.55)" : muted }}
            />
          </div>
        ))}
      </div>
      <div className="sb-dash-thumb-main" style={{ background: panel }}>
        <svg viewBox="0 0 120 48" style={{ flex: 1, height: "100%" }} aria-hidden="true">
          <path
            d="M4 38 L24 28 L44 32 L64 16 L84 22 L104 10 L116 14 L116 44 L4 44 Z"
            fill={dash.bars[0]}
            fillOpacity="0.22"
          />
          <polyline
            points="4,38 24,28 44,32 64,16 84,22 104,10 116,14"
            fill="none"
            stroke={dash.bars[0]}
            strokeWidth="2.5"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
          <polyline
            points="4,40 24,35 44,30 64,26 84,28 104,18 116,20"
            fill="none"
            stroke={dash.bars[1]}
            strokeWidth="1.8"
            strokeLinecap="round"
            strokeLinejoin="round"
            opacity="0.85"
          />
        </svg>
        <svg viewBox="0 0 44 44" style={{ width: 42, height: 42, flexShrink: 0 }} aria-hidden="true">
          <circle cx="22" cy="22" r="14" fill="none" stroke={muted} strokeWidth="6" />
          <circle
            cx="22"
            cy="22"
            r="14"
            fill="none"
            stroke={dash.bars[0]}
            strokeWidth="6"
            strokeDasharray="46 88"
            transform="rotate(-90 22 22)"
          />
          <circle
            cx="22"
            cy="22"
            r="14"
            fill="none"
            stroke={dash.bars[2]}
            strokeWidth="6"
            strokeDasharray="24 88"
            strokeDashoffset="-46"
            transform="rotate(-90 22 22)"
          />
        </svg>
      </div>
    </div>
  );
};

interface VaultStatsFull {
  notes?: { count?: number; bytes?: number };
  attachments?: { count?: number; bytes?: number };
  otherFiles?: { count?: number; bytes?: number };
  tags?: number;
  links?: number;
  brokenLinks?: number;
  largestNotes?: Array<{ path: string; bytes: number }>;
  activity?: {
    modifiedLast7d?: number;
    modifiedLast30d?: number;
    weeks?: number[];
    days?: number[];
  };
}

const SAMPLE_WEEKS = [2, 5, 4, 7, 6, 9, 8, 12, 10, 14, 13, 18];
const SAMPLE_FOLDERS: Array<[string, number]> = [
  ["Sample Data", 6],
  ["Planning", 4],
  ["Projects", 5],
  ["Knowledge", 7],
];
const SAMPLE_TAGS = ["dashboard", "planning", "project", "reading", "goals", "review", "ideas"];

const ActivityAreaChart: React.FC<{ data: number[]; accent: string; secondary: string }> = ({
  data,
  accent,
  secondary,
}) => {
  const safe = data.length > 0 ? data : SAMPLE_WEEKS;
  const max = Math.max(1, ...safe);
  const w = 480;
  const h = 156;
  const padX = 14;
  const padY = 14;
  const innerW = w - padX * 2;
  const innerH = h - padY * 2;

  const pts = safe.map((v, i) => {
    const x = padX + (safe.length === 1 ? innerW / 2 : (i / (safe.length - 1)) * innerW);
    const y = padY + innerH - (v / max) * innerH;
    return [x, y] as const;
  });
  const line = pts.map(([x, y]) => `${x.toFixed(1)},${y.toFixed(1)}`).join(" ");
  const area = `${padX},${h - padY} ${line} ${w - padX},${h - padY}`;

  return (
    <svg
      viewBox={`0 0 ${w} ${h}`}
      className="sb-dash-svg-chart"
      role="img"
      aria-label="Weekly vault activity chart"
    >
      {[0, 0.25, 0.5, 0.75, 1].map((t) => {
        const y = padY + t * innerH;
        return (
          <line
            key={t}
            x1={padX}
            y1={y}
            x2={w - padX}
            y2={y}
            stroke="currentColor"
            strokeOpacity="0.1"
            strokeWidth="1"
          />
        );
      })}
      <polygon points={area} fill={accent} fillOpacity="0.18" />
      <polyline
        points={line}
        fill="none"
        stroke={accent}
        strokeWidth="3"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      {pts.map(([x, y], i) => (
        <circle
          key={i}
          cx={x}
          cy={y}
          r="3.5"
          fill={i === pts.length - 1 ? secondary : accent}
        >
          <title>{`Week ${i + 1}: ${safe[i]} updates`}</title>
        </circle>
      ))}
    </svg>
  );
};

const DonutChart: React.FC<{
  segments: Array<{ label: string; value: number; color: string }>;
}> = ({ segments }) => {
  const total = Math.max(
    1,
    segments.reduce((acc, s) => acc + s.value, 0)
  );
  const r = 46;
  const circ = 2 * Math.PI * r;
  let offset = 0;

  return (
    <div className="sb-dash-donut-wrap">
      <svg viewBox="0 0 120 120" className="sb-dash-donut-svg" role="img" aria-label="Knowledge composition donut chart">
        <circle
          cx="60"
          cy="60"
          r={r}
          fill="none"
          stroke="currentColor"
          strokeOpacity="0.1"
          strokeWidth="16"
        />
        {segments.map((seg) => {
          const frac = seg.value / total;
          const dash = Math.max(0, frac * circ);
          const curOffset = offset;
          offset += dash;
          return (
            <circle
              key={seg.label}
              cx="60"
              cy="60"
              r={r}
              fill="none"
              stroke={seg.color}
              strokeWidth="16"
              strokeDasharray={`${dash.toFixed(2)} ${circ.toFixed(2)}`}
              strokeDashoffset={(-curOffset).toFixed(2)}
              transform="rotate(-90 60 60)"
            >
              <title>{`${seg.label}: ${seg.value}`}</title>
            </circle>
          );
        })}
        <text
          x="60"
          y="58"
          textAnchor="middle"
          fontSize="20"
          fontWeight="700"
          fill="currentColor"
        >
          {segments.reduce((acc, s) => acc + s.value, 0)}
        </text>
        <text x="60" y="74" textAnchor="middle" fontSize="11" fill="currentColor" opacity="0.65">
          Total
        </text>
      </svg>
      <div className="sb-dash-legend">
        {segments.map((s) => (
          <div key={s.label} className="sb-dash-legend-item">
            <span className="sb-dash-legend-dot" style={{ background: s.color }} />
            <span className="sb-dash-legend-label">{s.label}</span>
            <strong>{s.value}</strong>
          </div>
        ))}
      </div>
    </div>
  );
};

export const BuiltInDashboardView: React.FC = () => {
  const { vault, tree, selectFile, createNoteInVault, refreshTree, setShowVaultSettings } =
    useAppState();
  const [activeId, setActiveId] = useState<string>(getActiveDashboardId);
  const [stats, setStats] = useState<VaultStatsFull | null>(null);
  const [tags, setTags] = useState<string[]>([]);
  const [seeding, setSeeding] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [useSamplePreview, setUseSamplePreview] = useState(false);

  const dash = useMemo(
    () => BUILT_IN_DASHBOARDS.find((d) => d.id === activeId) ?? BUILT_IN_DASHBOARDS[0],
    [activeId]
  );

  const loadStats = async () => {
    if (!vault) return;
    const epoch = vault.epoch ?? null;
    const [st, tg] = await Promise.all([
      ipc.vaultStats([], null, epoch).catch(() => null),
      ipc.listTags(epoch).catch(() => []),
    ]);
    setStats((st ?? null) as VaultStatsFull | null);
    setTags(Array.isArray(tg) ? tg : []);
  };

  useEffect(() => {
    setActiveId(getActiveDashboardId());
  }, [vault?.path]);

  useEffect(() => {
    void loadStats();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [vault, tree.length]);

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

  const hasActivity = (stats?.activity?.weeks ?? []).some((v) => v > 0);
  const showSampleFallback = useSamplePreview || notes.length === 0;

  const weekSeries = showSampleFallback || !hasActivity ? SAMPLE_WEEKS : (stats?.activity?.weeks ?? SAMPLE_WEEKS);
  const folderSeries: Array<[string, number]> = showSampleFallback
    ? SAMPLE_FOLDERS
    : folders.slice(0, 6).map(([name, list]) => [name, list.length]);
  const maxFolderCount = Math.max(1, ...folderSeries.map(([, count]) => count));

  const noteCount = showSampleFallback ? 22 : (stats?.notes?.count ?? notes.length);
  const linkCount = showSampleFallback ? 18 : (stats?.links ?? 0);
  const brokenLinkCount = showSampleFallback ? 1 : (stats?.brokenLinks ?? 0);
  const tagCount = showSampleFallback ? SAMPLE_TAGS.length : (stats?.tags ?? tags.length);
  const attachCount = showSampleFallback ? 4 : (stats?.attachments?.count ?? 0);
  const healthPct =
    linkCount + brokenLinkCount === 0
      ? 100
      : Math.round((linkCount / (linkCount + brokenLinkCount)) * 100);
  const displayTags = showSampleFallback ? SAMPLE_TAGS : tags.slice(0, 12);

  const handleSeedSample = async () => {
    if (!vault || seeding) return;
    setSeeding(true);
    setNotice(null);
    try {
      const created = await seedSampleDashboardData(vault.epoch ?? null);
      await refreshTree();
      await loadStats();
      setUseSamplePreview(false);
      setNotice(
        created > 0
          ? `Added ${created} linked sample notes under "Sample Data/".`
          : 'Sample notes already exist under "Sample Data/".'
      );
    } catch (err) {
      setNotice(`Could not generate sample data: ${String(err)}`);
    } finally {
      setSeeding(false);
    }
  };

  return (
    <div
      className="sb-page sb-dash-page"
      style={{
        maxWidth: 1120,
        ["--dash-accent" as string]: dash.accent,
      }}
    >
      <div className="sb-page-header">
        <div>
          <h2 className="sb-page-title" style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <Sparkles size={22} style={{ color: dash.accent }} />
            {dash.name}
          </h2>
          <p className="sb-page-subtitle">
            {dash.description}
            {(showSampleFallback || !hasActivity) && (
              <span className="sb-dash-sample-pill">
                {showSampleFallback ? "Sample preview" : "Activity preview"}
              </span>
            )}
          </p>
        </div>
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          <button
            type="button"
            className="sb-btn"
            onClick={() => void handleSeedSample()}
            disabled={seeding}
          >
            <Database size={15} /> {seeding ? "Generating..." : "Generate sample data"}
          </button>
          <button
            type="button"
            className="sb-btn"
            onClick={() => setUseSamplePreview((v) => !v)}
          >
            {useSamplePreview ? "Use live data" : "Preview sample"}
          </button>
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
            <Plus size={15} /> New note
          </button>
        </div>
      </div>

      {notice && <div className="sb-success-banner">{notice}</div>}

      <div className="sb-dash-kpis">
        {[
          { label: "Notes", val: noteCount, Icon: FileText, color: dash.bars[0] },
          { label: "Links", val: linkCount, Icon: Link2, color: dash.bars[1] },
          { label: "Tags", val: tagCount, Icon: Hash, color: dash.bars[2] },
          { label: "Link Health", val: `${healthPct}%`, Icon: CheckCircle2, color: dash.bars[3] },
        ].map(({ label, val, Icon, color }) => (
          <div
            key={label}
            className={`sb-dash-kpi-card${dash.layout === "colorful" ? " is-colorful" : ""}`}
            style={
              dash.layout === "colorful"
                ? { background: color, color: "#ffffff", borderColor: "transparent" }
                : { borderTop: `3px solid ${color}` }
            }
          >
            <div
              style={{
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                color: dash.layout === "colorful" ? "rgba(255,255,255,0.9)" : "var(--sb-muted)",
                fontSize: 13.5,
                fontWeight: 600,
              }}
            >
              <span>{label}</span>
              <Icon size={17} style={{ color: dash.layout === "colorful" ? "#ffffff" : color }} />
            </div>
            <strong style={{ fontSize: 30, fontVariantNumeric: "tabular-nums" }}>{val}</strong>
          </div>
        ))}
      </div>

      <div className="sb-dash-layout">
        <section className="sb-dash-section">
          <div className="sb-dash-section-head">
            <span className="sb-section-label" style={{ display: "flex", alignItems: "center", gap: 6 }}>
              <Activity size={14} style={{ color: dash.bars[0] }} />
              12-Week Activity Trend
            </span>
            <span style={{ fontSize: 12.5, color: "var(--sb-muted)" }}>
              {showSampleFallback || !hasActivity
                ? "Sample curve"
                : `${stats?.activity?.modifiedLast7d ?? 0} modified this week`}
            </span>
          </div>
          <ActivityAreaChart data={weekSeries} accent={dash.bars[0]} secondary={dash.bars[1]} />
        </section>

        <section className="sb-dash-section">
          <div className="sb-dash-section-head">
            <span className="sb-section-label">Knowledge Composition</span>
            <span style={{ fontSize: 12.5, color: "var(--sb-muted)" }}>
              {brokenLinkCount} broken
            </span>
          </div>
          <DonutChart
            segments={[
              { label: "Notes", value: noteCount, color: dash.bars[0] },
              { label: "Links", value: linkCount, color: dash.bars[1] },
              { label: "Tags", value: tagCount, color: dash.bars[2] },
              { label: "Files", value: attachCount, color: dash.bars[3] },
            ]}
          />
        </section>

        <section className="sb-dash-section">
          <div className="sb-dash-section-head">
            <span className="sb-section-label" style={{ display: "flex", alignItems: "center", gap: 6 }}>
              <Folder size={14} style={{ color: dash.bars[2] }} />
              Folder Distribution
            </span>
            <span style={{ fontSize: 12.5, color: "var(--sb-muted)" }}>
              {folderSeries.length} groups
            </span>
          </div>
          <div style={{ display: "flex", flexDirection: "column", gap: 11 }}>
            {folderSeries.map(([name, count], idx) => (
              <div key={name} style={{ display: "flex", flexDirection: "column", gap: 5 }}>
                <div style={{ display: "flex", justifyContent: "space-between", fontSize: 14 }}>
                  <strong>{name}</strong>
                  <span style={{ color: "var(--sb-muted)", fontVariantNumeric: "tabular-nums" }}>
                    {count}
                  </span>
                </div>
                <div className="sb-dash-bar-track">
                  <div
                    className="sb-dash-bar-fill"
                    style={{
                      width: `${Math.max(8, (count / maxFolderCount) * 100)}%`,
                      background: dash.bars[idx % dash.bars.length],
                    }}
                  />
                </div>
              </div>
            ))}
          </div>
        </section>

        <section className="sb-dash-section">
          <div className="sb-dash-section-head">
            <span className="sb-section-label">Tags & Quick Open Notes</span>
          </div>
          {displayTags.length > 0 && (
            <div style={{ display: "flex", flexWrap: "wrap", gap: 6, marginBottom: 14 }}>
              {displayTags.map((t, i) => (
                <span
                  key={t}
                  className="sb-dash-tag-pill"
                  style={{
                    borderColor: dash.bars[i % dash.bars.length],
                    color: "var(--sb-text)",
                  }}
                >
                  #{t}
                </span>
              ))}
            </div>
          )}
          <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
            {notes.length === 0 ? (
              <p className="sb-settings-help" style={{ margin: 0 }}>
                No notes yet — click <strong>Generate sample data</strong> above to populate real charts.
              </p>
            ) : (
              notes.slice(0, 6).map((n) => (
                <button
                  key={n.path}
                  type="button"
                  className="sb-settings-row"
                  style={{ width: "100%", cursor: "pointer", textAlign: "left" }}
                  onClick={() => void selectFile(n)}
                >
                  <span
                    style={{
                      fontSize: 14.5,
                      fontWeight: 500,
                      overflow: "hidden",
                      textOverflow: "ellipsis",
                      whiteSpace: "nowrap",
                    }}
                  >
                    {(n.name || n.path).replace(/\.(md|markdown)$/i, "")}
                  </span>
                  <span style={{ fontSize: 12.5, color: "var(--sb-muted)", flexShrink: 0 }}>
                    Open →
                  </span>
                </button>
              ))
            )}
          </div>
        </section>
      </div>
    </div>
  );
};
