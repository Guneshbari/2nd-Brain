import React, { Suspense, lazy, useEffect, useMemo, useState } from "react";
import {
  ArrowUpDown,
  Bot,
  ChevronDown,
  ChevronRight,
  ChevronsDownUp,
  FilePlus,
  FileText,
  Folder,
  FolderOpen,
  FolderPlus,
  LayoutDashboard,
  Maximize2,
  Minimize2,
  Moon,
  Network,
  PanelLeft,
  Search,
  Settings,
  Share2,
  Sliders,
  Sparkles,
  Sun,
  User,
  X,
} from "lucide-react";
import { AppStateProvider, useAppState } from "./state/appStore";
import { VaultPicker } from "./components/VaultPicker";
import { Editor } from "./components/Editor";
import { CommandPalette } from "./components/CommandPalette";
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

function buildNestedTree(entries: TreeEntry[], sortAsc: boolean): TreeNode[] {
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
      return sortAsc ? cmp : -cmp;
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
    tree,
    openTabs,
    activeFile,
    activeView,
    setActiveView,
    selectFile,
    closeTab,
    createNoteInVault,
    createFolderInVault,
    pickAndOpenVault,
    theme,
    toggleTheme,
    setShowAccountSettings,
    setShowVaultSettings,
    setShowShareDialog,
    statusMessage,
  } = useAppState();

  const [sidebarOpen, setSidebarOpen] = useState(true);
  const [focusMode, setFocusMode] = useState(false);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});
  const [sortAsc, setSortAsc] = useState(true);
  const [creating, setCreating] = useState<"note" | "folder" | null>(null);
  const [newName, setNewName] = useState("");

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPaletteOpen((open) => !open);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  const nestedTree = useMemo(() => buildNestedTree(tree, sortAsc), [tree, sortAsc]);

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
      return (
        <button
          key={node.path}
          type="button"
          className={`sb-tree-row${isActive ? " active" : ""}`}
          style={{ paddingLeft: padLeft + 17 }}
          onClick={() => node.entry && void selectFile(node.entry)}
          title={node.path}
        >
          <FileText size={13} style={{ flexShrink: 0, opacity: isActive ? 0.95 : 0.5 }} />
          <span className="sb-tree-label">{displayNoteName(node.name)}</span>
        </button>
      );
    });

  return (
    <div className="sb-shell">
      {showSidebar && (
        <aside className="sb-sidebar" aria-label="Workspace sidebar">
          <button
            type="button"
            className="sb-vault-header"
            onClick={() => void pickAndOpenVault()}
            title="Switch Vault"
          >
            <span className="sb-vault-badge">
              <img src="/brand/2nd-brain-mark.svg" alt="" width={28} height={28} />
            </span>
            <span className="sb-vault-meta">
              <span className="sb-vault-name">
                <span>{vaultName}</span>
                <ChevronDown size={13} style={{ opacity: 0.55 }} />
              </span>
              <span className="sb-vault-path">{shortenVaultPath(vault.path)}</span>
            </span>
          </button>

          <button
            type="button"
            className="sb-quick-search"
            onClick={() => setPaletteOpen(true)}
            title="Command Palette (Ctrl+K)"
          >
            <Search size={13} />
            <span className="sb-quick-search-label">Quick jump…</span>
            <kbd className="sb-kbd">⌘K</kbd>
          </button>

          <nav className="sb-nav" aria-label="Primary navigation">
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

          <div className="sb-notes-header">
            <span className="sb-section-label">Files</span>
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
              <button
                type="button"
                className="sb-icon-btn sb-icon-btn-sm"
                title={sortAsc ? "Sort Z–A" : "Sort A–Z"}
                aria-label={sortAsc ? "Sort Z–A" : "Sort A–Z"}
                aria-pressed={!sortAsc}
                onClick={() => setSortAsc((s) => !s)}
              >
                <ArrowUpDown size={13} />
              </button>
            </div>
          </div>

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

          <div className="sb-tree">{renderNodes(nestedTree, 0)}</div>

          <div className="sb-sidebar-footer">
            <div className="sb-footer-row">
              <span className="sb-status-pill">
                <span className="sb-status-dot" />
                Local only
              </span>
              <div className="sb-icon-actions">
                <button
                  type="button"
                  className="sb-icon-btn sb-icon-btn-sm"
                  onClick={toggleTheme}
                  title="Toggle Theme"
                  aria-label="Toggle Theme"
                >
                  {theme === "dark" ? <Sun size={13} /> : <Moon size={13} />}
                </button>
                <button
                  type="button"
                  className="sb-icon-btn sb-icon-btn-sm"
                  onClick={() => setShowVaultSettings(true)}
                  title="Vault Settings"
                  aria-label="Vault Settings"
                >
                  <Sliders size={13} />
                </button>
                <button
                  type="button"
                  className="sb-icon-btn sb-icon-btn-sm"
                  onClick={() => setShowShareDialog(true)}
                  title="Share"
                  aria-label="Share"
                >
                  <Share2 size={13} />
                </button>
              </div>
            </div>

            <button
              type="button"
              className="sb-account-btn"
              onClick={() => setShowAccountSettings(true)}
              title="Account & App Settings"
            >
              <span className="sb-avatar">
                <User size={13} />
              </span>
              <span style={{ minWidth: 0, flex: 1 }}>
                <div style={{ fontSize: 12.5, fontWeight: 600, color: "var(--sb-text)" }}>
                  2nd Brain
                </div>
                <div style={{ fontSize: 11, color: "var(--sb-muted)" }}>Account &amp; settings</div>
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
            title="Toggle Sidebar"
            aria-label="Toggle Sidebar"
            aria-pressed={sidebarOpen}
          >
            <PanelLeft size={15} />
          </button>

          <div className="sb-tabs" role="tablist" aria-label="Open documents">
            {openTabs.map((tab) => {
              const isTabActive = activeFile?.path === tab.path && activeView === "editor";
              return (
                <div
                  key={tab.path}
                  className={`sb-tab${isTabActive ? " active" : ""}`}
                  onClick={() => void selectFile(tab)}
                  role="tab"
                  aria-selected={isTabActive}
                  tabIndex={0}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") void selectFile(tab);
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

          <button
            type="button"
            className="sb-icon-btn"
            onClick={() => setPaletteOpen(true)}
            title="Command Palette (Ctrl+K)"
            aria-label="Command Palette"
          >
            <Search size={15} />
          </button>
          {activeView === "editor" && activeFile && (
            <button
              type="button"
              className={`sb-icon-btn${focusMode ? " active" : ""}`}
              onClick={() => setFocusMode((f) => !f)}
              title={focusMode ? "Exit Focus Mode" : "Focus Mode"}
              aria-label={focusMode ? "Exit Focus Mode" : "Focus Mode"}
              aria-pressed={focusMode}
            >
              {focusMode ? <Minimize2 size={14} /> : <Maximize2 size={14} />}
            </button>
          )}
          <button
            type="button"
            className="sb-icon-btn"
            onClick={() => setShowAccountSettings(true)}
            title="Settings"
            aria-label="Settings"
          >
            <Settings size={15} />
          </button>
        </header>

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
