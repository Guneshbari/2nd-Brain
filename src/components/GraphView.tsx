import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Filter as FilterIcon,
  Globe,
  LayoutGrid,
  Orbit,
  RefreshCw,
  RotateCcw,
  Search,
  SlidersHorizontal,
  Sparkles,
  Sun,
  X,
} from "lucide-react";
import { ipc } from "../api/ipc";
import { useAppState } from "../state/appStore";
import { FileFallback } from "./Viewers";

export type GraphShape = "globe" | "flat" | "radial" | "ring";
export type GraphColorMode = "folder" | "degree" | "uniform";
type GraphSheetId = "forces" | "display" | "filter" | null;

export interface GraphSettings {
  scope: "global" | "local";
  localDepth: number;
  charge: number;
  linkDistance: number;
  linkStrength: number;
  gravity: number;
  nodeSize: number;
  edgeThickness: number;
  labelScale: number;
  colorMode: GraphColorMode;
  shape: GraphShape;
  search: string;
  minDegree: number;
  hideOrphans: boolean;
}

const STORAGE_KEY = "context.graph.settings.v7";

export const DEFAULT_GRAPH_SETTINGS: GraphSettings = {
  scope: "global",
  localDepth: 1,
  charge: -1500,
  linkDistance: 400,
  linkStrength: 0.44,
  gravity: 0,
  nodeSize: 0.4,
  edgeThickness: 2.7,
  labelScale: 0.4,
  colorMode: "folder",
  shape: "ring",
  search: "",
  minDegree: 0,
  hideOrphans: true,
};

type SliderKey =
  | "charge"
  | "linkDistance"
  | "linkStrength"
  | "gravity"
  | "nodeSize"
  | "edgeThickness"
  | "labelScale"
  | "minDegree";

const SLIDER_SPECS: Record<SliderKey, { min: number; max: number; step: number; label: string }> = {
  charge: { min: -1500, max: -1, step: 0.2, label: "Repulsion" },
  linkDistance: { min: 1, max: 400, step: 0.5, label: "Link distance" },
  linkStrength: { min: 0, max: 1, step: 0.02, label: "Link force" },
  gravity: { min: 0, max: 1, step: 0.01, label: "Gravity" },
  nodeSize: { min: 0.05, max: 4, step: 0.05, label: "Node size" },
  edgeThickness: { min: 0.1, max: 4, step: 0.05, label: "Edge width" },
  labelScale: { min: 0, max: 2, step: 0.05, label: "Labels" },
  minDegree: { min: 0, max: 20, step: 1, label: "Min links" },
};

const SHEET_DESC: Record<Exclude<GraphSheetId, null>, string> = {
  forces: "How strongly notes push apart and pull together.",
  display: "How notes, links and names are drawn.",
  filter: "Which notes make it onto the graph.",
};

const DARK_FOLDER_PALETTE = [
  "#d3ebcf",
  "#e3c17a",
  "#ee9a8f",
  "#8fcbd6",
  "#86cf9e",
  "#e3a6e6",
  "#9fd0e6",
  "#e8a578",
  "#c9d98a",
  "#fffef8",
  "#f0b3c4",
  "#a9b6c9",
];

const LIGHT_FOLDER_PALETTE = [
  "#D97757",
  "#3B82C4",
  "#3F9D6A",
  "#7C5CD6",
  "#E38A36",
  "#D4537E",
];

const DARK_DEGREE_PALETTE = ["#5a5c56", "#7fa58a", "#b5dcae", "#fffef8"];
const LIGHT_DEGREE_PALETTE = ["#C9C1B4", "#8E887E", "#4A453D", "#D97757"];

interface RawGraphEdge {
  src_note_id?: string;
  dst_note_id?: string | null;
  srcNoteId?: string;
  dstNoteId?: string | null;
  dst_path_raw?: string | null;
  link_text?: string | null;
  srcPath?: string;
  dstPath?: string;
  src_path?: string;
  dst_path?: string;
  source?: string;
  target?: string;
  src?: string;
  dst?: string;
}

interface RawNoteTitle {
  id?: string;
  path?: string;
  title?: string | null;
}

interface GraphNode {
  id: string;
  path: string;
  label: string;
  folder: string;
  linkCount: number;
}

interface GraphEdge {
  key: string;
  src: string;
  dst: string;
}

interface NodePos {
  x: number;
  y: number;
  depth: number;
}

interface LegendItem {
  label: string;
  color: string;
  count: number;
}

function loadSettings(): GraphSettings {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return DEFAULT_GRAPH_SETTINGS;
    const parsed = JSON.parse(raw) as Partial<GraphSettings>;
    return { ...DEFAULT_GRAPH_SETTINGS, ...parsed };
  } catch {
    return DEFAULT_GRAPH_SETTINGS;
  }
}

function formatSliderValue(key: SliderKey, val: number): string {
  const step = SLIDER_SPECS[key].step;
  if (Number.isInteger(step)) return String(Math.round(val));
  return val.toFixed(step < 0.05 || step < 0.1 ? 2 : 1);
}

function folderOf(path: string): string {
  const idx = path.indexOf("/");
  return idx === -1 ? "Root" : path.slice(0, idx);
}

function stripExt(name: string): string {
  return name.replace(/\.(md|markdown|txt)$/i, "");
}

function labelForNote(path: string, title?: string | null): string {
  if (title && title.trim()) return title.trim();
  const base = path.split("/").pop() ?? path;
  return stripExt(base);
}

function computeColors(
  nodes: GraphNode[],
  mode: GraphColorMode,
  isDark: boolean
): { colorById: Map<string, string>; legend: LegendItem[] } {
  const colorById = new Map<string, string>();
  if (mode === "uniform") {
    const uniform = isDark ? "#d3ebcf" : "#3F9D6A";
    for (const n of nodes) colorById.set(n.id, uniform);
    return { colorById, legend: [] };
  }

  if (mode === "degree") {
    const palette = isDark ? DARK_DEGREE_PALETTE : LIGHT_DEGREE_PALETTE;
    const maxDeg = nodes.reduce((m, n) => Math.max(m, n.linkCount), 0);
    const logMax = Math.log(Math.max(2, maxDeg));
    const b1 = Math.max(1, Math.round(Math.exp(logMax / 3)));
    const b2 = Math.max(b1 + 1, Math.round(Math.exp((logMax * 2) / 3)));
    const bucketOf = (deg: number) => (deg <= 0 ? 0 : deg <= b1 ? 1 : deg <= b2 ? 2 : 3);
    const counts = [0, 0, 0, 0];
    for (const n of nodes) {
      const b = bucketOf(n.linkCount);
      colorById.set(n.id, palette[b]);
      counts[b]++;
    }
    const labels = [
      "0",
      b1 <= 1 ? "1" : `1–${b1}`,
      b2 <= b1 + 1 ? `${b1 + 1}` : `${b1 + 1}–${b2}`,
      maxDeg <= b2 + 1 ? `${Math.max(b2 + 1, maxDeg)}` : `${b2 + 1}–${maxDeg}`,
    ];
    const legend = [0, 1, 2, 3]
      .filter((i) => counts[i] > 0)
      .map((i) => ({ label: labels[i], color: palette[i], count: counts[i] }));
    return { colorById, legend };
  }

  const palette = isDark ? DARK_FOLDER_PALETTE : LIGHT_FOLDER_PALETTE;
  const folders = Array.from(new Set(nodes.map((n) => n.folder))).sort();
  const folderColor = new Map<string, string>();
  folders.forEach((f, i) => folderColor.set(f, palette[i % palette.length]));
  const counts = new Map<string, number>();
  for (const n of nodes) {
    colorById.set(n.id, folderColor.get(n.folder) ?? palette[0]);
    counts.set(n.folder, (counts.get(n.folder) ?? 0) + 1);
  }
  const legend = folders
    .map((f) => ({
      label: f,
      color: folderColor.get(f) ?? palette[0],
      count: counts.get(f) ?? 0,
    }))
    .sort((a, b) => b.count - a.count || a.label.localeCompare(b.label));
  return { colorById, legend };
}

function computePositions(
  nodes: GraphNode[],
  edges: GraphEdge[],
  settings: GraphSettings,
  width: number,
  height: number,
  globeRotation: { rx: number; ry: number }
): Map<string, NodePos> {
  const out = new Map<string, NodePos>();
  const count = nodes.length;
  if (count === 0) return out;

  const cx = width / 2;
  const cy = height / 2;
  const minDim = Math.min(width, height);

  if (settings.shape === "ring") {
    // Group by folder so same-folder nodes sit in cohesive arcs like the reference.
    const sorted = [...nodes].sort(
      (a, b) => a.folder.localeCompare(b.folder) || a.label.localeCompare(b.label)
    );
    const radius = Math.max(150, minDim * 0.41);
    sorted.forEach((n, i) => {
      const angle = (i / count) * Math.PI * 2 - Math.PI / 2;
      out.set(n.id, {
        x: cx + Math.cos(angle) * radius * 1.12,
        y: cy + Math.sin(angle) * radius * 0.96,
        depth: 1,
      });
    });
    return out;
  }

  if (settings.shape === "radial") {
    const sorted = [...nodes].sort(
      (a, b) => b.linkCount - a.linkCount || a.label.localeCompare(b.label)
    );
    const maxDeg = sorted[0]?.linkCount ?? 1;
    const outerR = Math.max(160, minDim * 0.42);
    sorted.forEach((n, i) => {
      const t = maxDeg > 0 ? n.linkCount / maxDeg : 0;
      const r = count === 1 ? 0 : Math.max(46, outerR * (1 - t * 0.78));
      const angle = (i / count) * Math.PI * 2 - Math.PI / 2;
      out.set(n.id, {
        x: cx + Math.cos(angle) * r * 1.08,
        y: cy + Math.sin(angle) * r * 0.92,
        depth: 1,
      });
    });
    return out;
  }

  if (settings.shape === "globe") {
    const goldenAngle = Math.PI * (3 - Math.sqrt(5));
    const radius = Math.max(140, minDim * 0.37);
    const cosY = Math.cos(globeRotation.ry);
    const sinY = Math.sin(globeRotation.ry);
    const cosX = Math.cos(globeRotation.rx);
    const sinX = Math.sin(globeRotation.rx);
    nodes.forEach((n, i) => {
      const y0 = count === 1 ? 0 : 1 - (i / (count - 1)) * 2;
      const r0 = Math.sqrt(Math.max(0, 1 - y0 * y0));
      const theta = goldenAngle * i;
      const x0 = Math.cos(theta) * r0;
      const z0 = Math.sin(theta) * r0;

      // Rotate Y then X
      const x1 = x0 * cosY + z0 * sinY;
      const z1 = -x0 * sinY + z0 * cosY;
      const y2 = y0 * cosX - z1 * sinX;
      const z2 = y0 * sinX + z1 * cosX;

      out.set(n.id, {
        x: cx + x1 * radius,
        y: cy - y2 * radius,
        depth: 0.38 + 0.62 * ((z2 + 1) / 2),
      });
    });
    return out;
  }

  // "flat" — force-directed simulation driven by settings.
  const indexById = new Map(nodes.map((n, i) => [n.id, i]));
  const initR = Math.max(120, minDim * 0.3);
  const sim = nodes.map((n, i) => {
    const angle = (i / count) * Math.PI * 2;
    const jitter = (n.folder.charCodeAt(0) % 7) * 0.08;
    return {
      x: cx + Math.cos(angle + jitter) * initR,
      y: cy + Math.sin(angle + jitter) * initR,
      vx: 0,
      vy: 0,
    };
  });

  const rep = Math.abs(settings.charge) * 3.2;
  const distTarget = Math.max(36, settings.linkDistance * 0.42);
  const k = Math.max(0.01, settings.linkStrength * 0.12);
  const grav = 0.012 + settings.gravity * 0.09;
  const damping = 0.82;

  for (let iter = 0; iter < 110; iter++) {
    for (let i = 0; i < count; i++) {
      for (let j = i + 1; j < count; j++) {
        const dx = sim[j].x - sim[i].x;
        const dy = sim[j].y - sim[i].y;
        const d2 = dx * dx + dy * dy + 64;
        const d = Math.sqrt(d2);
        const f = rep / d2;
        const fx = (dx / d) * f;
        const fy = (dy / d) * f;
        sim[i].vx -= fx;
        sim[i].vy -= fy;
        sim[j].vx += fx;
        sim[j].vy += fy;
      }
    }
    for (const e of edges) {
      const ai = indexById.get(e.src);
      const bi = indexById.get(e.dst);
      if (ai === undefined || bi === undefined) continue;
      const dx = sim[bi].x - sim[ai].x;
      const dy = sim[bi].y - sim[ai].y;
      const d = Math.sqrt(dx * dx + dy * dy) || 1;
      const f = (d - distTarget) * k;
      const fx = (dx / d) * f;
      const fy = (dy / d) * f;
      sim[ai].vx += fx;
      sim[ai].vy += fy;
      sim[bi].vx -= fx;
      sim[bi].vy -= fy;
    }
    for (let i = 0; i < count; i++) {
      sim[i].vx = (sim[i].vx + (cx - sim[i].x) * grav) * damping;
      sim[i].vy = (sim[i].vy + (cy - sim[i].y) * grav) * damping;
      sim[i].x += sim[i].vx;
      sim[i].y += sim[i].vy;
    }
  }

  // Fit inside viewport softly if blown out.
  let minX = Infinity,
    maxX = -Infinity,
    minY = Infinity,
    maxY = -Infinity;
  for (const p of sim) {
    if (p.x < minX) minX = p.x;
    if (p.x > maxX) maxX = p.x;
    if (p.y < minY) minY = p.y;
    if (p.y > maxY) maxY = p.y;
  }
  const spanX = Math.max(1, maxX - minX);
  const spanY = Math.max(1, maxY - minY);
  const padX = 96;
  const padY = 84;
  const fit = Math.min(1, (width - padX * 2) / spanX, (height - padY * 2) / spanY);
  const midX = (minX + maxX) / 2;
  const midY = (minY + maxY) / 2;

  nodes.forEach((n, i) => {
    out.set(n.id, {
      x: cx + (sim[i].x - midX) * fit,
      y: cy + (sim[i].y - midY) * fit,
      depth: 1,
    });
  });
  return out;
}

function edgeCurvePath(
  a: NodePos,
  b: NodePos,
  cx: number,
  cy: number,
  shape: GraphShape,
  edgeIndex: number
): string {
  const mx = (a.x + b.x) / 2;
  const my = (a.y + b.y) / 2;
  if (shape === "ring" || shape === "radial") {
    // Pull control point gracefully toward the center like bundled chord arcs.
    const pull = 0.42;
    const cpx = mx + (cx - mx) * pull;
    const cpy = my + (cy - my) * pull;
    return `M ${a.x} ${a.y} Q ${cpx} ${cpy} ${b.x} ${b.y}`;
  }
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const len = Math.sqrt(dx * dx + dy * dy) || 1;
  const bend = ((edgeIndex % 2 === 0 ? 1 : -1) * Math.min(28, len * 0.14));
  const cpx = mx + (-dy / len) * bend;
  const cpy = my + (dx / len) * bend;
  return `M ${a.x} ${a.y} Q ${cpx} ${cpy} ${b.x} ${b.y}`;
}

export const GraphView: React.FC = () => {
  const { vault, selectFile, setActiveView, theme } = useAppState();
  const epoch = vault?.epoch ?? null;
  const isDark = theme === "dark";

  const [rawEdges, setRawEdges] = useState<RawGraphEdge[]>([]);
  const [rawTitles, setRawTitles] = useState<RawNoteTitle[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);

  const [settings, setSettings] = useState<GraphSettings>(loadSettings);
  const [dockOpen, setDockOpen] = useState(true);
  const [activeSheet, setActiveSheet] = useState<GraphSheetId>(null);
  const [hoveredId, setHoveredId] = useState<string | null>(null);

  const [pan, setPan] = useState({ x: 0, y: 0 });
  const [zoom, setZoom] = useState(1);
  const [globeRotation, setGlobeRotation] = useState({ rx: 0.32, ry: 0.45 });
  const [nodeOffsets, setNodeOffsets] = useState<Record<string, { dx: number; dy: number }>>({});

  const dragRef = useRef<{
    kind: "pan" | "node" | "globe";
    nodeId?: string;
    startX: number;
    startY: number;
    origX: number;
    origY: number;
    moved: boolean;
  } | null>(null);
  const suppressClickRef = useRef(false);

  const wrapRef = useRef<HTMLDivElement | null>(null);
  const [size, setSize] = useState({ width: 980, height: 680 });

  useEffect(() => {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(settings));
    } catch {
      // ignore storage errors
    }
  }, [settings]);

  useEffect(() => {
    const el = wrapRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver((entries) => {
      const r = entries[0]?.contentRect;
      if (r && r.width > 0 && r.height > 0) {
        setSize({ width: Math.round(r.width), height: Math.round(r.height) });
      }
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const loadGraph = useCallback(() => {
    let cancelled = false;
    setError(null);
    setLoading(true);
    Promise.all([ipc.graphEdges(), ipc.listNoteTitles(epoch).catch(() => [] as unknown[])])
      .then(([edgeRows, titleRows]) => {
        if (cancelled) return;
        setRawEdges(Array.isArray(edgeRows) ? (edgeRows as RawGraphEdge[]) : []);
        setRawTitles(Array.isArray(titleRows) ? (titleRows as RawNoteTitle[]) : []);
      })
      .catch(() => {
        if (!cancelled) setError("Couldn't load the graph");
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [epoch]);

  useEffect(() => {
    return loadGraph();
  }, [loadGraph]);

  const updateSettings = useCallback((patch: Partial<GraphSettings>) => {
    setSettings((prev) => ({ ...prev, ...patch }));
  }, []);

  const resetAll = useCallback(() => {
    setSettings(DEFAULT_GRAPH_SETTINGS);
    setPan({ x: 0, y: 0 });
    setZoom(1);
    setGlobeRotation({ rx: 0.32, ry: 0.45 });
    setNodeOffsets({});
    setActiveSheet(null);
  }, []);

  // Build normalized nodes and edges supporting BOTH Rust UUID rows and path rows.
  const { allNodes, allEdges } = useMemo(() => {
    const idToPath = new Map<string, string>();
    const pathToId = new Map<string, string>();
    const titleByPath = new Map<string, string | null>();
    const bareNameToPath = new Map<string, string>();

    for (const row of rawTitles) {
      const p = row.path ?? "";
      if (!p) continue;
      const id = row.id ?? p;
      idToPath.set(id, p);
      pathToId.set(p, id);
      titleByPath.set(p, row.title ?? null);
      const base = stripExt(p.split("/").pop() ?? p).toLowerCase();
      if (!bareNameToPath.has(base)) bareNameToPath.set(base, p);
    }

    const resolveEndpoint = (
      noteId?: string | null,
      explicitPath?: string | null,
      rawTarget?: string | null
    ): string => {
      if (explicitPath) {
        if (pathToId.has(explicitPath)) return explicitPath;
        return explicitPath;
      }
      if (noteId && idToPath.has(noteId)) return idToPath.get(noteId)!;
      if (noteId && pathToId.has(noteId)) return noteId;
      if (rawTarget) {
        const cleaned = stripExt(rawTarget.trim()).toLowerCase();
        if (bareNameToPath.has(cleaned)) return bareNameToPath.get(cleaned)!;
      }
      return "";
    };

    const nodeSet = new Set<string>(titleByPath.keys());
    const edgeMap = new Map<string, GraphEdge>();

    for (const e of rawEdges) {
      const src = resolveEndpoint(
        e.src_note_id ?? e.srcNoteId ?? null,
        e.srcPath ?? e.src_path ?? e.source ?? e.src ?? null,
        null
      );
      const dst = resolveEndpoint(
        e.dst_note_id ?? e.dstNoteId ?? null,
        e.dstPath ?? e.dst_path ?? e.target ?? e.dst ?? null,
        e.dst_path_raw ?? null
      );
      if (!src || !dst || src === dst) continue;
      nodeSet.add(src);
      nodeSet.add(dst);
      const [a, b] = src < dst ? [src, dst] : [dst, src];
      const key = `${a}\0${b}`;
      if (!edgeMap.has(key)) {
        edgeMap.set(key, { key, src, dst });
      }
    }

    const edges = Array.from(edgeMap.values());
    const degrees = new Map<string, number>();
    for (const p of nodeSet) degrees.set(p, 0);
    for (const e of edges) {
      degrees.set(e.src, (degrees.get(e.src) ?? 0) + 1);
      degrees.set(e.dst, (degrees.get(e.dst) ?? 0) + 1);
    }

    const nodes: GraphNode[] = Array.from(nodeSet)
      .sort()
      .map((path) => ({
        id: path,
        path,
        label: labelForNote(path, titleByPath.get(path)),
        folder: folderOf(path),
        linkCount: degrees.get(path) ?? 0,
      }));

    return { allNodes: nodes, allEdges: edges };
  }, [rawEdges, rawTitles]);

  const query = settings.search.trim().toLowerCase();

  const { visibleNodes, visibleEdges, matchedIds } = useMemo(() => {
    const matched = new Set<string>();
    const filtered = allNodes.filter((n) => {
      if (settings.hideOrphans && n.linkCount === 0) return false;
      if (settings.minDegree > 0 && n.linkCount < settings.minDegree) return false;
      if (query) {
        const hit =
          n.label.toLowerCase().includes(query) || n.path.toLowerCase().includes(query);
        if (!hit) return false;
        matched.add(n.id);
      }
      return true;
    });
    const set = new Set(filtered.map((n) => n.id));
    const edges = allEdges.filter((e) => set.has(e.src) && set.has(e.dst));
    return { visibleNodes: filtered, visibleEdges: edges, matchedIds: matched };
  }, [allNodes, allEdges, settings.hideOrphans, settings.minDegree, query]);

  const { colorById, legend } = useMemo(
    () => computeColors(visibleNodes, settings.colorMode, isDark),
    [visibleNodes, settings.colorMode, isDark]
  );

  const neighborMap = useMemo(() => {
    const m = new Map<string, Set<string>>();
    for (const e of visibleEdges) {
      if (!m.has(e.src)) m.set(e.src, new Set());
      if (!m.has(e.dst)) m.set(e.dst, new Set());
      m.get(e.src)!.add(e.dst);
      m.get(e.dst)!.add(e.src);
    }
    return m;
  }, [visibleEdges]);

  const basePositions = useMemo(
    () =>
      computePositions(
        visibleNodes,
        visibleEdges,
        settings,
        size.width,
        size.height,
        globeRotation
      ),
    [visibleNodes, visibleEdges, settings, size.width, size.height, globeRotation]
  );

  const positions = useMemo(() => {
    const m = new Map<string, NodePos>();
    basePositions.forEach((p, id) => {
      const off = nodeOffsets[id];
      m.set(id, off ? { x: p.x + off.dx, y: p.y + off.dy, depth: p.depth } : p);
    });
    return m;
  }, [basePositions, nodeOffsets]);

  const maxDegree = useMemo(
    () => visibleNodes.reduce((m, n) => Math.max(m, n.linkCount), 0),
    [visibleNodes]
  );

  const nodeRadius = useCallback(
    (node: GraphNode, depth: number) => {
      const base = 5.5 + Math.sqrt(Math.max(0, node.linkCount)) * 4.4;
      const scaled = base * (0.68 + settings.nodeSize * 0.95);
      return Math.max(4, Math.min(34, scaled)) * (0.62 + 0.38 * depth);
    },
    [settings.nodeSize]
  );

  // Decide which labels render cleanly without piling up.
  const visibleLabelIds = useMemo(() => {
    const set = new Set<string>();
    if (settings.labelScale <= 0) return set;

    const prioritized = [...visibleNodes].sort((a, b) => {
      const ah = a.id === hoveredId ? 1 : 0;
      const bh = b.id === hoveredId ? 1 : 0;
      if (ah !== bh) return bh - ah;
      const am = matchedIds.has(a.id) ? 1 : 0;
      const bm = matchedIds.has(b.id) ? 1 : 0;
      if (am !== bm) return bm - am;
      return b.linkCount - a.linkCount;
    });

    const placed: Array<{ x1: number; y1: number; x2: number; y2: number }> = [];
    const fontSize = Math.max(9.5, 10.5 + settings.labelScale * 3);

    for (const n of prioritized) {
      const p = positions.get(n.id);
      if (!p) continue;
      const r = nodeRadius(n, p.depth);
      const forced = n.id === hoveredId || matchedIds.has(n.id);
      const w = Math.min(200, n.label.length * fontSize * 0.62 + 22);
      const h = fontSize + 10;
      const x1 = p.x - w / 2;
      const y1 = p.y + r + 5;
      const x2 = x1 + w;
      const y2 = y1 + h;

      if (!forced) {
        const collides = placed.some(
          (b) => x1 < b.x2 + 4 && x2 > b.x1 - 4 && y1 < b.y2 + 3 && y2 > b.y1 - 3
        );
        if (collides) continue;
      }
      placed.push({ x1, y1, x2, y2 });
      set.add(n.id);
    }
    return set;
  }, [visibleNodes, positions, hoveredId, matchedIds, settings.labelScale, nodeRadius]);

  const handleFindNote = useCallback(() => {
    if (!query) return;
    const hit = visibleNodes[0];
    if (hit) {
      void selectFile?.({ path: hit.path, name: hit.path.split("/").pop() ?? hit.path, isDir: false });
    }
  }, [query, visibleNodes, selectFile]);

  const handleWheel = (e: React.WheelEvent<SVGSVGElement>) => {
    e.preventDefault();
    const factor = e.deltaY < 0 ? 1.1 : 0.91;
    setZoom((z) => Math.max(0.35, Math.min(3.5, z * factor)));
  };

  const handleCanvasPointerDown = (e: React.PointerEvent<SVGSVGElement>) => {
    if (e.button !== 0) return;
    if (settings.shape === "globe") {
      dragRef.current = {
        kind: "globe",
        startX: e.clientX,
        startY: e.clientY,
        origX: globeRotation.ry,
        origY: globeRotation.rx,
        moved: false,
      };
    } else {
      dragRef.current = {
        kind: "pan",
        startX: e.clientX,
        startY: e.clientY,
        origX: pan.x,
        origY: pan.y,
        moved: false,
      };
    }
    e.currentTarget.setPointerCapture(e.pointerId);
  };

  const handleNodePointerDown = (e: React.PointerEvent<SVGGElement>, nodeId: string) => {
    e.stopPropagation();
    const off = nodeOffsets[nodeId] ?? { dx: 0, dy: 0 };
    dragRef.current = {
      kind: "node",
      nodeId,
      startX: e.clientX,
      startY: e.clientY,
      origX: off.dx,
      origY: off.dy,
      moved: false,
    };
  };

  const handlePointerMove = (e: React.PointerEvent<SVGSVGElement>) => {
    const d = dragRef.current;
    if (!d) return;
    const dx = e.clientX - d.startX;
    const dy = e.clientY - d.startY;
    if (Math.abs(dx) + Math.abs(dy) > 3) d.moved = true;
    if (d.kind === "pan") {
      setPan({ x: d.origX + dx, y: d.origY + dy });
    } else if (d.kind === "globe") {
      setGlobeRotation({
        ry: d.origX + dx * 0.008,
        rx: Math.max(-1.2, Math.min(1.2, d.origY + dy * 0.008)),
      });
    } else if (d.kind === "node" && d.nodeId) {
      setNodeOffsets((prev) => ({
        ...prev,
        [d.nodeId!]: { dx: d.origX + dx / zoom, dy: d.origY + dy / zoom },
      }));
    }
  };

  const handlePointerUp = () => {
    if (dragRef.current?.kind === "node" && dragRef.current.moved) {
      suppressClickRef.current = true;
    }
    dragRef.current = null;
  };

  const forcesDisabled = settings.shape === "ring" || settings.shape === "radial";
  const ringGapStroke = isDark ? "#0d0f0f" : "#fafbfc";
  const edgeBaseStroke = isDark ? "rgba(218, 224, 218, 0.34)" : "rgba(65, 72, 85, 0.28)";
  const edgeActiveStroke = isDark ? "rgba(211, 235, 207, 0.85)" : "rgba(59, 130, 196, 0.85)";
  const labelBg = isDark ? "rgba(18, 20, 20, 0.88)" : "rgba(255, 255, 255, 0.92)";
  const labelFg = isDark ? "#eef1ee" : "#16191f";
  const labelFontSize = Math.max(9.5, 10.5 + settings.labelScale * 3);

  const renderSlider = (key: SliderKey, disabled = false) => {
    const spec = SLIDER_SPECS[key];
    const value = settings[key];
    return (
      <label
        key={key}
        className={`gv-slider-field${disabled ? " is-disabled" : ""}`}
      >
        <div className="gv-slider-head">
          <span>{spec.label}</span>
          <span className="gv-slider-val">{formatSliderValue(key, value)}</span>
        </div>
        <input
          type="range"
          min={spec.min}
          max={spec.max}
          step={spec.step}
          value={value}
          disabled={disabled}
          onChange={(e) => updateSettings({ [key]: Number(e.target.value) } as Partial<GraphSettings>)}
        />
      </label>
    );
  };

  if (error) return <FileFallback path="Knowledge Graph" reason={error} />;

  const hoveredNeighbors = hoveredId ? neighborMap.get(hoveredId) ?? new Set<string>() : null;

  return (
    <div
      ref={wrapRef}
      className="gv-root"
      data-viewer="graph"
      data-layout={settings.shape}
      data-color-mode={settings.colorMode}
    >
      {/* Top-right floating controls */}
      <div className="gv-top-controls" role="toolbar" aria-label="Graph actions">
        <button
          type="button"
          className={`gv-icon-btn${dockOpen ? " is-active" : ""}`}
          title="Graph settings"
          aria-label="Graph settings"
          aria-pressed={dockOpen}
          onClick={() => setDockOpen((o) => !o)}
        >
          <SlidersHorizontal size={15} />
        </button>
        <button
          type="button"
          className="gv-icon-btn"
          title="Refresh graph"
          aria-label="Refresh graph"
          disabled={loading}
          onClick={() => void loadGraph()}
        >
          <RefreshCw size={14} />
        </button>
        <button
          type="button"
          className="gv-icon-btn"
          title="Close graph"
          aria-label="Close graph"
          onClick={() => setActiveView("editor")}
        >
          <X size={15} />
        </button>
      </div>

      {/* Subtle top-left count pill */}
      <div className="gv-stats-pill" aria-live="polite">
        {visibleNodes.length} node(s) · {visibleEdges.length} edge(s)
      </div>

      {visibleNodes.length === 0 ? (
        <div className="gv-empty">
          <strong>Your graph is empty</strong>
          <span>
            {allNodes.length === 0
              ? "Add notes with [[wikilinks]] to see connections here."
              : "No notes or links match the current filters."}
          </span>
        </div>
      ) : (
        <svg
          className="gv-canvas"
          viewBox={`0 0 ${size.width} ${size.height}`}
          onWheel={handleWheel}
          onPointerDown={handleCanvasPointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerCancel={handlePointerUp}
          onPointerLeave={() => {
            handlePointerUp();
            setHoveredId(null);
          }}
        >
          <g transform={`translate(${size.width / 2 + pan.x}, ${size.height / 2 + pan.y}) scale(${zoom}) translate(${-size.width / 2}, ${-size.height / 2})`}>
            {settings.shape === "globe" && (
              <circle
                cx={size.width / 2}
                cy={size.height / 2}
                r={Math.max(140, Math.min(size.width, size.height) * 0.37)}
                fill="none"
                stroke={isDark ? "rgba(255,255,255,0.08)" : "rgba(15,23,42,0.12)"}
                strokeDasharray="4 4"
              />
            )}

            {/* Curved edges */}
            <g className="gv-edges">
              {visibleEdges.map((edge, idx) => {
                const a = positions.get(edge.src);
                const b = positions.get(edge.dst);
                if (!a || !b) return null;
                const isConnected =
                  hoveredId !== null && (edge.src === hoveredId || edge.dst === hoveredId);
                const dim = hoveredId !== null && !isConnected;
                const d = edgeCurvePath(
                  a,
                  b,
                  size.width / 2,
                  size.height / 2,
                  settings.shape,
                  idx
                );
                return (
                  <path
                    key={edge.key}
                    d={d}
                    fill="none"
                    stroke={isConnected ? edgeActiveStroke : edgeBaseStroke}
                    strokeOpacity={dim ? 0.14 : Math.min(a.depth, b.depth)}
                    strokeWidth={Math.max(0.6, settings.edgeThickness * (isConnected ? 0.65 : 0.42))}
                    strokeLinecap="round"
                  />
                );
              })}
            </g>

            {/* Double-ring nodes */}
            <g className="gv-nodes">
              {visibleNodes.map((node) => {
                const p = positions.get(node.id);
                if (!p) return null;
                const r = nodeRadius(node, p.depth);
                const color = colorById.get(node.id) ?? (isDark ? "#d3ebcf" : "#3F9D6A");
                const isHovered = hoveredId === node.id;
                const isNeighbor = hoveredNeighbors?.has(node.id) ?? false;
                const isMatch = matchedIds.has(node.id);
                const dim = hoveredId !== null && !isHovered && !isNeighbor;
                const innerR = Math.max(2, r * 0.66);
                const gapWidth = Math.max(1.5, r * 0.22);

                return (
                  <g
                    key={node.id}
                    data-node={node.path}
                    className="gv-node"
                    opacity={dim ? 0.22 : p.depth}
                    style={{ cursor: "pointer" }}
                    onPointerEnter={() => setHoveredId(node.id)}
                    onPointerLeave={() => setHoveredId((h) => (h === node.id ? null : h))}
                    onPointerDown={(e) => handleNodePointerDown(e, node.id)}
                    onClick={(e) => {
                      if (suppressClickRef.current) {
                        suppressClickRef.current = false;
                        e.stopPropagation();
                        return;
                      }
                      if (dragRef.current?.moved) return;
                      e.stopPropagation();
                      void selectFile?.({
                        path: node.path,
                        name: node.path.split("/").pop() ?? node.path,
                        isDir: false,
                      });
                    }}
                  >
                    {(isHovered || isMatch || node.linkCount === maxDegree && maxDegree > 0) && (
                      <circle
                        cx={p.x}
                        cy={p.y}
                        r={r + 4}
                        fill={color}
                        opacity={isHovered || isMatch ? 0.22 : 0.08}
                      />
                    )}
                    <circle cx={p.x} cy={p.y} r={r} fill={color} />
                    <circle
                      cx={p.x}
                      cy={p.y}
                      r={innerR + gapWidth / 2}
                      fill="none"
                      stroke={ringGapStroke}
                      strokeWidth={gapWidth}
                    />
                  </g>
                );
              })}
            </g>

            {/* Clean pill labels without .md */}
            {settings.labelScale > 0 && (
              <g className="gv-labels" style={{ pointerEvents: "none" }}>
                {visibleNodes.map((node) => {
                  if (!visibleLabelIds.has(node.id)) return null;
                  const p = positions.get(node.id);
                  if (!p) return null;
                  const r = nodeRadius(node, p.depth);
                  const color = colorById.get(node.id) ?? (isDark ? "#d3ebcf" : "#3F9D6A");
                  const isHovered = hoveredId === node.id;
                  const isNeighbor = hoveredNeighbors?.has(node.id) ?? false;
                  const dim = hoveredId !== null && !isHovered && !isNeighbor;
                  const textW = Math.min(220, node.label.length * labelFontSize * 0.58 + 18);
                  const pillH = labelFontSize + 9;
                  const yTop = p.y + r + 6;
                  return (
                    <g key={node.id} opacity={dim ? 0.2 : Math.min(1, p.depth + 0.15)}>
                      <rect
                        x={p.x - textW / 2 - 4}
                        y={yTop}
                        width={textW + 8}
                        height={pillH}
                        rx={pillH / 2}
                        fill={labelBg}
                      />
                      <circle cx={p.x - textW / 2 + 5} cy={yTop + pillH / 2} r={2.6} fill={color} />
                      <text
                        x={p.x + 4}
                        y={yTop + pillH / 2 + labelFontSize * 0.34}
                        textAnchor="middle"
                        fontSize={labelFontSize}
                        fontWeight={500}
                        fill={labelFg}
                      >
                        {node.label.length > 30 ? `${node.label.slice(0, 29)}…` : node.label}
                      </text>
                    </g>
                  );
                })}
              </g>
            )}
          </g>
        </svg>
      )}

      {/* Bottom floating dock */}
      {dockOpen && (
        <div className="gv-dock-wrap">
          {activeSheet && (
            <div className="gv-sheet" role="dialog" aria-label={activeSheet}>
              <div className="gv-sheet-head">
                <div>
                  <strong className="gv-sheet-title">
                    {activeSheet === "forces"
                      ? "Forces"
                      : activeSheet === "display"
                      ? "Display"
                      : "Filter"}
                  </strong>
                  <p className="gv-sheet-desc">{SHEET_DESC[activeSheet]}</p>
                </div>
                <button
                  type="button"
                  className="gv-icon-btn gv-sheet-close"
                  aria-label="Close"
                  onClick={() => setActiveSheet(null)}
                >
                  <X size={14} />
                </button>
              </div>

              {activeSheet === "forces" && (
                <>
                  {forcesDisabled && (
                    <div className="gv-sheet-note">
                      Forces apply to the Flat layout. Switch to Flat to tune them live.
                    </div>
                  )}
                  <div className="gv-sheet-grid">
                    {renderSlider("charge", forcesDisabled)}
                    {renderSlider("linkDistance", forcesDisabled)}
                    {renderSlider("linkStrength", forcesDisabled)}
                    {renderSlider("gravity", forcesDisabled)}
                  </div>
                </>
              )}

              {activeSheet === "display" && (
                <>
                  <div className="gv-sheet-grid is-three">
                    {renderSlider("nodeSize")}
                    {renderSlider("edgeThickness")}
                    {renderSlider("labelScale")}
                  </div>
                  {legend.length > 0 && (
                    <div className="gv-legend" aria-label="Legend">
                      {legend.map((item) => (
                        <span key={item.label} className="gv-legend-chip">
                          <span className="gv-legend-dot" style={{ background: item.color }} />
                          <span>{item.label}</span>
                          <span className="gv-legend-count">{item.count}</span>
                        </span>
                      ))}
                    </div>
                  )}
                </>
              )}

              {activeSheet === "filter" && (
                <div className="gv-filter-stack">
                  {renderSlider("minDegree")}
                  <label className="gv-switch-row" htmlFor="graph-hideOrphans">
                    <span>
                      <span className="gv-switch-title">Hide unlinked</span>
                      <span className="gv-switch-note">Notes with no links</span>
                    </span>
                    <input
                      id="graph-hideOrphans"
                      type="checkbox"
                      role="switch"
                      checked={settings.hideOrphans}
                      onChange={(e) => updateSettings({ hideOrphans: e.target.checked })}
                    />
                  </label>
                </div>
              )}
            </div>
          )}

          <div className="gv-dock" role="toolbar" aria-label="Graph settings">
            <div className="gv-dock-group" role="group" aria-label="Graph shape">
              {(
                [
                  { shape: "globe", label: "Globe", Icon: Globe },
                  { shape: "flat", label: "Flat", Icon: LayoutGrid },
                  { shape: "radial", label: "Radial", Icon: Orbit },
                  { shape: "ring", label: "Ring", Icon: Sparkles },
                ] as const
              ).map(({ shape, label, Icon }) => (
                <button
                  key={shape}
                  type="button"
                  className={`gv-dock-shape${settings.shape === shape ? " is-active" : ""}`}
                  aria-pressed={settings.shape === shape}
                  title={label}
                  onClick={() => updateSettings({ shape })}
                >
                  <Icon size={16} />
                  {settings.shape === shape && <span>{label}</span>}
                </button>
              ))}
            </div>

            <span className="gv-dock-sep" aria-hidden="true" />

            <div className="gv-dock-group" role="group" aria-label="Color mode">
              {(
                [
                  { mode: "folder", label: "Folder" },
                  { mode: "degree", label: "Degree" },
                  { mode: "uniform", label: "Uniform" },
                ] as const
              ).map(({ mode, label }) => (
                <button
                  key={mode}
                  type="button"
                  className={`gv-dock-chip${settings.colorMode === mode ? " is-active" : ""}`}
                  aria-pressed={settings.colorMode === mode}
                  onClick={() => updateSettings({ colorMode: mode })}
                >
                  {settings.colorMode === mode && <span className="gv-chip-dot" />}
                  {label}
                </button>
              ))}
            </div>

            <span className="gv-dock-sep" aria-hidden="true" />

            <label className="gv-dock-search">
              <Search size={14} />
              <input
                type="text"
                placeholder="Find a note"
                aria-label="Filter by title"
                value={settings.search}
                onChange={(e) => updateSettings({ search: e.target.value })}
                onKeyDown={(e) => {
                  if (e.key === "Enter") {
                    e.preventDefault();
                    handleFindNote();
                  } else if (e.key === "Escape" && settings.search !== "") {
                    e.preventDefault();
                    updateSettings({ search: "" });
                  }
                }}
              />
            </label>

            <span className="gv-dock-sep" aria-hidden="true" />

            <div className="gv-dock-group">
              {(
                [
                  { id: "forces", label: "Forces", Icon: Sun },
                  { id: "display", label: "Display", Icon: SlidersHorizontal },
                  { id: "filter", label: "Filter", Icon: FilterIcon },
                ] as const
              ).map(({ id, label, Icon }) => (
                <button
                  key={id}
                  type="button"
                  className={`gv-dock-tab${activeSheet === id ? " is-active" : ""}`}
                  aria-pressed={activeSheet === id}
                  onClick={() => setActiveSheet((cur) => (cur === id ? null : id))}
                >
                  <Icon size={14} />
                  <span>{label}</span>
                </button>
              ))}
              <button
                type="button"
                className="gv-dock-tab is-icon"
                title="Reset all graph settings"
                aria-label="Reset all graph settings"
                onClick={resetAll}
              >
                <RotateCcw size={14} />
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
