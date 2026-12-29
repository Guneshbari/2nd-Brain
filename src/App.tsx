import React, { Suspense, lazy, useEffect, useMemo, useState } from "react";
import {
  ArrowUpDown,
  Bot,
  Check,
  CheckSquare,
  ChevronDown,
  ChevronRight,
  ChevronsDownUp,
  Clock,
  FilePlus,
  FileText,
  Folder,
  FolderOpen,
  FolderPlus,
  Home,
  LayoutDashboard,
  Maximize2,
  Minimize2,
  Monitor,
  Moon,
  Network,
  PanelLeft,
  PanelRight,
  Plus,
  Search,
  Settings,
  Share2,
  Sliders,
  Sparkles,
  Sun,
  Trash2,
  User,
  X,
} from "lucide-react";
import { AppStateProvider, useAppState } from "./state/appStore";
import { VaultPicker } from "./components/VaultPicker";
import { Editor } from "./components/Editor";
import { CommandPalette } from "./components/CommandPalette";
import { VaultIconBadge } from "./components/VaultIconBadge";
import { ensureVaultIcon } from "./lib/vaultIcons";
import { ipc, TreeEntry } from "./api/ipc";

const SearchView = lazy(() =>
  import("./components/SearchView").then((m) => ({ default: m.SearchView }))
);
const GraphView = lazy(() =>
  import("./components/GraphView").then((m) => ({ default: m.GraphView }))
);
const DocumentViewer = lazy(() =>
  import("./components/Viewers").then((m) => ({ default: m.DocumentViewer }))
);
const AgentRunnerPanel = lazy(() =>
  import("./components/AgentRunnerPanel").then((m) => ({ default: m.AgentRunnerPanel }))
);
const AuthDialog = lazy(() =>
  import("./components/Dialogs").then((m) => ({ default: m.AuthDialog }))
);
const AccountSettingsDialog = lazy(() =>
  import("./components/Dialogs").then((m) => ({ default: m.AccountSettingsDialog }))
);
const VaultSettingsDialog = lazy(() =>
  import("./components/Dialogs").then((m) => ({ default: m.VaultSettingsDialog }))
);
const ShareDialog = lazy(() =>
  import("./components/Dialogs").then((m) => ({ default: m.ShareDialog }))
);

const IGNORED_SEGMENTS = new Set([
  ".context",
  ".obsidian",
  ".git",
  ".github",
  ".agents",
  ".claude",
  ".codex",
  "__pycache__",
  "node_modules",
]);

function isHiddenPath(relPath: string): boolean {
  const parts = relPath.split(/[\\/]/);
  return parts.some((p) => IGNORED_SEGMENTS.has(p) || (p.startsWith(".") && p.length > 1));
}

function displayNoteName(pathOrName: string): string {
  const base = pathOrName.split(/[\\/]/).pop() || pathOrName;
  return base.replace(/\.(md|markdown)$/i, "");
}

function shortenVaultPath(fullPath: string): string {
  const homeMatch = fullPath.match(/^\/home\/[^/]+(.*)$/);
  const short = homeMatch ? homeMatch[1] || "/" : fullPath;
  return short.length > 32 ? short.slice(0, 29) + "..." : short;
}

interface TreeNode {
  name: string;
  path: string;
  isDir: boolean;
  entry?: TreeEntry;
  children: TreeNode[];
}

function buildNestedTree(entries: TreeEntry[], sortMode: "recent" | "az" | "za"): TreeNode[] {
  const root: TreeNode = { name: "", path: "", isDir: true, children: [] };
  const dirMap = new Map<string, TreeNode>();
  dirMap.set("", root);

  const ensureDir = (dirPath: string): TreeNode => {
    const existing = dirMap.get(dirPath);
    if (existing) return existing;
    const parts = dirPath.split("/").filter(Boolean);
    const parentPath = parts.slice(0, -1).join("/");
    const parent = ensureDir(parentPath);
    const node: TreeNode = {
      name: parts[parts.length - 1],
      path: dirPath,
      isDir: true,
      children: [],
    };
    parent.children.push(node);
    dirMap.set(dirPath, node);
    return node;
  };

  for (const entry of entries) {
    const norm = entry.path.replace(/\\/g, "/").replace(/^\/+/, "");
    if (!norm || isHiddenPath(norm)) continue;
    const isDir = entry.kind === "folder" || entry.isDir === true || entry.is_dir === true;
    if (isDir) {
      const d = ensureDir(norm);
      d.entry = entry;
    } else {
      const parts = norm.split("/").filter(Boolean);
      const parentPath = parts.slice(0, -1).join("/");
      const parent = ensureDir(parentPath);
      parent.children.push({
        name: entry.name || parts[parts.length - 1],
        path: norm,
        isDir: false,
        entry,
        children: [],
      });
    }
  }

  const sortNodes = (nodes: TreeNode[]) => {
    nodes.sort((a, b) => {
      if (a.isDir !== b.isDir) return a.isDir ? -1 : 1;
      const cmp = a.name.localeCompare(b.name, undefined, { sensitivity: "base" });
      return sortMode === "za" ? -cmp : cmp;
    });
    for (const n of nodes) {
      if (n.isDir) sortNodes(n.children);
    }
  };
  sortNodes(root.children);
  return root.children;
}

const FOLDER_COLORS = [
  "var(--sb-folder-1)",
  "var(--sb-folder-2)",
  "var(--sb-folder-3)",
  "var(--sb-folder-4)",
  "var(--sb-folder-5)",
];

const DashboardView: React.FC = () => {
  const [templates, setTemplates] = useState<string[]>([]);
  useEffect(() => {
    fetch("/dashboard-templates/DEPLOYMENTS.json")
      .then((r) => (r.ok ? r.json() : {}))
      .then((d) => setTemplates(Object.keys(d || {})))
      .catch(() => setTemplates([]));
  }, []);

  return (
    <div className="sb-page">
      <div className="sb-page-header">
        <div>
          <h2 className="sb-page-title">Dashboards</h2>
          <p className="sb-page-subtitle">
            {templates.length} built-in dashboard templates available in this workspace.
          </p>
        </div>
      </div>
      <div className="sb-list-grid">
        {templates.slice(0, 12).map((t) => (
          <div key={t} className="sb-list-tile">
            {t}
          </div>
        ))}
      </div>
    </div>
  );
};

const SkillsView: React.FC = () => {
  const [targets, setTargets] = useState<unknown[]>([]);
  useEffect(() => {
    ipc.skillsTargets().then((r) => setTargets(Array.isArray(r) ? r : [])).catch(() => setTargets([]));
  }, []);

  return (
    <div className="sb-page">
      <div className="sb-page-header">
        <div>
          <h2 className="sb-page-title">Skills</h2>
          <p className="sb-page-subtitle">
            Detected {targets.length} local skill target location{targets.length === 1 ? "" : "s"}.
          </p>
        </div>
      </div>
      <pre className="sb-terminal" style={{ marginTop: 0 }}>
        {JSON.stringify(targets, null, 2)}
      </pre>
    </div>
  );
};

const WorkspaceShell: React.FC = () => {
  const {
    vault,
    recentVaults,
    tree,
    openTabs,
    activeFile,
    activeView,
    setActiveView,
    selectFile,
    closeTab,
    refreshTree,
    createNoteInVault,
    createFolderInVault,
    openVaultByPath,
    closeVault,
    vaultIcon,
    serverUrl,
    theme,
    toggleTheme,
    setShowAuthDialog,
    setShowAccountSettings,
    setShowVaultSettings,
    setShowShareDialog,
    statusMessage,
  } = useAppState();

  const [sidebarOpen, setSidebarOpen] = useState(true);
  const [rightPanelOpen, setRightPanelOpen] = useState(false);
  const [vaultMenuOpen, setVaultMenuOpen] = useState(false);
  const [sortMenuOpen, setSortMenuOpen] = useState(false);
  const [activityOpen, setActivityOpen] = useState(false);
  const [focusMode, setFocusMode] = useState(false);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});
  const [sortMode, setSortMode] = useState<"recent" | "az" | "za">("az");
  const [selectMode, setSelectMode] = useState(false);
  const [selectedPaths, setSelectedPaths] = useState<string[]>([]);
  const [creating, setCreating] = useState<"note" | "folder" | null>(null);
  const [newName, setNewName] = useState("");
  const [pickingHome, setPickingHome] = useState(false);
  const [homeNotePath, setHomeNotePath] = useState<string | null>(null);

  useEffect(() => {
    if (!vault?.path) {
      setHomeNotePath(null);
      return;
    }
    try {
      setHomeNotePath(localStorage.getItem(`sb.homeNote.${vault.path}`));
    } catch {
      setHomeNotePath(null);
    }
  }, [vault?.path]);

  const setHomeNote = (path: string | null) => {
    setHomeNotePath(path);
    setPickingHome(false);
    if (!vault?.path) return;
    try {
      if (path) localStorage.setItem(`sb.homeNote.${vault.path}`, path);
      else localStorage.removeItem(`sb.homeNote.${vault.path}`);
    } catch {
      // ignore storage errors
    }
  };

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const mod = e.ctrlKey || e.metaKey;
      const key = e.key.toLowerCase();
      const target = e.target as HTMLElement | null;
      const isEditing =
        Boolean(target) &&
        (target!.tagName === "INPUT" ||
          target!.tagName === "TEXTAREA" ||
          target!.tagName === "SELECT" ||
          target!.isContentEditable);

      if (e.key === "Escape") {
        if (vaultMenuOpen || sortMenuOpen || activityOpen || pickingHome || creating) {
          e.preventDefault();
          setVaultMenuOpen(false);
          setSortMenuOpen(false);
          setActivityOpen(false);
          setPickingHome(false);
          setCreating(null);
          return;
        }
        if (focusMode && !paletteOpen) {
          e.preventDefault();
          setFocusMode(false);
        }
        return;
      }

      if (!mod) return;

      // App-scoped shortcuts chosen to avoid OS/window-manager conflicts
      if ((key === "k" || key === "p") && !e.shiftKey && !e.altKey) {
        e.preventDefault();
        setPaletteOpen((open) => !open);
      } else if (key === "n" && !e.shiftKey && !e.altKey) {
        e.preventDefault();
        setSidebarOpen(true);
        setFocusMode(false);
        setCreating("note");
        setNewName("");
      } else if (key === "n" && e.shiftKey && !e.altKey) {
        e.preventDefault();
        setSidebarOpen(true);
        setFocusMode(false);
        setCreating("folder");
        setNewName("");
      } else if (e.key === "\\" && !e.shiftKey && !e.altKey) {
        e.preventDefault();
        if (focusMode) setFocusMode(false);
        setSidebarOpen((o) => !o);
      } else if (key === "e" && e.shiftKey && !e.altKey) {
        e.preventDefault();
        setRightPanelOpen((o) => !o);
      } else if (key === "f" && e.shiftKey && !e.altKey) {
        e.preventDefault();
        setActiveView("search");
      } else if (key === "g" && e.shiftKey && !e.altKey) {
        e.preventDefault();
        setActiveView(activeView === "graph" ? "editor" : "graph");
      } else if (key === "l" && e.shiftKey && !e.altKey) {
        e.preventDefault();
        toggleTheme();
      } else if (e.key === "," && !e.shiftKey && !e.altKey) {
        e.preventDefault();
        setShowVaultSettings(true, "general");
      } else if ((e.key === "," || e.key === "<") && e.shiftKey && !e.altKey) {
        e.preventDefault();
        setShowAccountSettings(true);
      } else if (key === "w" && !e.shiftKey && !e.altKey && openTabs.length > 0 && activeFile) {
        e.preventDefault();
        closeTab(activeFile.path);
      } else if ((e.key === "PageDown" || e.key === "PageUp") && !e.shiftKey && !e.altKey && openTabs.length > 1) {
        e.preventDefault();
        const curIdx = openTabs.findIndex((t) => t.path === activeFile?.path);
        const delta = e.key === "PageDown" ? 1 : -1;
        const nextIdx = (curIdx + delta + openTabs.length) % openTabs.length;
        void selectFile(openTabs[nextIdx]);
      } else if (isEditing && key === "b") {
        // Leave text-editing shortcuts intact inside inputs/CodeMirror.
        return;
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    activeFile,
    activeView,
    activityOpen,
    closeTab,
    creating,
    focusMode,
    openTabs,
    paletteOpen,
    pickingHome,
    selectFile,
    setActiveView,
    setShowAccountSettings,
    setShowVaultSettings,
    sortMenuOpen,
    toggleTheme,
    vaultMenuOpen,
  ]);

  useEffect(() => {
    if (!vaultMenuOpen && !sortMenuOpen && !activityOpen) return;
    const onPointerDown = (e: PointerEvent) => {
      const el = e.target as HTMLElement | null;
      if (
        el?.closest(".sb-popover-menu") ||
        el?.closest(".sb-vault-header") ||
        el?.closest("[aria-label='Sort notes']") ||
        el?.closest("[aria-label='Activity']")
      ) {
        return;
      }
      setVaultMenuOpen(false);
      setSortMenuOpen(false);
      setActivityOpen(false);
    };
    window.addEventListener("pointerdown", onPointerDown);
    return () => window.removeEventListener("pointerdown", onPointerDown);
  }, [vaultMenuOpen, sortMenuOpen, activityOpen]);

  const handleMenuKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    const items = Array.from(
      e.currentTarget.querySelectorAll<HTMLButtonElement>("button:not(:disabled)")
    );
    if (items.length === 0) return;
    const cur = items.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === "ArrowDown") {
      e.preventDefault();
      items[(cur + 1) % items.length].focus();
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      items[(cur - 1 + items.length) % items.length].focus();
    } else if (e.key === "Home") {
      e.preventDefault();
      items[0].focus();
    } else if (e.key === "End") {
      e.preventDefault();
      items[items.length - 1].focus();
    }
  };

  const handleTreeKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    const rows = Array.from(
      e.currentTarget.querySelectorAll<HTMLButtonElement>("button.sb-tree-row")
    );
    if (rows.length === 0) return;
    const cur = rows.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === "ArrowDown") {
      e.preventDefault();
      rows[Math.min(cur + 1, rows.length - 1)].focus();
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      rows[Math.max(cur - 1, 0)].focus();
    } else if (e.key === "Home") {
      e.preventDefault();
      rows[0].focus();
    } else if (e.key === "End") {
      e.preventDefault();
      rows[rows.length - 1].focus();
    }
  };

  const nestedTree = useMemo(() => buildNestedTree(tree, sortMode), [tree, sortMode]);

  const toggleFolder = (path: string) => {
    setExpanded((prev) => ({ ...prev, [path]: !prev[path] }));
  };

  const handleCreateSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = newName.trim();
    const mode = creating;
    setCreating(null);
    setNewName("");
    if (!trimmed || !mode) return;
    try {
      if (mode === "note") {
        await createNoteInVault("", trimmed);
      } else {
        await createFolderInVault("", trimmed);
      }
    } catch {
      // Errors surface via app statusMessage or IPC layer.
    }
  };

  if (!vault) {
    return (
      <>
        <VaultPicker />
        <AuthDialog />
        <AccountSettingsDialog />
      </>
    );
  }

  const vaultName = vault.name || vault.path.split("/").pop() || "Vault";
  const showSidebar = sidebarOpen && !focusMode;

  const renderNodes = (nodes: TreeNode[], depth: number): React.ReactNode =>
    nodes.map((node, idx) => {
      const padLeft = 8 + depth * 14;
      if (node.isDir) {
        const isOpen = !!expanded[node.path];
        const color = FOLDER_COLORS[(depth + idx) % FOLDER_COLORS.length];
        return (
          <React.Fragment key={node.path}>
            <button
              type="button"
              className="sb-tree-row"
              style={{ paddingLeft: padLeft }}
              onClick={() => toggleFolder(node.path)}
              title={node.path}
            >
              {isOpen ? (
                <ChevronDown size={13} style={{ flexShrink: 0, opacity: 0.55 }} />
              ) : (
                <ChevronRight size={13} style={{ flexShrink: 0, opacity: 0.55 }} />
              )}
              {isOpen ? (
                <FolderOpen size={14} style={{ flexShrink: 0, color }} />
              ) : (
                <Folder size={14} style={{ flexShrink: 0, color }} />
              )}
              <span className="sb-tree-label">{node.name}</span>
            </button>
            {isOpen && node.children.length > 0 && renderNodes(node.children, depth + 1)}
          </React.Fragment>
        );
      }
      const isActive = activeFile?.path === node.path;
      const isSelected = selectedPaths.includes(node.path);
      return (
        <button
          key={node.path}
          type="button"
          className={`sb-tree-row${isActive ? " active" : ""}`}
          style={{ paddingLeft: padLeft + (depth > 0 ? 12 : 4) }}
          onClick={() => {
            if (selectMode) {
              setSelectedPaths((prev) =>
                prev.includes(node.path)
                  ? prev.filter((p) => p !== node.path)
                  : [...prev, node.path]
              );
              return;
            }
            if (node.entry) void selectFile(node.entry);
          }}
          title={node.path}
        >
          {selectMode && (
            <input
              type="checkbox"
              checked={isSelected}
              readOnly
              aria-label={`Select ${displayNoteName(node.name)}`}
              style={{ margin: 0, flexShrink: 0, accentColor: "var(--sb-accent)" }}
            />
          )}
          <FileText size={13} style={{ flexShrink: 0, opacity: isActive ? 0.95 : 0.55 }} />
          <span className="sb-tree-label">{displayNoteName(node.name)}</span>
        </button>
      );
    });

  const noteEntries = tree.filter((e) => !e.isDir && !e.path.split("/").some((s) => IGNORED_SEGMENTS.has(s)));
  const isSynced = Boolean(serverUrl && serverUrl.trim().length > 0);
  const handleBatchDelete = async () => {
    if (selectedPaths.length === 0) return;
    try {
      await ipc.deleteFilesBatch(selectedPaths, vault.epoch ?? null, false);
      setSelectedPaths([]);
      setSelectMode(false);
      await refreshTree();
    } catch {
      // ignore error in UI layer
    }
  };

  return (
    <div className="sb-shell">
      {showSidebar && (
        <aside className="sb-sidebar" aria-label="Workspace sidebar">
          <div className="sb-vault-menu-anchor">
            <button
              type="button"
              className="sb-vault-header"
              onClick={() => setVaultMenuOpen((o) => !o)}
              title="Vault menu"
              aria-label="Vault menu"
              aria-expanded={vaultMenuOpen}
            >
              <VaultIconBadge config={vaultIcon} size={30} />
              <span className="sb-vault-meta">
                <span className="sb-vault-name">
                  <span>{vaultName}</span>
                  <ChevronDown size={13} style={{ opacity: 0.55 }} />
                </span>
                <span className="sb-vault-path">{shortenVaultPath(vault.path)}</span>
              </span>
            </button>

            {vaultMenuOpen && (
              <div
                className="sb-popover-menu"
                role="menu"
                aria-label="Vault menu"
                onKeyDown={handleMenuKeyDown}
              >
                <div className="sb-popover-label">Vaults ({Math.max(1, recentVaults.length)})</div>
                {(recentVaults.length > 0 ? recentVaults : [vault]).slice(0, 6).map((v) => {
                  const vIcon =
                    v.path === vault.path
                      ? vaultIcon
                      : ensureVaultIcon(
                          v.path,
                          recentVaults.map((r) => r.path).filter((p) => p !== v.path)
                        );
                  return (
                    <button
                      key={v.path}
                      type="button"
                      role="menuitem"
                      className={`sb-popover-item${v.path === vault.path ? " active" : ""}`}
                      onClick={() => {
                        setVaultMenuOpen(false);
                        if (v.path !== vault.path) void openVaultByPath(v.path);
                      }}
                    >
                      <VaultIconBadge config={vIcon} size={18} />
                      <span className="sb-tree-label">{v.name || v.path.split("/").pop()}</span>
                      {v.path === vault.path && <Check size={13} />}
                    </button>
                  );
                })}
                <div className="sb-popover-sep" />
                <button
                  type="button"
                  role="menuitem"
                  className="sb-popover-item"
                  onClick={() => {
                    setVaultMenuOpen(false);
                    setShowVaultSettings(true, "vaults");
                  }}
                >
                  <Plus size={13} /> New vault
                </button>
                <button
                  type="button"
                  role="menuitem"
                  className="sb-popover-item"
                  onClick={() => {
                    setVaultMenuOpen(false);
                    setShowVaultSettings(true, "vaults");
                  }}
                >
                  <FolderOpen size={13} /> Manage vaults
                </button>
                <button
                  type="button"
                  role="menuitem"
                  className="sb-popover-item"
                  onClick={() => {
                    setVaultMenuOpen(false);
                    setShowVaultSettings(true, "general");
                  }}
                >
                  <Settings size={13} /> Settings
                </button>
                <div className="sb-popover-sep" />
                <button
                  type="button"
                  role="menuitem"
                  className="sb-popover-item"
                  onClick={() => {
                    setVaultMenuOpen(false);
                    void closeVault();
                  }}
                >
                  <Home size={14} /> Home
                </button>
              </div>
            )}
          </div>

          <div className="sb-home-section">
            <span className="sb-section-label">Home</span>
            {homeNotePath ? (
              <div className="sb-home-pinned">
                <button
                  type="button"
                  className="sb-home-pinned-open"
                  onClick={() => {
                    const entry = noteEntries.find((n) => n.path === homeNotePath) ?? {
                      path: homeNotePath,
                      name: homeNotePath.split("/").pop() || homeNotePath,
                    };
                    void selectFile(entry);
                  }}
                >
                  <Home size={13} />
                  <span className="sb-tree-label">{displayNoteName(homeNotePath)}</span>
                </button>
                <button
                  type="button"
                  className="sb-icon-btn sb-icon-btn-sm"
                  aria-label="Clear home note"
                  title="Clear home note"
                  onClick={() => setHomeNote(null)}
                >
                  <X size={12} />
                </button>
              </div>
            ) : (
              <button
                type="button"
                className="sb-home-btn"
                onClick={() => {
                  if (activeFile) setHomeNote(activeFile.path);
                  else setPickingHome((p) => !p);
                }}
              >
                <Home size={13} />
                <span>Set a home</span>
              </button>
            )}
            {pickingHome && !homeNotePath && (
              <div className="sb-home-picker">
                {noteEntries.length === 0 ? (
                  <div style={{ fontSize: 11.5, color: "var(--sb-muted)", padding: "6px 8px" }}>
                    No notes yet.
                  </div>
                ) : (
                  noteEntries.slice(0, 10).map((n) => (
                    <button
                      key={n.path}
                      type="button"
                      className="sb-tree-row"
                      onClick={() => setHomeNote(n.path)}
                    >
                      <FileText size={12} style={{ opacity: 0.6 }} />
                      <span className="sb-tree-label">{displayNoteName(n.name || n.path)}</span>
                    </button>
                  ))
                )}
              </div>
            )}
          </div>

          <div className="sb-notes-header">
            <span className="sb-section-label">Notes</span>
            <div className="sb-icon-actions">
              <button
                type="button"
                className="sb-icon-btn sb-icon-btn-sm"
                title="New Note"
                aria-label="New Note"
                onClick={() => {
                  setCreating("note");
                  setNewName("");
                }}
              >
                <FilePlus size={13} />
              </button>
              <button
                type="button"
                className="sb-icon-btn sb-icon-btn-sm"
                title="New Folder"
                aria-label="New Folder"
                onClick={() => {
                  setCreating("folder");
                  setNewName("");
                }}
              >
                <FolderPlus size={13} />
              </button>
              <button
                type="button"
                className="sb-icon-btn sb-icon-btn-sm"
                title="Collapse All"
                aria-label="Collapse All"
                onClick={() => setExpanded({})}
              >
                <ChevronsDownUp size={13} />
              </button>
              <div style={{ position: "relative" }}>
                <button
                  type="button"
                  className={`sb-icon-btn sb-icon-btn-sm${sortMenuOpen ? " active" : ""}`}
                  title="Sort notes"
                  aria-label="Sort notes"
                  aria-expanded={sortMenuOpen}
                  onClick={() => setSortMenuOpen((s) => !s)}
                >
                  <ArrowUpDown size={13} />
                </button>
                {sortMenuOpen && (
                  <div
                    className="sb-popover-menu sb-popover-right"
                    role="menu"
                    aria-label="Sort notes by"
                    onKeyDown={handleMenuKeyDown}
                  >
                    <div className="sb-popover-label">Sort notes by</div>
                    {(
                      [
                        { id: "recent", label: "Recently modified" },
                        { id: "az", label: "Names (A–Z)" },
                        { id: "za", label: "Names (Z–A)" },
                      ] as const
                    ).map((opt) => (
                      <button
                        key={opt.id}
                        type="button"
                        role="menuitem"
                        className={`sb-popover-item${sortMode === opt.id ? " active" : ""}`}
                        onClick={() => {
                          setSortMode(opt.id);
                          setSortMenuOpen(false);
                        }}
                      >
                        <span style={{ flex: 1 }}>{opt.label}</span>
                        {sortMode === opt.id && <Check size={13} />}
                      </button>
                    ))}
                  </div>
                )}
              </div>
              <button
                type="button"
                className={`sb-icon-btn sb-icon-btn-sm${selectMode ? " active" : ""}`}
                title="Select notes"
                aria-label="Select notes"
                aria-pressed={selectMode}
                onClick={() => {
                  setSelectMode((m) => !m);
                  setSelectedPaths([]);
                }}
              >
                <CheckSquare size={13} />
              </button>
            </div>
          </div>

          {selectMode && selectedPaths.length > 0 && (
            <div className="sb-select-bar">
              <span>{selectedPaths.length} selected</span>
              <button
                type="button"
                className="sb-btn sb-btn-danger"
                style={{ height: 24, padding: "0 8px", fontSize: 11.5 }}
                onClick={() => void handleBatchDelete()}
              >
                <Trash2 size={11} /> Delete
              </button>
            </div>
          )}

          {creating && (
            <form onSubmit={(e) => void handleCreateSubmit(e)}>
              <input
                className="sb-inline-input"
                autoFocus
                placeholder={creating === "note" ? "Note title..." : "Folder name..."}
                value={newName}
                onChange={(e) => setNewName(e.target.value)}
                onBlur={() => setCreating(null)}
                onKeyDown={(e) => {
                  if (e.key === "Escape") setCreating(null);
                }}
              />
            </form>
          )}

          <div className="sb-tree" onKeyDown={handleTreeKeyDown}>
            {renderNodes(nestedTree, 0)}
          </div>

          <div className="sb-sidebar-footer">
            <div className="sb-sync-card">
              <div className="sb-sync-meta">
                <Monitor size={13} style={{ flexShrink: 0, opacity: 0.75 }} />
                <span>{isSynced ? "Sync configured" : "On this device only"}</span>
              </div>
              <button
                type="button"
                className="sb-sync-btn"
                onClick={() => setShowAuthDialog(true)}
              >
                {isSynced ? "Manage" : "Turn on sync"}
              </button>
            </div>

            <button
              type="button"
              className="sb-account-btn"
              onClick={() => setShowAccountSettings(true)}
              title="Account & App Settings"
              aria-label="Account & App Settings"
            >
              <span className="sb-avatar">
                <User size={13} />
              </span>
              <span style={{ minWidth: 0, flex: 1 }}>
                <div
                  style={{
                    fontSize: 14,
                    fontWeight: 600,
                    color: "var(--sb-text)",
                    overflow: "hidden",
                    textOverflow: "ellipsis",
                    whiteSpace: "nowrap",
                  }}
                >
                  {vaultName}
                </div>
                <div style={{ fontSize: 12.5, color: "var(--sb-muted)" }}>
                  {isSynced ? "Connected · synced" : "Local · not synced"}
                </div>
              </span>
            </button>
          </div>
        </aside>
      )}

      <main className="sb-main">
        <header className="sb-topbar">
          <button
            type="button"
            className="sb-icon-btn"
            onClick={() => {
              if (focusMode) setFocusMode(false);
              setSidebarOpen((o) => !o);
            }}
            title="Toggle Sidebar (Ctrl+\)"
            aria-label="Toggle Sidebar"
            aria-pressed={sidebarOpen}
          >
            <PanelLeft size={16} />
          </button>

          <button
            type="button"
            className="sb-icon-btn"
            onClick={() => setPaletteOpen(true)}
            title="Search / Quick Jump (Ctrl+K)"
            aria-label="Search and Command Palette"
          >
            <Search size={16} />
          </button>

          <button
            type="button"
            className="sb-icon-btn"
            onClick={() => {
              setSidebarOpen(true);
              setFocusMode(false);
              setCreating("note");
              setNewName("");
            }}
            title="New Note (Ctrl+N)"
            aria-label="New Note"
          >
            <Plus size={16} />
          </button>

          <div
            className="sb-tabs"
            role="tablist"
            aria-label="Open documents"
            onKeyDown={(e) => {
              if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
              const tabs = Array.from(e.currentTarget.querySelectorAll<HTMLElement>("[role='tab']"));
              if (tabs.length < 2) return;
              const idx = tabs.indexOf(document.activeElement as HTMLElement);
              if (idx === -1) return;
              e.preventDefault();
              const next = (idx + (e.key === "ArrowRight" ? 1 : -1) + tabs.length) % tabs.length;
              tabs[next].focus();
              void selectFile(openTabs[next]);
            }}
          >
            {openTabs.map((tab) => {
              const isTabActive = activeFile?.path === tab.path && activeView === "editor";
              return (
                <div
                  key={tab.path}
                  className={`sb-tab${isTabActive ? " active" : ""}`}
                  onClick={() => void selectFile(tab)}
                  role="tab"
                  aria-selected={isTabActive}
                  tabIndex={isTabActive ? 0 : -1}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      void selectFile(tab);
                    }
                  }}
                >
                  <FileText size={12} style={{ opacity: 0.65, flexShrink: 0 }} />
                  <span className="sb-tab-title">{displayNoteName(tab.name || tab.path)}</span>
                  <button
                    type="button"
                    className="sb-tab-close"
                    title="Close Tab"
                    aria-label={`Close ${displayNoteName(tab.name || tab.path)}`}
                    onClick={(e) => {
                      e.stopPropagation();
                      closeTab(tab.path);
                    }}
                  >
                    <X size={11} />
                  </button>
                </div>
              );
            })}
          </div>

          <div className="sb-topbar-pill" style={{ position: "relative" }}>
            <button
              type="button"
              className={`sb-icon-btn sb-icon-btn-sm${activityOpen ? " active" : ""}`}
              onClick={() => setActivityOpen((o) => !o)}
              title="Activity"
              aria-label="Activity"
              aria-expanded={activityOpen}
            >
              <Clock size={14} />
            </button>
            <button
              type="button"
              className={`sb-icon-btn sb-icon-btn-sm${activeView === "graph" ? " active" : ""}`}
              onClick={() => {
                setActivityOpen(false);
                setActiveView(activeView === "graph" ? "editor" : "graph");
              }}
              title="Knowledge Graph (Ctrl+Shift+G)"
              aria-label="Knowledge Graph"
              aria-pressed={activeView === "graph"}
            >
              <Network size={15} />
            </button>
            <button
              type="button"
              className={`sb-icon-btn sb-icon-btn-sm${rightPanelOpen ? " active" : ""}`}
              onClick={() => {
                setActivityOpen(false);
                setRightPanelOpen((o) => !o);
              }}
              title="Workspace Panel (Ctrl+Shift+E)"
              aria-label="Workspace Panel"
              aria-pressed={rightPanelOpen}
            >
              <PanelRight size={15} />
            </button>
            {activityOpen && (
              <div className="sb-popover-menu sb-popover-activity" role="dialog" aria-label="Activity">
                <strong style={{ fontSize: 12.5, display: "block", marginBottom: 4 }}>
                  No activity yet
                </strong>
                <span style={{ fontSize: 12, color: "var(--sb-muted)", lineHeight: 1.45 }}>
                  Changes sync when you create, delete, or rename notes and folders, or edit notes together.
                </span>
              </div>
            )}
          </div>
        </header>

        <div className="sb-workspace-body">
          <div className="sb-viewport">
            <Suspense
              fallback={
                <div className="editor-empty" style={{ fontSize: 13 }}>
                  Loading…
                </div>
              }
            >
              {activeView === "editor" && (
                <Editor focusMode={focusMode} onToggleFocusMode={() => setFocusMode((f) => !f)} />
              )}
              {activeView === "search" && <SearchView />}
              {activeView === "graph" && <GraphView />}
              {activeView === "dashboard" && <DashboardView />}
              {activeView === "agents" && <AgentRunnerPanel />}
              {activeView === "skills" && <SkillsView />}
              {activeView === "viewer" && activeFile && <DocumentViewer path={activeFile.path} />}
            </Suspense>
          </div>

          {rightPanelOpen && (
            <aside className="sb-right-panel" aria-label="Workspace tools">
              <div className="sb-right-panel-head">
                <span className="sb-section-label">Workspace</span>
                <button
                  type="button"
                  className="sb-icon-btn sb-dialog-close"
                  aria-label="Close panel"
                  title="Close panel"
                  onClick={() => setRightPanelOpen(false)}
                >
                  <X size={14} />
                </button>
              </div>
              <nav className="sb-right-nav" aria-label="Workspace views">
                <button
                  type="button"
                  className={`sb-nav-item${activeView === "editor" ? " active" : ""}`}
                  onClick={() => setActiveView("editor")}
                >
                  <FileText size={14} /> Notes
                </button>
                <button
                  type="button"
                  className={`sb-nav-item${activeView === "search" ? " active" : ""}`}
                  onClick={() => setActiveView("search")}
                >
                  <Search size={14} /> Search
                </button>
                <button
                  type="button"
                  className={`sb-nav-item${activeView === "graph" ? " active" : ""}`}
                  onClick={() => setActiveView("graph")}
                >
                  <Network size={14} /> Graph
                </button>
                <button
                  type="button"
                  className={`sb-nav-item${activeView === "dashboard" ? " active" : ""}`}
                  onClick={() => setActiveView("dashboard")}
                >
                  <LayoutDashboard size={14} /> Dashboards
                </button>
                <button
                  type="button"
                  className={`sb-nav-item${activeView === "agents" ? " active" : ""}`}
                  onClick={() => setActiveView("agents")}
                >
                  <Bot size={14} /> Agents
                </button>
                <button
                  type="button"
                  className={`sb-nav-item${activeView === "skills" ? " active" : ""}`}
                  onClick={() => setActiveView("skills")}
                >
                  <Sparkles size={14} /> Skills
                </button>
              </nav>

              <div className="sb-right-divider" />

              <div className="sb-right-nav">
                <button type="button" className="sb-nav-item" onClick={toggleTheme}>
                  {theme === "dark" ? <Sun size={14} /> : <Moon size={14} />}
                  {theme === "dark" ? "Light mode" : "Dark mode"}
                </button>
                {activeView === "editor" && activeFile && (
                  <button
                    type="button"
                    className="sb-nav-item"
                    onClick={() => setFocusMode((f) => !f)}
                  >
                    {focusMode ? <Minimize2 size={14} /> : <Maximize2 size={14} />}
                    {focusMode ? "Exit Focus Mode" : "Focus Mode"}
                  </button>
                )}
                <button
                  type="button"
                  className="sb-nav-item"
                  onClick={() => setShowVaultSettings(true)}
                >
                  <Sliders size={14} /> Vault Settings
                </button>
                <button
                  type="button"
                  className="sb-nav-item"
                  onClick={() => setShowShareDialog(true)}
                >
                  <Share2 size={14} /> Share
                </button>
                <button
                  type="button"
                  className="sb-nav-item"
                  onClick={() => setShowAccountSettings(true)}
                >
                  <Settings size={14} /> Account &amp; settings
                </button>
              </div>
            </aside>
          )}
        </div>

        {statusMessage && <footer className="sb-statusbar">{statusMessage}</footer>}
      </main>

      <CommandPalette
        open={paletteOpen}
        onClose={() => setPaletteOpen(false)}
        onToggleFocusMode={() => setFocusMode((f) => !f)}
        onNewNote={() => {
          setSidebarOpen(true);
          setFocusMode(false);
          setCreating("note");
          setNewName("");
        }}
      />
      <Suspense fallback={null}>
        <AuthDialog />
        <AccountSettingsDialog />
        <VaultSettingsDialog />
        <ShareDialog />
      </Suspense>
    </div>
  );
};

export const App: React.FC = () => (
  <AppStateProvider>
    <WorkspaceShell />
  </AppStateProvider>
);

export default App;
