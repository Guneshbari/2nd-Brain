import React, { Suspense, lazy, useEffect, useMemo, useRef, useState } from "react";
import {
  Activity,
  Archive,
  ArrowUpDown,
  Bot,
  Check,
  CheckSquare,
  ChevronDown,
  ChevronRight,
  ChevronsDownUp,
  FilePlus,
  FileText,
  Folder,
  FolderKanban,
  FolderOpen,
  FolderPlus,
  Home,
  LayoutGrid,
  Network,
  PanelLeft,
  PanelRight,
  Pencil,
  Plus,
  Search,
  Settings,
  ShieldCheck,
  Sparkles,
  Trash2,
  Wand2,
  X,
} from "lucide-react";
import { AppStateProvider, useAppState } from "./state/appStore";
import { VaultPicker } from "./components/VaultPicker";
import { Editor } from "./components/Editor";
import { CommandPalette } from "./components/CommandPalette";
import { ActivitySidebar } from "./components/ActivitySidebar";
import { VaultIconBadge } from "./components/VaultIconBadge";
import { ensureVaultIcon } from "./lib/vaultIcons";
import { eventMatchesShortcut } from "./lib/shortcuts";
import {
  DEFAULT_THEME_PREFS,
  EDITOR_FONT_MAX,
  EDITOR_FONT_MIN,
  UI_FONT_MAX,
  UI_FONT_MIN,
} from "./lib/themePrefs";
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
const SkillsView = lazy(() =>
  import("./components/SkillsView").then((m) => ({ default: m.SkillsView }))
);
const OptimizerView = lazy(() =>
  import("./components/OptimizerView").then((m) => ({ default: m.OptimizerView }))
);
const OperatorsView = lazy(() =>
  import("./components/OperatorsView").then((m) => ({ default: m.OperatorsView }))
);
const ProjectIntelligenceView = lazy(() =>
  import("./components/ProjectIntelligenceView").then((m) => ({
    default: m.ProjectIntelligenceView,
  }))
);
const RemoteAccessView = lazy(() =>
  import("./components/RemoteAccessView").then((m) => ({
    default: m.RemoteAccessView,
  }))
);
const BackupsView = lazy(() =>
  import("./components/BackupsView").then((m) => ({
    default: m.BackupsView,
  }))
);
const SetupWizardModal = lazy(() =>
  import("./components/SetupWizardModal").then((m) => ({ default: m.SetupWizardModal }))
);
import {
  BUILT_IN_DASHBOARDS,
  clearActiveDashboardId,
  DASHBOARD_CHANGE_EVENT,
  getPinnedDashboardId,
} from "./components/BuiltInDashboards";
import {
  getHomeDashboardPath,
  HOME_DASHBOARD_EVENT,
  setHomeDashboardPath,
} from "./lib/dashboardTemplates";
import { HtmlDashboardGalleryModal } from "./components/HtmlDashboardGalleryModal";
const BuiltInDashboardView = lazy(() =>
  import("./components/BuiltInDashboards").then((m) => ({ default: m.BuiltInDashboardView }))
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
      if (sortMode === "recent" && !a.isDir && !b.isDir) {
        const diff = Number(b.entry?.mtime ?? 0) - Number(a.entry?.mtime ?? 0);
        if (diff !== 0) return diff;
      }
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
    shortcuts,
    toggleTheme,
    themePrefs,
    setThemePrefs,
    setShowAccountSettings,
    setShowVaultSettings,
    statusMessage,
  } = useAppState();

  const [sidebarOpen, setSidebarOpen] = useState(true);
  const [rightPanelOpen, setRightPanelOpen] = useState(false);
  const [vaultMenuOpen, setVaultMenuOpen] = useState(false);
  const [sortMenuOpen, setSortMenuOpen] = useState(false);
  const [focusMode, setFocusMode] = useState(false);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});
  const [sortMode, setSortMode] = useState<"recent" | "az" | "za">("az");
  const [selectMode, setSelectMode] = useState(false);
  const [selectedPaths, setSelectedPaths] = useState<string[]>([]);
  const [creating, setCreating] = useState<"note" | "folder" | null>(null);
  const [createParent, setCreateParent] = useState<string>("");
  const [newName, setNewName] = useState("");
  const [renamingPath, setRenamingPath] = useState<string | null>(null);
  const [renameDraft, setRenameDraft] = useState("");
  const [tabRenamingPath, setTabRenamingPath] = useState<string | null>(null);
  const [tabRenameDraft, setTabRenameDraft] = useState("");
  const [leftWidth, setLeftWidth] = useState<number>(() => {
    const saved = Number(window.localStorage.getItem("sb-left-sidebar-width"));
    return Number.isFinite(saved) && saved >= 220 && saved <= 460 ? saved : 260;
  });
  const [rightWidth, setRightWidth] = useState<number>(() => {
    const saved = Number(window.localStorage.getItem("sb-right-sidebar-width"));
    return Number.isFinite(saved) && saved >= 260 && saved <= 520 ? saved : 300;
  });
  const [draggingSide, setDraggingSide] = useState<"left" | "right" | null>(null);
  const vaultMenuRef = useRef<HTMLDivElement | null>(null);
  const sortMenuRef = useRef<HTMLDivElement | null>(null);
  const [htmlGalleryOpen, setHtmlGalleryOpen] = useState(false);
  const [setupOpen, setSetupOpen] = useState(false);
  const [homeHtmlPath, setHomeHtmlPath] = useState<string | null>(() =>
    getHomeDashboardPath(vault?.path)
  );
  const [homeDashboardId, setHomeDashboardId] = useState<string | null>(() =>
    getPinnedDashboardId()
  );

  useEffect(() => {
    setHomeDashboardId(getPinnedDashboardId());
    setHomeHtmlPath(getHomeDashboardPath(vault?.path));
    const onDashChange = () => setHomeDashboardId(getPinnedDashboardId());
    const onHomeHtmlChange = () => setHomeHtmlPath(getHomeDashboardPath(vault?.path));
    window.addEventListener(DASHBOARD_CHANGE_EVENT, onDashChange);
    window.addEventListener(HOME_DASHBOARD_EVENT, onHomeHtmlChange);
    return () => {
      window.removeEventListener(DASHBOARD_CHANGE_EVENT, onDashChange);
      window.removeEventListener(HOME_DASHBOARD_EVENT, onHomeHtmlChange);
    };
  }, [vault?.path]);

  const homeDashboard = useMemo(
    () =>
      homeDashboardId
        ? (BUILT_IN_DASHBOARDS.find((d) => d.id === homeDashboardId) ?? null)
        : null,
    [homeDashboardId]
  );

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
        if (vaultMenuOpen || sortMenuOpen || creating) {
          e.preventDefault();
          setVaultMenuOpen(false);
          setSortMenuOpen(false);
          setCreating(null);
          return;
        }
        if (focusMode && !paletteOpen) {
          e.preventDefault();
          setFocusMode(false);
        }
        return;
      }

      if (eventMatchesShortcut(e, shortcuts.palette) || (mod && key === "p" && !e.shiftKey && !e.altKey)) {
        e.preventDefault();
        setPaletteOpen((open) => !open);
      } else if (eventMatchesShortcut(e, shortcuts.newNote)) {
        e.preventDefault();
        startCreate("note", "");
      } else if (eventMatchesShortcut(e, shortcuts.newFolder)) {
        e.preventDefault();
        startCreate("folder", "");
      } else if (eventMatchesShortcut(e, shortcuts.toggleSidebar)) {
        e.preventDefault();
        if (focusMode) setFocusMode(false);
        setSidebarOpen((o) => !o);
      } else if (eventMatchesShortcut(e, shortcuts.toggleActivity)) {
        e.preventDefault();
        setRightPanelOpen((o) => !o);
      } else if (eventMatchesShortcut(e, shortcuts.search)) {
        e.preventDefault();
        setActiveView("search");
      } else if (eventMatchesShortcut(e, shortcuts.graph)) {
        e.preventDefault();
        setActiveView(activeView === "graph" ? "editor" : "graph");
      } else if (eventMatchesShortcut(e, shortcuts.toggleTheme)) {
        e.preventDefault();
        toggleTheme();
      } else if (
        eventMatchesShortcut(e, shortcuts.fontSizeUp) ||
        (mod && !e.altKey && (e.key === "+" || e.key === "="))
      ) {
        e.preventDefault();
        setThemePrefs({
          ...themePrefs,
          uiFontSize: Math.min(UI_FONT_MAX, themePrefs.uiFontSize + 1),
          editorFontSize: Math.min(EDITOR_FONT_MAX, themePrefs.editorFontSize + 1),
        });
      } else if (
        eventMatchesShortcut(e, shortcuts.fontSizeDown) ||
        (mod && !e.altKey && e.key === "-")
      ) {
        e.preventDefault();
        setThemePrefs({
          ...themePrefs,
          uiFontSize: Math.max(UI_FONT_MIN, themePrefs.uiFontSize - 1),
          editorFontSize: Math.max(EDITOR_FONT_MIN, themePrefs.editorFontSize - 1),
        });
      } else if (eventMatchesShortcut(e, shortcuts.fontSizeReset)) {
        e.preventDefault();
        setThemePrefs({
          ...themePrefs,
          uiFontSize: DEFAULT_THEME_PREFS.uiFontSize,
          editorFontSize: DEFAULT_THEME_PREFS.editorFontSize,
        });
      } else if (eventMatchesShortcut(e, shortcuts.vaultSettings)) {
        e.preventDefault();
        setShowVaultSettings(true, "general");
      } else if (eventMatchesShortcut(e, shortcuts.settings)) {
        e.preventDefault();
        setShowAccountSettings(true);
      } else if (eventMatchesShortcut(e, shortcuts.closeTab) && openTabs.length > 0 && activeFile) {
        e.preventDefault();
        closeTab(activeFile.path);
      } else if (eventMatchesShortcut(e, shortcuts.nextTab) && openTabs.length > 1) {
        e.preventDefault();
        const curIdx = openTabs.findIndex((t) => t.path === activeFile?.path);
        const nextIdx = (curIdx + 1) % openTabs.length;
        void selectFile(openTabs[nextIdx]);
      } else if (eventMatchesShortcut(e, shortcuts.prevTab) && openTabs.length > 1) {
        e.preventDefault();
        const curIdx = openTabs.findIndex((t) => t.path === activeFile?.path);
        const nextIdx = (curIdx - 1 + openTabs.length) % openTabs.length;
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
    closeTab,
    creating,
    focusMode,
    openTabs,
    paletteOpen,
    selectFile,
    setActiveView,
    setShowAccountSettings,
    setShowVaultSettings,
    shortcuts,
    sortMenuOpen,
    setThemePrefs,
    themePrefs,
    toggleTheme,
    vaultMenuOpen,
  ]);

  useEffect(() => {
    if (!vaultMenuOpen && !sortMenuOpen) return;
    const onPointerDown = (e: PointerEvent) => {
      const el = e.target as HTMLElement | null;
      if (
        el?.closest(".sb-popover-menu") ||
        el?.closest(".sb-vault-header") ||
        el?.closest("[aria-label='Sort notes']")
      ) {
        return;
      }
      setVaultMenuOpen(false);
      setSortMenuOpen(false);
    };
    window.addEventListener("pointerdown", onPointerDown);
    return () => window.removeEventListener("pointerdown", onPointerDown);
  }, [vaultMenuOpen, sortMenuOpen]);

  useEffect(() => {
    if (!vaultMenuOpen) return;
    const raf = window.requestAnimationFrame(() => {
      const target =
        vaultMenuRef.current?.querySelector<HTMLButtonElement>("button.active") ||
        vaultMenuRef.current?.querySelector<HTMLButtonElement>("button[role='menuitem']");
      target?.focus();
    });
    return () => window.cancelAnimationFrame(raf);
  }, [vaultMenuOpen]);

  useEffect(() => {
    if (!sortMenuOpen) return;
    const raf = window.requestAnimationFrame(() => {
      const target =
        sortMenuRef.current?.querySelector<HTMLButtonElement>("button.active") ||
        sortMenuRef.current?.querySelector<HTMLButtonElement>("button[role='menuitem']");
      target?.focus();
    });
    return () => window.cancelAnimationFrame(raf);
  }, [sortMenuOpen]);

  const startResize = (side: "left" | "right") => (e: React.PointerEvent<HTMLDivElement>) => {
    e.preventDefault();
    const startX = e.clientX;
    const startWidth = side === "left" ? leftWidth : rightWidth;
    setDraggingSide(side);
    const onMove = (ev: PointerEvent) => {
      const delta = ev.clientX - startX;
      if (side === "left") {
        const next = Math.min(460, Math.max(220, startWidth + delta));
        setLeftWidth(next);
        window.localStorage.setItem("sb-left-sidebar-width", String(Math.round(next)));
      } else {
        const next = Math.min(520, Math.max(260, startWidth - delta));
        setRightWidth(next);
        window.localStorage.setItem("sb-right-sidebar-width", String(Math.round(next)));
      }
    };
    const onUp = () => {
      setDraggingSide(null);
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  };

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

  const startCreate = (mode: "note" | "folder", parentPath = "") => {
    setSidebarOpen(true);
    setFocusMode(false);
    if (parentPath) {
      setExpanded((prev) => ({ ...prev, [parentPath]: true }));
    }
    setCreateParent(parentPath);
    setCreating(mode);
    setNewName("");
  };

  const handleCreateSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = newName.trim();
    const mode = creating;
    const parent = createParent;
    setCreating(null);
    setCreateParent("");
    setNewName("");
    if (!trimmed || !mode) return;
    try {
      if (mode === "note") {
        await createNoteInVault(parent, trimmed);
        if (parent) {
          setExpanded((prev) => ({ ...prev, [parent]: true }));
        }
      } else {
        await createFolderInVault(parent, trimmed);
        const newFolderPath = parent ? `${parent}/${trimmed}` : trimmed;
        setExpanded((prev) => ({
          ...prev,
          ...(parent ? { [parent]: true } : {}),
          [newFolderPath]: true,
        }));
      }
    } catch {
      // Errors surface via app statusMessage or IPC layer.
    }
  };

  if (!vault) {
    return (
      <>
        <VaultPicker />
        <AccountSettingsDialog />
      </>
    );
  }

  const vaultName = vault.name || vault.path.split("/").pop() || "Vault";
  const showSidebar = sidebarOpen && !focusMode;

  const renderNodes = (nodes: TreeNode[], depth: number): React.ReactNode =>
    nodes.map((node, idx) => {
      const padLeft = 8 + depth * 14;
      const isRenaming = renamingPath === node.path;
      if (node.isDir) {
        const isOpen = !!expanded[node.path];
        const isActiveFolder =
          !!activeFile?.path && activeFile.path.startsWith(`${node.path}/`);
        const color = FOLDER_COLORS[(depth + idx) % FOLDER_COLORS.length];
        return (
          <React.Fragment key={node.path}>
            <div className="sb-tree-row-wrap">
              {isRenaming ? (
                <form
                  style={{ flex: 1, paddingLeft: padLeft }}
                  onSubmit={(e) => {
                    e.preventDefault();
                    void handleRenameSubmit(node.path, true);
                  }}
                >
                  <input
                    className="sb-inline-input"
                    style={{ margin: "2px 0", width: "100%" }}
                    autoFocus
                    value={renameDraft}
                    onChange={(e) => setRenameDraft(e.target.value)}
                    onBlur={() => setRenamingPath(null)}
                    onKeyDown={(e) => {
                      if (e.key === "Escape") setRenamingPath(null);
                    }}
                  />
                </form>
              ) : (
                <>
                  <button
                    type="button"
                    className={`sb-tree-row${isActiveFolder ? " active-folder" : ""}`}
                    style={{ paddingLeft: padLeft }}
                    onClick={() => toggleFolder(node.path)}
                    title={node.path}
                  >
                    {isOpen ? (
                      <ChevronDown size={15} style={{ flexShrink: 0, opacity: isActiveFolder ? 0.9 : 0.6 }} />
                    ) : (
                      <ChevronRight size={15} style={{ flexShrink: 0, opacity: isActiveFolder ? 0.9 : 0.6 }} />
                    )}
                    {isOpen ? (
                      <FolderOpen size={17} style={{ flexShrink: 0, color }} />
                    ) : (
                      <Folder size={17} style={{ flexShrink: 0, color }} />
                    )}
                    <span className="sb-tree-label">{node.name}</span>
                  </button>
                  <div className="sb-tree-row-actions">
                    <button
                      type="button"
                      className="sb-tree-action-btn"
                      title={`New note in ${node.name}`}
                      aria-label={`New note in ${node.name}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        startCreate("note", node.path);
                      }}
                    >
                      <FilePlus size={14} />
                    </button>
                    <button
                      type="button"
                      className="sb-tree-action-btn"
                      title={`New folder in ${node.name}`}
                      aria-label={`New folder in ${node.name}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        startCreate("folder", node.path);
                      }}
                    >
                      <FolderPlus size={14} />
                    </button>
                    <button
                      type="button"
                      className="sb-tree-action-btn"
                      title="Rename folder"
                      aria-label={`Rename ${node.name}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        setRenamingPath(node.path);
                        setRenameDraft(node.name);
                      }}
                    >
                      <Pencil size={14} />
                    </button>
                    <button
                      type="button"
                      className="sb-tree-action-btn is-danger"
                      title="Delete empty folder"
                      aria-label={`Delete ${node.name}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        void handleDeleteSingle(node.path, true);
                      }}
                    >
                      <Trash2 size={14} />
                    </button>
                  </div>
                </>
              )}
            </div>
            {isOpen && creating && createParent === node.path && (
              <form
                onSubmit={(e) => void handleCreateSubmit(e)}
                style={{ paddingLeft: padLeft + 18, paddingRight: 8 }}
              >
                <input
                  className="sb-inline-input"
                  style={{ margin: "3px 0", width: "100%" }}
                  autoFocus
                  placeholder={
                    creating === "note"
                      ? `New note in ${node.name}...`
                      : `New folder in ${node.name}...`
                  }
                  value={newName}
                  onChange={(e) => setNewName(e.target.value)}
                  onBlur={() => {
                    setCreating(null);
                    setCreateParent("");
                  }}
                  onKeyDown={(e) => {
                    if (e.key === "Escape") {
                      setCreating(null);
                      setCreateParent("");
                    }
                  }}
                />
              </form>
            )}
            {isOpen && node.children.length > 0 && renderNodes(node.children, depth + 1)}
          </React.Fragment>
        );
      }
      const isActive = activeFile?.path === node.path;
      const isSelected = selectedPaths.includes(node.path);
      return (
        <div key={node.path} className="sb-tree-row-wrap">
          {isRenaming ? (
            <form
              style={{ flex: 1, paddingLeft: padLeft + (depth > 0 ? 12 : 4) }}
              onSubmit={(e) => {
                e.preventDefault();
                void handleRenameSubmit(node.path, false);
              }}
            >
              <input
                className="sb-inline-input"
                style={{ margin: "2px 0", width: "100%" }}
                autoFocus
                value={renameDraft}
                onChange={(e) => setRenameDraft(e.target.value)}
                onBlur={() => setRenamingPath(null)}
                onKeyDown={(e) => {
                  if (e.key === "Escape") setRenamingPath(null);
                }}
              />
            </form>
          ) : (
            <>
              <button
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
              {!selectMode && (
                <div className="sb-tree-row-actions">
                  <button
                    type="button"
                    className="sb-tree-action-btn"
                    title="Rename note"
                    aria-label={`Rename ${displayNoteName(node.name)}`}
                    onClick={(e) => {
                      e.stopPropagation();
                      setRenamingPath(node.path);
                      setRenameDraft(node.name);
                    }}
                  >
                    <Pencil size={12} />
                  </button>
                  <button
                    type="button"
                    className="sb-tree-action-btn is-danger"
                    title="Delete note"
                    aria-label={`Delete ${displayNoteName(node.name)}`}
                    onClick={(e) => {
                      e.stopPropagation();
                      void handleDeleteSingle(node.path, false);
                    }}
                  >
                    <Trash2 size={12} />
                  </button>
                </div>
              )}
            </>
          )}
        </div>
      );
    });

  const renameEntry = async (fromPath: string, rawDraft: string, isDir: boolean) => {
    const trimmed = rawDraft.trim();
    if (!trimmed) return;
    const parent = fromPath.includes("/") ? fromPath.slice(0, fromPath.lastIndexOf("/")) : "";
    const finalName = !isDir && !/\.[a-zA-Z0-9]+$/.test(trimmed) ? `${trimmed}.md` : trimmed;
    const toPath = parent ? `${parent}/${finalName}` : finalName;
    if (toPath === fromPath) return;
    try {
      await ipc.renamePath(fromPath, toPath, vault.epoch ?? null);
      await refreshTree();
      if (activeFile?.path === fromPath) {
        closeTab(fromPath);
        if (!isDir) await selectFile({ ...activeFile, path: toPath, name: finalName });
      }
    } catch {
      // ignore error in UI layer
    }
  };

  const handleRenameSubmit = async (fromPath: string, isDir: boolean) => {
    const draft = renameDraft;
    setRenamingPath(null);
    await renameEntry(fromPath, draft, isDir);
  };

  const handleTabRenameSubmit = async (fromPath: string) => {
    const draft = tabRenameDraft;
    setTabRenamingPath(null);
    await renameEntry(fromPath, draft, false);
  };

  const handleDeleteSingle = async (path: string, isDir: boolean) => {
    try {
      if (isDir) {
        await ipc.deleteFolderIfEmpty(path, vault.epoch ?? null, false);
      } else {
        await ipc.deletePath(path, vault.epoch ?? null);
        if (openTabs.some((t) => t.path === path)) closeTab(path);
      }
      await refreshTree();
    } catch {
      // ignore error in UI layer
    }
  };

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
        <>
          <aside
            className="sb-sidebar"
            aria-label="Workspace sidebar"
            style={{ width: leftWidth, minWidth: leftWidth, maxWidth: leftWidth }}
          >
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
                ref={vaultMenuRef}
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
                    setSetupOpen(true);
                  }}
                >
                  <Wand2 size={13} /> Workspace Setup
                </button>
                <button
                  type="button"
                  role="menuitem"
                  className={`sb-popover-item${activeView === "optimizer" ? " active" : ""}`}
                  onClick={() => {
                    setVaultMenuOpen(false);
                    setActiveView("optimizer");
                  }}
                >
                  <Activity size={13} /> Knowledge Health
                </button>
                <button
                  type="button"
                  role="menuitem"
                  className={`sb-popover-item${activeView === "projects" ? " active" : ""}`}
                  onClick={() => {
                    setVaultMenuOpen(false);
                    setActiveView("projects");
                  }}
                >
                  <FolderKanban size={13} /> Project Intelligence
                </button>
                <button
                  type="button"
                  role="menuitem"
                  className={`sb-popover-item${activeView === "operators" ? " active" : ""}`}
                  onClick={() => {
                    setVaultMenuOpen(false);
                    setActiveView("operators");
                  }}
                >
                  <Bot size={13} /> Operators
                </button>
                <button
                  type="button"
                  role="menuitem"
                  className={`sb-popover-item${activeView === "remote" ? " active" : ""}`}
                  onClick={() => {
                    setVaultMenuOpen(false);
                    setActiveView("remote");
                  }}
                >
                  <ShieldCheck size={14} /> Remote Access
                </button>
                <button
                  type="button"
                  role="menuitem"
                  className={`sb-popover-item${activeView === "backups" ? " active" : ""}`}
                  onClick={() => {
                    setVaultMenuOpen(false);
                    setActiveView("backups");
                  }}
                >
                  <Archive size={14} /> Backups &amp; Integrity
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
            {homeHtmlPath ? (
              <div className="sb-home-pinned">
                <button
                  type="button"
                  className={`sb-home-pinned-open${activeView === "viewer" && activeFile?.path === homeHtmlPath ? " active" : ""}`}
                  title={`Open ${homeHtmlPath}`}
                  onClick={() => {
                    const name = homeHtmlPath.split("/").pop() || homeHtmlPath;
                    void selectFile({ path: homeHtmlPath, name, isDir: false, ext: "html" });
                  }}
                >
                  <LayoutGrid size={15} style={{ color: "var(--sb-accent)", flexShrink: 0 }} />
                  <span className="sb-tree-label">
                    {(homeHtmlPath.split("/").pop() || homeHtmlPath).replace(/\.html?$/i, "")}
                  </span>
                </button>
                <button
                  type="button"
                  className="sb-icon-btn sb-icon-btn-sm"
                  aria-label="New dashboard"
                  title="New dashboard"
                  onClick={() => setHtmlGalleryOpen(true)}
                >
                  <Sparkles size={13} />
                </button>
                <button
                  type="button"
                  className="sb-icon-btn sb-icon-btn-sm"
                  aria-label="Remove pinned dashboard"
                  title="Remove pinned dashboard"
                  onClick={() => {
                    setHomeDashboardPath(vault.path, null);
                    setHomeHtmlPath(null);
                  }}
                >
                  <X size={13} />
                </button>
              </div>
            ) : homeDashboard ? (
              <div className="sb-home-pinned">
                <button
                  type="button"
                  className={`sb-home-pinned-open${activeView === "dashboard" ? " active" : ""}`}
                  title={`Open ${homeDashboard.name} dashboard`}
                  onClick={() => setActiveView("dashboard")}
                >
                  <LayoutGrid size={15} style={{ color: "var(--sb-accent)", flexShrink: 0 }} />
                  <span className="sb-tree-label">{homeDashboard.name}</span>
                </button>
                <button
                  type="button"
                  className="sb-icon-btn sb-icon-btn-sm"
                  aria-label="New dashboard"
                  title="New dashboard"
                  onClick={() => setHtmlGalleryOpen(true)}
                >
                  <Sparkles size={13} />
                </button>
                <button
                  type="button"
                  className="sb-icon-btn sb-icon-btn-sm"
                  aria-label="Remove pinned dashboard"
                  title="Remove pinned dashboard"
                  onClick={() => {
                    clearActiveDashboardId();
                    setHomeDashboardId(null);
                  }}
                >
                  <X size={13} />
                </button>
              </div>
            ) : (
              <button
                type="button"
                className="sb-home-btn"
                title="Create an HTML dashboard for this vault"
                onClick={() => setHtmlGalleryOpen(true)}
              >
                <Home size={15} />
                <span>Set a home</span>
              </button>
            )}
          </div>

          <div className="sb-notes-header">
            <span className="sb-section-label">Notes</span>
            <div className="sb-icon-actions">
              <button
                type="button"
                className="sb-icon-btn sb-icon-btn-sm"
                title={`New Note (${shortcuts.newNote})`}
                aria-label="New Note"
                onClick={() => startCreate("note", "")}
              >
                <FilePlus size={13} />
              </button>
              <button
                type="button"
                className="sb-icon-btn sb-icon-btn-sm"
                title={`New Folder (${shortcuts.newFolder})`}
                aria-label="New Folder"
                onClick={() => startCreate("folder", "")}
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
                    ref={sortMenuRef}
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
                style={{ height: 24, padding: "0 8px", fontSize: 12 }}
                onClick={() => void handleBatchDelete()}
              >
                <Trash2 size={11} /> Delete
              </button>
            </div>
          )}

          {creating && createParent === "" && (
            <form onSubmit={(e) => void handleCreateSubmit(e)}>
              <input
                className="sb-inline-input"
                autoFocus
                placeholder={creating === "note" ? "Note title..." : "Folder name..."}
                value={newName}
                onChange={(e) => setNewName(e.target.value)}
                onBlur={() => {
                  setCreating(null);
                  setCreateParent("");
                }}
                onKeyDown={(e) => {
                  if (e.key === "Escape") {
                    setCreating(null);
                    setCreateParent("");
                  }
                }}
              />
            </form>
          )}

          <div className="sb-tree" onKeyDown={handleTreeKeyDown}>
            {renderNodes(nestedTree, 0)}
          </div>

          <div className="sb-sidebar-footer">
            <button
              type="button"
              className="sb-account-btn"
              onClick={() => setShowAccountSettings(true)}
              title={`Settings (${shortcuts.settings})`}
              aria-label="Settings"
            >
              <span className="sb-avatar">
                <Settings size={15} />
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
                  Preferences
                </div>
                <div style={{ fontSize: 12.5, color: "var(--sb-muted)" }}>
                  Appearance &amp; shortcuts
                </div>
              </span>
            </button>
          </div>
        </aside>
        <div
          className={`sb-resize-handle${draggingSide === "left" ? " is-dragging" : ""}`}
          role="separator"
          aria-orientation="vertical"
          aria-label="Resize left sidebar"
          onPointerDown={startResize("left")}
        />
        </>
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
            title={`Toggle Sidebar (${shortcuts.toggleSidebar})`}
            aria-label="Toggle Sidebar"
            aria-pressed={sidebarOpen}
          >
            <PanelLeft size={16} />
          </button>

          <button
            type="button"
            className="sb-icon-btn"
            onClick={() => setPaletteOpen(true)}
            title={`Search / Quick Jump (${shortcuts.palette})`}
            aria-label="Search and Command Palette"
          >
            <Search size={16} />
          </button>

          <button
            type="button"
            className="sb-icon-btn"
            onClick={() => startCreate("note", "")}
            title={`New Note (${shortcuts.newNote})`}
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
              const isTabRenaming = tabRenamingPath === tab.path;
              const tabDisplayName = displayNoteName(tab.name || tab.path);
              return (
                <div
                  key={tab.path}
                  className={`sb-tab${isTabActive ? " active" : ""}`}
                  onClick={() => {
                    if (!isTabRenaming) void selectFile(tab);
                  }}
                  role="tab"
                  aria-selected={isTabActive}
                  tabIndex={isTabActive ? 0 : -1}
                  onKeyDown={(e) => {
                    if (isTabRenaming) return;
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      void selectFile(tab);
                    } else if (e.key === "F2" && isTabActive) {
                      e.preventDefault();
                      setTabRenamingPath(tab.path);
                      setTabRenameDraft(tabDisplayName);
                    }
                  }}
                >
                  <FileText size={12} style={{ opacity: 0.65, flexShrink: 0 }} />
                  {isTabRenaming ? (
                    <form
                      onSubmit={(e) => {
                        e.preventDefault();
                        void handleTabRenameSubmit(tab.path);
                      }}
                      onClick={(e) => e.stopPropagation()}
                    >
                      <input
                        className="sb-tab-rename-input"
                        autoFocus
                        aria-label={`Rename ${tabDisplayName}`}
                        value={tabRenameDraft}
                        onChange={(e) => setTabRenameDraft(e.target.value)}
                        onBlur={() => setTabRenamingPath(null)}
                        onKeyDown={(e) => {
                          e.stopPropagation();
                          if (e.key === "Escape") setTabRenamingPath(null);
                        }}
                      />
                    </form>
                  ) : (
                    <span
                      className="sb-tab-title"
                      title={isTabActive ? "Double-click to rename" : tabDisplayName}
                      onDoubleClick={(e) => {
                        e.stopPropagation();
                        setTabRenamingPath(tab.path);
                        setTabRenameDraft(tabDisplayName);
                      }}
                    >
                      {tabDisplayName}
                    </span>
                  )}
                  {!isTabRenaming && (
                    <button
                      type="button"
                      className="sb-tab-close sb-tab-rename-btn"
                      title="Rename file (F2)"
                      aria-label={`Rename ${tabDisplayName}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        setTabRenamingPath(tab.path);
                        setTabRenameDraft(tabDisplayName);
                      }}
                    >
                      <Pencil size={10} />
                    </button>
                  )}
                  <button
                    type="button"
                    className="sb-tab-close"
                    title={`Close Tab (${shortcuts.closeTab})`}
                    aria-label={`Close ${tabDisplayName}`}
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
              className={`sb-icon-btn sb-icon-btn-sm${activeView === "graph" ? " active" : ""}`}
              onClick={() => setActiveView(activeView === "graph" ? "editor" : "graph")}
              title={`Knowledge Graph (${shortcuts.graph})`}
              aria-label="Knowledge Graph"
              aria-pressed={activeView === "graph"}
            >
              <Network size={15} />
            </button>
            <button
              type="button"
              className={`sb-icon-btn sb-icon-btn-sm${rightPanelOpen ? " active" : ""}`}
              onClick={() => setRightPanelOpen((o) => !o)}
              title={`Activity sidebar (${shortcuts.toggleActivity})`}
              aria-label="Activity sidebar"
              aria-pressed={rightPanelOpen}
            >
              <PanelRight size={15} />
            </button>
          </div>
        </header>

        <div className="sb-workspace-body">
          <div className="sb-viewport">
            {activeView !== "editor" && activeView !== "graph" && (
              <button
                type="button"
                className="sb-view-close-btn"
                onClick={() => setActiveView("editor")}
                title="Close view"
                aria-label="Close view"
              >
                <X size={13} /> Close
              </button>
            )}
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
              {activeView === "dashboard" && <BuiltInDashboardView />}
              {activeView === "skills" && <SkillsView />}
              {activeView === "optimizer" && <OptimizerView />}
              {activeView === "operators" && <OperatorsView />}
              {activeView === "projects" && <ProjectIntelligenceView />}
              {activeView === "remote" && <RemoteAccessView />}
              {activeView === "backups" && <BackupsView />}
              {activeView === "viewer" && activeFile && <DocumentViewer path={activeFile.path} />}
            </Suspense>
          </div>

          {rightPanelOpen && (
            <>
              <div
                className={`sb-resize-handle${draggingSide === "right" ? " is-dragging" : ""}`}
                role="separator"
                aria-orientation="vertical"
                aria-label="Resize right sidebar"
                onPointerDown={startResize("right")}
              />
              <div
                className="sb-right-panel-wrap"
                style={{ width: rightWidth, minWidth: rightWidth, maxWidth: rightWidth }}
              >
                <ActivitySidebar
                  epoch={vault.epoch ?? null}
                  vaultPath={vault.path}
                  onClose={() => setRightPanelOpen(false)}
                  onOpenTrash={() => {
                    setShowVaultSettings(true, "trash");
                  }}
                  onOpenGraph={() => setActiveView("graph")}
                  onOpenDashboards={() => setHtmlGalleryOpen(true)}
                  onRestored={refreshTree}
                />
              </div>
            </>
          )}
        </div>

        {statusMessage && <footer className="sb-statusbar">{statusMessage}</footer>}
      </main>

      <HtmlDashboardGalleryModal
        open={htmlGalleryOpen}
        onClose={() => setHtmlGalleryOpen(false)}
        onCreated={(_relPath, targetFolder) => {
          if (targetFolder) {
            setExpanded((prev) => ({ ...prev, [targetFolder]: true }));
          }
        }}
      />

      <CommandPalette
        open={paletteOpen}
        onClose={() => setPaletteOpen(false)}
        onToggleFocusMode={() => setFocusMode((f) => !f)}
        onNewNote={() => startCreate("note", "")}
        onOpenSetup={() => setSetupOpen(true)}
      />
      <Suspense fallback={null}>
        {setupOpen && <SetupWizardModal open={setupOpen} onClose={() => setSetupOpen(false)} />}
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
