import React, { useEffect, useMemo, useState } from "react";
import {
  Activity,
  CheckCircle2,
  Database,
  FilePlus,
  FileText,
  Folder,
  HardDrive,
  Hash,
  Link2,
  Network,
  Plus,
  Search,
  Sparkles,
} from "lucide-react";
import { ipc } from "../api/ipc";
import { seedSampleDashboardData } from "../lib/sampleDashboardData";
import { recordWorkspaceUpdate } from "../lib/workspaceUpdates";
import { useAppState } from "../state/appStore";

export type DashboardCategory = "All styles" | "Minimal" | "Workspace OS" | "Colorful" | "Dark";

export type DashboardLayoutId =
  | "analytics"
  | "cockpit"
  | "colorful"
  | "editorial"
  | "deck"
  | "hub";

export interface BuiltInDashboardDef {
  id: string;
  name: string;
  category: Exclude<DashboardCategory, "All styles">;
  useCase: string;
  description: string;
  layout: DashboardLayoutId;
}

export const BUILT_IN_DASHBOARDS: BuiltInDashboardDef[] = [
  {
    id: "overview-pulse",
    name: "Overview Pulse",
    category: "Minimal",
    useCase: "Daily overview",
    description: "KPI summary, 12-week activity trend, knowledge mix, and quick notes.",
    layout: "analytics",
  },
  {
    id: "knowledge-os",
    name: "Knowledge OS",
    category: "Workspace OS",
    useCase: "Health & graph",
    description: "Link-health status banner, vault diagnostics, activity bars, and quick actions.",
    layout: "cockpit",
  },
  {
    id: "analytics-pro",
    name: "Analytics Pro",
    category: "Colorful",
    useCase: "Metrics & storage",
    description: "Bold metric banners, largest-notes leaderboard, folder bars, and composition chart.",
    layout: "colorful",
  },
  {
    id: "focus-studio",
    name: "Focus Studio",
    category: "Minimal",
    useCase: "Writing desk",
    description: "Calm writer layout highlighting recent drafts, topic tags, and writing cadence.",
    layout: "editorial",
  },
  {
    id: "midnight-deck",
    name: "Midnight Deck",
    category: "Dark",
    useCase: "Tag & link matrix",
    description: "Full-width activity curve paired with a compact 3-column tag, folder, and note matrix.",
    layout: "deck",
  },
  {
    id: "project-hub",
    name: "Project Hub",
    category: "Colorful",
    useCase: "Folder workspaces",
    description: "Folder-grouped workspace cards with note previews and direct note creation.",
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

/**
 * Distinct miniature wireframe thumbnail for each layout, using live theme tokens
 * so Appearance customizations (mode + accent) reflect immediately in the gallery.
 */
export const DashboardThumbnail: React.FC<{ dash: BuiltInDashboardDef }> = ({ dash }) => {
  const accent = "var(--sb-accent)";
  const accentSoft = "var(--sb-accent-soft)";
  const line = "var(--sb-border-strong)";
  const panel = "var(--sb-surface-2)";

  if (dash.layout === "hub") {
    return (
      <div className="sb-dash-thumb">
        <div className="sb-dash-thumb-grid-3">
          {[0, 1, 2].map((i) => (
            <div key={i} className="sb-dash-thumb-card" style={{ background: panel }}>
              <span className="sb-dash-thumb-line" style={{ background: i === 0 ? accent : line, width: "65%" }} />
              <span className="sb-dash-thumb-line" style={{ background: line, width: "85%" }} />
              <span className="sb-dash-thumb-line" style={{ background: line, width: "70%" }} />
              <span className="sb-dash-thumb-bar" style={{ background: i === 0 ? accent : accentSoft }} />
            </div>
          ))}
        </div>
      </div>
    );
  }

  if (dash.layout === "cockpit") {
    return (
      <div className="sb-dash-thumb">
        <div className="sb-dash-thumb-banner" style={{ background: accentSoft, border: `1px solid ${accent}` }}>
          <span className="sb-dash-thumb-dot" style={{ background: accent }} />
          <span className="sb-dash-thumb-line" style={{ background: accent, width: "42%" }} />
        </div>
        <div className="sb-dash-thumb-split">
          <div className="sb-dash-thumb-card" style={{ background: panel }}>
            <div className="sb-dash-thumb-bars">
              {[38, 64, 52, 82, 68, 92].map((h, i) => (
                <span key={i} style={{ height: `${h}%`, background: i === 5 ? accent : line }} />
              ))}
            </div>
          </div>
          <div className="sb-dash-thumb-card" style={{ background: panel }}>
            <span className="sb-dash-thumb-line" style={{ background: accent, width: "60%" }} />
            <span className="sb-dash-thumb-line" style={{ background: line, width: "88%" }} />
            <span className="sb-dash-thumb-line" style={{ background: line, width: "72%" }} />
          </div>
        </div>
      </div>
    );
  }

  if (dash.layout === "editorial") {
    return (
      <div className="sb-dash-thumb">
        <div className="sb-dash-thumb-split-wide">
          <div className="sb-dash-thumb-card" style={{ background: panel, justifyContent: "space-between" }}>
            {[0, 1, 2, 3].map((i) => (
              <div key={i} style={{ display: "flex", gap: 6, alignItems: "center" }}>
                <span className="sb-dash-thumb-dot" style={{ width: 6, height: 6, background: i === 0 ? accent : line }} />
                <span className="sb-dash-thumb-line" style={{ background: i === 0 ? accent : line, width: i % 2 === 0 ? "78%" : "60%" }} />
              </div>
            ))}
          </div>
          <div className="sb-dash-thumb-card" style={{ background: panel, gap: 6 }}>
            <div style={{ display: "flex", flexWrap: "wrap", gap: 4 }}>
              <span className="sb-dash-thumb-pill" style={{ background: accent }} />
              <span className="sb-dash-thumb-pill" style={{ background: accentSoft }} />
              <span className="sb-dash-thumb-pill" style={{ background: line }} />
            </div>
            <span className="sb-dash-thumb-line" style={{ background: line, width: "80%" }} />
          </div>
        </div>
      </div>
    );
  }

  if (dash.layout === "deck") {
    return (
      <div className="sb-dash-thumb">
        <div className="sb-dash-thumb-card" style={{ background: panel, flex: 1.2 }}>
          <svg viewBox="0 0 120 34" style={{ width: "100%", height: "100%" }} aria-hidden="true">
            <path d="M2 28 L22 20 L42 23 L62 11 L82 15 L102 6 L118 9 L118 32 L2 32 Z" fill="var(--sb-accent)" fillOpacity="0.22" />
            <polyline points="2,28 22,20 42,23 62,11 82,15 102,6 118,9" fill="none" stroke="var(--sb-accent)" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round" />
          </svg>
        </div>
        <div className="sb-dash-thumb-grid-3" style={{ flex: 0.9 }}>
          {[0, 1, 2].map((i) => (
            <div key={i} className="sb-dash-thumb-card" style={{ background: panel }}>
              <span className="sb-dash-thumb-line" style={{ background: i === 0 ? accent : line, width: "70%" }} />
              <span className="sb-dash-thumb-line" style={{ background: line, width: "90%" }} />
            </div>
          ))}
        </div>
      </div>
    );
  }

  const isColorful = dash.layout === "colorful";
  return (
    <div className="sb-dash-thumb">
      <div className="sb-dash-thumb-row">
        {[0, 1, 2, 3].map((i) => (
          <div
            key={i}
            className="sb-dash-thumb-kpi"
            style={{ background: isColorful && i < 2 ? accent : panel }}
          >
            <span
              className="sb-dash-thumb-dot"
              style={{ background: isColorful && i < 2 ? "rgba(255,255,255,0.85)" : accent }}
            />
            <span
              className="sb-dash-thumb-line"
              style={{ background: isColorful && i < 2 ? "rgba(255,255,255,0.55)" : line }}
            />
          </div>
        ))}
      </div>
      <div className="sb-dash-thumb-main" style={{ background: panel }}>
        {isColorful ? (
          <div className="sb-dash-thumb-bars" style={{ flex: 1, height: "100%" }}>
            {[45, 78, 60, 92, 52, 70].map((h, i) => (
              <span key={i} style={{ height: `${h}%`, background: i % 2 === 0 ? accent : "var(--sb-accent-text)" }} />
            ))}
          </div>
        ) : (
          <svg viewBox="0 0 120 48" style={{ flex: 1, height: "100%" }} aria-hidden="true">
            <path d="M4 38 L24 28 L44 32 L64 16 L84 22 L104 10 L116 14 L116 44 L4 44 Z" fill="var(--sb-accent)" fillOpacity="0.22" />
            <polyline points="4,38 24,28 44,32 64,16 84,22 104,10 116,14" fill="none" stroke="var(--sb-accent)" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round" />
          </svg>
        )}
        <svg viewBox="0 0 44 44" style={{ width: 40, height: 40, flexShrink: 0 }} aria-hidden="true">
          <circle cx="22" cy="22" r="14" fill="none" stroke="var(--sb-border-strong)" strokeWidth="6" />
          <circle cx="22" cy="22" r="14" fill="none" stroke="var(--sb-accent)" strokeWidth="6" strokeDasharray="52 88" transform="rotate(-90 22 22)" />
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
  index?: { files?: number; extractedTextBytes?: number };
  history?: { docs?: number; updates?: number; bytes?: number };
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

function formatBytes(bytes: number): string {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${bytes} B`;
}

const ActivityAreaChart: React.FC<{ data: number[] }> = ({ data }) => {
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
    <svg viewBox={`0 0 ${w} ${h}`} className="sb-dash-svg-chart" role="img" aria-label="Weekly vault activity chart">
      {[0, 0.25, 0.5, 0.75, 1].map((t) => (
        <line key={t} x1={padX} y1={padY + t * innerH} x2={w - padX} y2={padY + t * innerH} stroke="currentColor" strokeOpacity="0.1" strokeWidth="1" />
      ))}
      <polygon points={area} fill="var(--sb-accent)" fillOpacity="0.18" />
      <polyline points={line} fill="none" stroke="var(--sb-accent)" strokeWidth="3" strokeLinecap="round" strokeLinejoin="round" />
      {pts.map(([x, y], i) => (
        <circle key={i} cx={x} cy={y} r="3.5" fill={i === pts.length - 1 ? "var(--sb-success)" : "var(--sb-accent)"}>
          <title>{`Week ${i + 1}: ${safe[i]} updates`}</title>
        </circle>
      ))}
    </svg>
  );
};

const ActivityBarChart: React.FC<{ data: number[] }> = ({ data }) => {
  const safe = data.length > 0 ? data : SAMPLE_WEEKS;
  const max = Math.max(1, ...safe);
  return (
    <div className="sb-dash-barchart" role="img" aria-label="Weekly vault activity bars">
      {safe.map((v, i) => (
        <div key={i} className="sb-dash-bar-col" title={`Week ${i + 1}: ${v} updates`}>
          <div
            className="sb-dash-bar-stick"
            style={{
              height: `${Math.max(10, (v / max) * 100)}%`,
              background: i === safe.length - 1 ? "var(--sb-accent)" : "var(--sb-accent-soft)",
              borderColor: "var(--sb-accent)",
            }}
          />
          <span>W{i + 1}</span>
        </div>
      ))}
    </div>
  );
};

const DonutChart: React.FC<{ segments: Array<{ label: string; value: number; color: string }> }> = ({ segments }) => {
  const total = Math.max(1, segments.reduce((acc, s) => acc + s.value, 0));
  const r = 46;
  const circ = 2 * Math.PI * r;
  let offset = 0;

  return (
    <div className="sb-dash-donut-wrap">
      <svg viewBox="0 0 120 120" className="sb-dash-donut-svg" role="img" aria-label="Knowledge composition donut chart">
        <circle cx="60" cy="60" r={r} fill="none" stroke="currentColor" strokeOpacity="0.1" strokeWidth="16" />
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
        <text x="60" y="58" textAnchor="middle" fontSize="20" fontWeight="700" fill="currentColor">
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
  const {
    vault,
    tree,
    selectFile,
    createNoteInVault,
    refreshTree,
    setActiveView,
    setShowVaultSettings,
  } = useAppState();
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
    const onDashChange = () => setActiveId(getActiveDashboardId());
    window.addEventListener(DASHBOARD_CHANGE_EVENT, onDashChange);
    return () => window.removeEventListener(DASHBOARD_CHANGE_EVENT, onDashChange);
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

  const weekSeries =
    showSampleFallback || !hasActivity ? SAMPLE_WEEKS : (stats?.activity?.weeks ?? SAMPLE_WEEKS);
  const folderSeries: Array<[string, number]> = showSampleFallback
    ? SAMPLE_FOLDERS
    : folders.slice(0, 6).map(([name, list]) => [name, list.length]);
  const maxFolderCount = Math.max(1, ...folderSeries.map(([, count]) => count));

  const noteCount = showSampleFallback ? 22 : (stats?.notes?.count ?? notes.length);
  const linkCount = showSampleFallback ? 18 : (stats?.links ?? 0);
  const brokenLinkCount = showSampleFallback ? 1 : (stats?.brokenLinks ?? 0);
  const tagCount = showSampleFallback ? SAMPLE_TAGS.length : (stats?.tags ?? tags.length);
  const attachCount = showSampleFallback ? 4 : (stats?.attachments?.count ?? 0);
  const totalBytes = showSampleFallback
    ? 48_620
    : (stats?.notes?.bytes ?? 0) + (stats?.attachments?.bytes ?? 0);
  const healthPct =
    linkCount + brokenLinkCount === 0
      ? 100
      : Math.round((linkCount / (linkCount + brokenLinkCount)) * 100);
  const displayTags = showSampleFallback ? SAMPLE_TAGS : tags.slice(0, 14);
  const largestNotes = showSampleFallback
    ? [
        { path: "Sample Data/Dashboard Overview.md", bytes: 4280 },
        { path: "Sample Data/Projects/Project Roadmap.md", bytes: 3610 },
        { path: "Sample Data/Planning/Q4 Goals.md", bytes: 2940 },
        { path: "Sample Data/Knowledge/Reading Notes.md", bytes: 2320 },
      ]
    : (stats?.largestNotes ?? []).slice(0, 5);
  const maxNoteBytes = Math.max(1, ...largestNotes.map((n) => n.bytes));

  const donutSegments = [
    { label: "Notes", value: noteCount, color: "var(--sb-accent)" },
    { label: "Links", value: linkCount, color: "var(--sb-success)" },
    { label: "Tags", value: tagCount, color: "var(--sb-warning)" },
    { label: "Files", value: attachCount, color: "var(--sb-folder-4)" },
  ];

  const handleSeedSample = async () => {
    if (!vault || seeding) return;
    setSeeding(true);
    setNotice(null);
    try {
      const created = await seedSampleDashboardData(vault.epoch ?? null);
      await refreshTree();
      await loadStats();
      setUseSamplePreview(false);
      recordWorkspaceUpdate(
        {
          kind: "success",
          title: "Sample data generated",
          detail:
            created > 0
              ? `Added ${created} linked sample notes under "Sample Data/".`
              : 'Sample notes were already present under "Sample Data/".',
        },
        vault.path
      );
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

  const renderHeader = () => (
    <div className="sb-page-header">
      <div>
        <h2 className="sb-page-title" style={{ display: "flex", alignItems: "center", gap: 10 }}>
          <Sparkles size={22} style={{ color: "var(--sb-accent)" }} />
          {dash.name}
          <span className="sb-dash-usecase-pill">{dash.useCase}</span>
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
        <button type="button" className="sb-btn" onClick={() => void handleSeedSample()} disabled={seeding}>
          <Database size={15} /> {seeding ? "Generating..." : "Generate sample data"}
        </button>
        <button type="button" className="sb-btn" onClick={() => setUseSamplePreview((v) => !v)}>
          {useSamplePreview ? "Use live data" : "Preview sample"}
        </button>
        <button type="button" className="sb-btn" onClick={() => setShowVaultSettings(true, "dashboards")}>
          Switch template
        </button>
        <button type="button" className="sb-btn sb-btn-primary" onClick={() => void createNoteInVault("", `Note ${notes.length + 1}`)}>
          <Plus size={15} /> New note
        </button>
      </div>
    </div>
  );

  const renderQuickNotes = (limit = 6) => (
    <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
      {notes.length === 0 ? (
        <p className="sb-settings-help" style={{ margin: 0 }}>
          No notes yet — click <strong>Generate sample data</strong> above to populate real charts.
        </p>
      ) : (
        notes.slice(0, limit).map((n) => (
          <button
            key={n.path}
            type="button"
            className="sb-settings-row"
            style={{ width: "100%", cursor: "pointer", textAlign: "left" }}
            onClick={() => void selectFile(n)}
          >
            <span style={{ fontSize: "var(--sb-text-sm)", fontWeight: 500, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
              {(n.name || n.path).replace(/\.(md|markdown)$/i, "")}
            </span>
            <span style={{ fontSize: "var(--sb-text-xs)", color: "var(--sb-muted)", flexShrink: 0 }}>Open →</span>
          </button>
        ))
      )}
    </div>
  );

  const renderFolderBars = () => (
    <div style={{ display: "flex", flexDirection: "column", gap: 11 }}>
      {folderSeries.map(([name, count], idx) => (
        <div key={name} style={{ display: "flex", flexDirection: "column", gap: 5 }}>
          <div style={{ display: "flex", justifyContent: "space-between", fontSize: "var(--sb-text-sm)" }}>
            <strong>{name}</strong>
            <span style={{ color: "var(--sb-muted)", fontVariantNumeric: "tabular-nums" }}>{count}</span>
          </div>
          <div className="sb-dash-bar-track">
            <div
              className="sb-dash-bar-fill"
              style={{
                width: `${Math.max(8, (count / maxFolderCount) * 100)}%`,
                background: idx % 2 === 0 ? "var(--sb-accent)" : "var(--sb-success)",
              }}
            />
          </div>
        </div>
      ))}
    </div>
  );

  return (
    <div className={`sb-page sb-dash-page sb-dash-layout-${dash.layout}`} style={{ maxWidth: 1140 }}>
      {renderHeader()}
      {notice && <div className="sb-success-banner">{notice}</div>}

      {/* 1. COCKPIT — Health & Graph Command Center */}
      {dash.layout === "cockpit" && (
        <>
          <div className="sb-dash-hero-banner">
            <div>
              <div className="sb-section-label">Vault Link Health</div>
              <div style={{ display: "flex", alignItems: "baseline", gap: 12, marginTop: 4 }}>
                <strong style={{ fontSize: 36, fontVariantNumeric: "tabular-nums" }}>{healthPct}%</strong>
                <span style={{ color: "var(--sb-text-dim)", fontSize: "var(--sb-text-sm)" }}>
                  {linkCount} resolved · {brokenLinkCount} broken · {noteCount} notes
                </span>
              </div>
            </div>
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
              <button type="button" className="sb-btn" onClick={() => setActiveView("graph")}>
                <Network size={15} /> Graph view
              </button>
              <button type="button" className="sb-btn" onClick={() => setActiveView("search")}>
                <Search size={15} /> Search vault
              </button>
            </div>
          </div>

          <div className="sb-dash-layout">
            <section className="sb-dash-section">
              <div className="sb-dash-section-head">
                <span className="sb-section-label">Weekly Activity Bars</span>
                <span style={{ fontSize: "var(--sb-text-xs)", color: "var(--sb-muted)" }}>
                  {stats?.activity?.modifiedLast7d ?? 0} in 7d
                </span>
              </div>
              <ActivityBarChart data={weekSeries} />
            </section>
            <section className="sb-dash-section">
              <div className="sb-dash-section-head">
                <span className="sb-section-label">Diagnostics Summary</span>
              </div>
              <div className="sb-dash-diag-grid">
                <div className="sb-stat-card"><span>Notes</span><strong>{noteCount}</strong></div>
                <div className="sb-stat-card"><span>Tags</span><strong>{tagCount}</strong></div>
                <div className="sb-stat-card"><span>Files</span><strong>{attachCount}</strong></div>
                <div className="sb-stat-card"><span>Storage</span><strong>{formatBytes(totalBytes)}</strong></div>
              </div>
            </section>
          </div>
        </>
      )}

      {/* 2. EDITORIAL — Calm Writer & Reading Desk */}
      {dash.layout === "editorial" && (
        <div className="sb-dash-editorial-grid">
          <section className="sb-dash-section">
            <div className="sb-dash-section-head">
              <span className="sb-section-label">Recent Drafts & Quick Resume</span>
              <span style={{ fontSize: "var(--sb-text-xs)", color: "var(--sb-muted)" }}>
                {noteCount} total
              </span>
            </div>
            {renderQuickNotes(8)}
          </section>
          <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
            <section className="sb-dash-section">
              <div className="sb-dash-section-head">
                <span className="sb-section-label">Writing Cadence</span>
              </div>
              <div style={{ display: "flex", gap: 18, marginBottom: 10 }}>
                <div>
                  <div style={{ fontSize: "var(--sb-text-xs)", color: "var(--sb-muted)" }}>Last 7 days</div>
                  <strong style={{ fontSize: 24 }}>{showSampleFallback ? 9 : (stats?.activity?.modifiedLast7d ?? 0)}</strong>
                </div>
                <div>
                  <div style={{ fontSize: "var(--sb-text-xs)", color: "var(--sb-muted)" }}>Last 30 days</div>
                  <strong style={{ fontSize: 24 }}>{showSampleFallback ? 22 : (stats?.activity?.modifiedLast30d ?? 0)}</strong>
                </div>
              </div>
              <ActivityAreaChart data={weekSeries} />
            </section>
            <section className="sb-dash-section">
              <div className="sb-dash-section-head">
                <span className="sb-section-label">Topics</span>
              </div>
              <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
                {displayTags.map((t) => (
                  <span key={t} className="sb-dash-tag-pill">#{t}</span>
                ))}
              </div>
            </section>
          </div>
        </div>
      )}

      {/* 3. PROJECT HUB — Folder-Grouped Action Boards */}
      {dash.layout === "hub" && (
        <div className="sb-dash-hub-grid">
          {(folders.length > 0 ? folders : SAMPLE_FOLDERS.map(([name]) => [name, [] as typeof notes] as const)).map(
            ([name, list], idx) => (
              <section key={name} className="sb-dash-section sb-dash-hub-card">
                <div className="sb-dash-section-head">
                  <span style={{ display: "flex", alignItems: "center", gap: 8, fontWeight: 700 }}>
                    <Folder size={16} style={{ color: "var(--sb-accent)" }} />
                    {name}
                  </span>
                  <span className="sb-dash-usecase-pill">
                    {list.length > 0 ? list.length : (SAMPLE_FOLDERS[idx]?.[1] ?? 0)} notes
                  </span>
                </div>
                <div className="sb-dash-bar-track" style={{ marginBottom: 12 }}>
                  <div
                    className="sb-dash-bar-fill"
                    style={{
                      width: `${Math.max(15, ((list.length || 3) / Math.max(1, maxFolderCount)) * 100)}%`,
                      background: "var(--sb-accent)",
                    }}
                  />
                </div>
                {list.length === 0 ? (
                  <p className="sb-settings-help" style={{ margin: "0 0 12px" }}>
                    Folder workspace ready for notes.
                  </p>
                ) : (
                  <div style={{ display: "flex", flexDirection: "column", gap: 4, marginBottom: 12 }}>
                    {list.slice(0, 4).map((n) => (
                      <button
                        key={n.path}
                        type="button"
                        className="sb-tree-row"
                        onClick={() => void selectFile(n)}
                      >
                        <FileText size={14} style={{ flexShrink: 0, opacity: 0.65 }} />
                        <span className="sb-tree-label">{(n.name || n.path).replace(/\.(md|markdown)$/i, "")}</span>
                      </button>
                    ))}
                  </div>
                )}
                <button
                  type="button"
                  className="sb-btn"
                  style={{ width: "100%" }}
                  onClick={() => void createNoteInVault(name === "Root" ? "" : name, `Note ${notes.length + 1}`)}
                >
                  <FilePlus size={14} /> New note in {name}
                </button>
              </section>
            )
          )}
        </div>
      )}

      {/* 4. MIDNIGHT DECK — Full-Width Activity + 3-Column Matrix */}
      {dash.layout === "deck" && (
        <>
          <section className="sb-dash-section">
            <div className="sb-dash-section-head">
              <span className="sb-section-label" style={{ display: "flex", alignItems: "center", gap: 6 }}>
                <Activity size={14} style={{ color: "var(--sb-accent)" }} />
                12-Week Knowledge Pulse
              </span>
              <span style={{ fontSize: "var(--sb-text-xs)", color: "var(--sb-muted)" }}>
                {noteCount} notes · {linkCount} links · {tagCount} tags
              </span>
            </div>
            <ActivityAreaChart data={weekSeries} />
          </section>
          <div className="sb-dash-matrix-3">
            <section className="sb-dash-section">
              <div className="sb-dash-section-head">
                <span className="sb-section-label">Tags</span>
              </div>
              <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
                {displayTags.map((t) => (
                  <span key={t} className="sb-dash-tag-pill">#{t}</span>
                ))}
              </div>
            </section>
            <section className="sb-dash-section">
              <div className="sb-dash-section-head">
                <span className="sb-section-label">Folders</span>
              </div>
              {renderFolderBars()}
            </section>
            <section className="sb-dash-section">
              <div className="sb-dash-section-head">
                <span className="sb-section-label">Recent Notes</span>
              </div>
              {renderQuickNotes(5)}
            </section>
          </div>
        </>
      )}

      {/* 5. COLORFUL (Analytics Pro) — Bold Banners + Storage Leaderboard */}
      {dash.layout === "colorful" && (
        <>
          <div className="sb-dash-kpis">
            {[
              { label: "Notes", val: noteCount, Icon: FileText },
              { label: "Links", val: linkCount, Icon: Link2 },
              { label: "Tags", val: tagCount, Icon: Hash },
              { label: "Storage", val: formatBytes(totalBytes), Icon: HardDrive },
            ].map(({ label, val, Icon }, i) => (
              <div
                key={label}
                className={`sb-dash-kpi-card${i === 0 ? " is-accent-fill" : ""}`}
                style={{ borderTop: `3px solid ${i === 0 ? "var(--sb-accent)" : i === 1 ? "var(--sb-success)" : i === 2 ? "var(--sb-warning)" : "var(--sb-folder-4)"}` }}
              >
                <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", fontSize: "var(--sb-text-sm)", fontWeight: 600, opacity: 0.9 }}>
                  <span>{label}</span>
                  <Icon size={17} />
                </div>
                <strong style={{ fontSize: 28, fontVariantNumeric: "tabular-nums" }}>{val}</strong>
              </div>
            ))}
          </div>
          <div className="sb-dash-layout">
            <section className="sb-dash-section">
              <div className="sb-dash-section-head">
                <span className="sb-section-label">Largest Notes</span>
                <span style={{ fontSize: "var(--sb-text-xs)", color: "var(--sb-muted)" }}>By byte size</span>
              </div>
              <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                {largestNotes.map((n) => (
                  <div key={n.path} style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                    <div style={{ display: "flex", justifyContent: "space-between", fontSize: "var(--sb-text-sm)" }}>
                      <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{n.path}</span>
                      <strong style={{ flexShrink: 0, marginLeft: 10, fontVariantNumeric: "tabular-nums" }}>{formatBytes(n.bytes)}</strong>
                    </div>
                    <div className="sb-dash-bar-track">
                      <div className="sb-dash-bar-fill" style={{ width: `${Math.max(10, (n.bytes / maxNoteBytes) * 100)}%`, background: "var(--sb-accent)" }} />
                    </div>
                  </div>
                ))}
              </div>
            </section>
            <section className="sb-dash-section">
              <div className="sb-dash-section-head">
                <span className="sb-section-label">Knowledge Composition</span>
              </div>
              <DonutChart segments={donutSegments} />
            </section>
          </div>
        </>
      )}

      {/* 6. ANALYTICS (Overview Pulse) — Classic Balanced Dashboard */}
      {dash.layout === "analytics" && (
        <>
          <div className="sb-dash-kpis">
            {[
              { label: "Notes", val: noteCount, Icon: FileText },
              { label: "Links", val: linkCount, Icon: Link2 },
              { label: "Tags", val: tagCount, Icon: Hash },
              { label: "Link Health", val: `${healthPct}%`, Icon: CheckCircle2 },
            ].map(({ label, val, Icon }) => (
              <div key={label} className="sb-dash-kpi-card" style={{ borderTop: "3px solid var(--sb-accent)" }}>
                <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", color: "var(--sb-muted)", fontSize: "var(--sb-text-sm)", fontWeight: 600 }}>
                  <span>{label}</span>
                  <Icon size={17} style={{ color: "var(--sb-accent)" }} />
                </div>
                <strong style={{ fontSize: 30, fontVariantNumeric: "tabular-nums" }}>{val}</strong>
              </div>
            ))}
          </div>
          <div className="sb-dash-layout">
            <section className="sb-dash-section">
              <div className="sb-dash-section-head">
                <span className="sb-section-label" style={{ display: "flex", alignItems: "center", gap: 6 }}>
                  <Activity size={14} style={{ color: "var(--sb-accent)" }} />
                  12-Week Activity Trend
                </span>
                <span style={{ fontSize: "var(--sb-text-xs)", color: "var(--sb-muted)" }}>
                  {showSampleFallback || !hasActivity ? "Sample curve" : `${stats?.activity?.modifiedLast7d ?? 0} this week`}
                </span>
              </div>
              <ActivityAreaChart data={weekSeries} />
            </section>
            <section className="sb-dash-section">
              <div className="sb-dash-section-head">
                <span className="sb-section-label">Knowledge Composition</span>
                <span style={{ fontSize: "var(--sb-text-xs)", color: "var(--sb-muted)" }}>{brokenLinkCount} broken</span>
              </div>
              <DonutChart segments={donutSegments} />
            </section>
            <section className="sb-dash-section">
              <div className="sb-dash-section-head">
                <span className="sb-section-label">Folder Distribution</span>
              </div>
              {renderFolderBars()}
            </section>
            <section className="sb-dash-section">
              <div className="sb-dash-section-head">
                <span className="sb-section-label">Quick Open Notes</span>
              </div>
              {renderQuickNotes(6)}
            </section>
          </div>
        </>
      )}
    </div>
  );
};
