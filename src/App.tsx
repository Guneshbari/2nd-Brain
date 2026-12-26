import React, { useEffect, useMemo, useState } from "react";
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
  Home,
  KeyRound,
  LayoutDashboard,
  Monitor,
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
import { SearchView } from "./components/SearchView";
import { GraphView, DocumentViewer } from "./components/Viewers";
import { AgentRunnerPanel } from "./components/AgentRunnerPanel";
import {
  AccountSettingsDialog,
  AuthDialog,
  ShareDialog,
  VaultSettingsDialog,
} from "./components/Dialogs";
import { ipc, TreeEntry } from "./api/ipc";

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
  return short.length > 34 ? short.slice(0, 31) + "..." : short;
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

const FOLDER_COLORS = ["#d99b66", "#4db380", "#8b7cf6", "#5ea1d7", "#d47d99"];

const DashboardView: React.FC = () => {
  const [templates, setTemplates] = useState<string[]>([]);
  useEffect(() => {
    fetch("/dashboard-templates/DEPLOYMENTS.json")
      .then((r) => (r.ok ? r.json() : {}))
      .then((d) => setTemplates(Object.keys(d || {})))
      .catch(() => setTemplates([]));
  }, []);

  return (
    <div style={{ padding: 28, maxWidth: 960, margin: "0 auto" }}>
      <h2 style={{ margin: "0 0 6px", fontSize: 22 }}>Dashboards</h2>
      <p style={{ fontSize: 13, color: "var(--sb-muted)", marginBottom: 20 }}>
        Recovered {templates.length} dashboard deployment templates (benaios-view://).
      </p>
      <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(200px, 1fr))", gap: 12 }}>
        {templates.slice(0, 12).map((t) => (
          <div
            key={t}
            style={{
              background: "var(--sb-surface)",
              border: "1px solid var(--sb-border)",
              borderRadius: 10,
              padding: 12,
            }}
          >
            <div style={{ fontSize: 12.5, fontWeight: 600 }}>{t}</div>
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
    <div style={{ padding: 28, maxWidth: 900, margin: "0 auto" }}>
      <h2 style={{ margin: "0 0 6px", fontSize: 22 }}>Skills Sync</h2>
      <p style={{ fontSize: 13, color: "var(--sb-muted)" }}>
        Detected {targets.length} skill target locations.
      </p>
      <pre
        style={{
          fontSize: 12,
          background: "var(--sb-surface)",
          border: "1px solid var(--sb-border)",
          borderRadius: 8,
          padding: 14,
          overflow: "auto",
        }}
      >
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
    toggleTheme,
    setShowAuthDialog,
    setShowAccountSettings,
    setShowVaultSettings,
    setShowShareDialog,
    statusMessage,
  } = useAppState();

  const [sidebarOpen, setSidebarOpen] = useState(true);
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});
  const [sortAsc, setSortAsc] = useState(true);
  const [creating, setCreating] = useState<"note" | "folder" | null>(null);
  const [newName, setNewName] = useState("");

  const nestedTree = useMemo(() => buildNestedTree(tree, sortAsc), [tree, sortAsc]);

  const toggleFolder = (path: string) => {
    setExpanded((prev) => ({ ...prev, [path]: !prev[path] }));
  };

  const collapseAll = () => {
    setExpanded({});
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

  const renderNodes = (nodes: TreeNode[], depth: number): React.ReactNode => {
    return nodes.map((node, idx) => {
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
                <ChevronDown size={13} style={{ flexShrink: 0, opacity: 0.6 }} />
              ) : (
                <ChevronRight size={13} style={{ flexShrink: 0, opacity: 0.6 }} />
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
          style={{ paddingLeft: padLeft + 16 }}
          onClick={() => node.entry && void selectFile(node.entry)}
          title={node.path}
        >
          <FileText size={14} style={{ flexShrink: 0, opacity: isActive ? 0.95 : 0.6 }} />
          <span className="sb-tree-label">{displayNoteName(node.name)}</span>
        </button>
      );
    });
  };

  return (
    <div className="sb-shell">
      {sidebarOpen && (
        <aside className="sb-sidebar">
          <button
            type="button"
            className="sb-vault-header"
            onClick={pickAndOpenVault}
            title="Switch Vault"
          >
            <span className="sb-vault-badge">
              <KeyRound size={15} />
            </span>
            <span className="sb-vault-meta">
              <span className="sb-vault-name">
                <span>{vaultName}</span>
                <ChevronDown size={13} style={{ opacity: 0.6 }} />
              </span>
              <span className="sb-vault-path">{shortenVaultPath(vault.path)}</span>
            </span>
          </button>

          <div className="sb-section">
            <div className="sb-section-label">Home</div>
            <button
              type="button"
              className="sb-home-btn"
              onClick={() => setActiveView("editor")}
            >
              <Home size={14} style={{ opacity: 0.7 }} />
              <span>Set a home</span>
            </button>
          </div>

          <div className="sb-notes-header">
            <span className="sb-section-label">Notes</span>
            <div className="sb-icon-actions">
              <button
                type="button"
                className="sb-icon-btn"
                title="New Note"
                onClick={() => {
                  setCreating("note");
                  setNewName("");
                }}
              >
                <FilePlus size={14} />
              </button>
              <button
                type="button"
                className="sb-icon-btn"
                title="New Folder"
                onClick={() => {
                  setCreating("folder");
                  setNewName("");
                }}
              >
                <FolderPlus size={14} />
              </button>
              <button
                type="button"
                className="sb-icon-btn"
                title="Collapse All"
                onClick={collapseAll}
              >
                <ChevronsDownUp size={14} />
              </button>
              <button
                type="button"
                className="sb-icon-btn"
                title={sortAsc ? "Sort Z–A" : "Sort A–Z"}
                onClick={() => setSortAsc((s) => !s)}
              >
                <ArrowUpDown size={14} />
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

          <div className="sb-utility-bar">
            <div className="sb-icon-actions">
              <button
                type="button"
                className={`sb-icon-btn${activeView === "search" ? " active" : ""}`}
                onClick={() => setActiveView("search")}
                title="Search"
              >
                <Search size={14} />
              </button>
              <button
                type="button"
                className={`sb-icon-btn${activeView === "graph" ? " active" : ""}`}
                onClick={() => setActiveView("graph")}
                title="Graph"
              >
                <Network size={14} />
              </button>
              <button
                type="button"
                className={`sb-icon-btn${activeView === "dashboard" ? " active" : ""}`}
                onClick={() => setActiveView("dashboard")}
                title="Dashboards"
              >
                <LayoutDashboard size={14} />
              </button>
              <button
                type="button"
                className={`sb-icon-btn${activeView === "agents" ? " active" : ""}`}
                onClick={() => setActiveView("agents")}
                title="Agents"
              >
                <Bot size={14} />
              </button>
              <button
                type="button"
                className={`sb-icon-btn${activeView === "skills" ? " active" : ""}`}
                onClick={() => setActiveView("skills")}
                title="Skills"
              >
                <Sparkles size={14} />
              </button>
            </div>
            <div className="sb-icon-actions">
              <button type="button" className="sb-icon-btn" onClick={toggleTheme} title="Toggle Theme">
                <Sun size={14} />
              </button>
              <button
                type="button"
                className="sb-icon-btn"
                onClick={() => setShowVaultSettings(true)}
                title="Vault Settings"
              >
                <Sliders size={14} />
              </button>
              <button
                type="button"
                className="sb-icon-btn"
                onClick={() => setShowShareDialog(true)}
                title="Share"
              >
                <Share2 size={14} />
              </button>
            </div>
          </div>

          <div className="sb-sync-banner">
            <span style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
              <Monitor size={13} style={{ opacity: 0.7 }} />
              On this device only
            </span>
            <button type="button" className="sb-sync-btn" onClick={() => setShowAuthDialog(true)}>
              Turn on sync
            </button>
          </div>

          <button
            type="button"
            className="sb-account-footer"
            onClick={() => setShowAccountSettings(true)}
            title="Account Settings"
          >
            <span
              style={{
                width: 26,
                height: 26,
                borderRadius: 999,
                background: "var(--sb-surface-2)",
                display: "inline-flex",
                alignItems: "center",
                justifyContent: "center",
                color: "var(--sb-muted)",
              }}
            >
              <User size={14} />
            </span>
            <span style={{ minWidth: 0, flex: 1 }}>
              <div style={{ fontSize: 12.5, fontWeight: 600, color: "var(--sb-text)" }}>
                {vaultName}
              </div>
              <div style={{ fontSize: 11, color: "var(--sb-muted)" }}>Local · not synced</div>
            </span>
          </button>
        </aside>
      )}

      <main className="sb-main">
        <header className="sb-topbar">
          <button
            type="button"
            className="sb-icon-btn"
            onClick={() => setSidebarOpen((o) => !o)}
            title="Toggle Sidebar"
          >
            <PanelLeft size={15} />
          </button>
          <button
            type="button"
            className={`sb-icon-btn${activeView === "search" ? " active" : ""}`}
            onClick={() => setActiveView("search")}
            title="Search Notes"
          >
            <Search size={15} />
          </button>

          <div className="sb-tabs">
            {openTabs.map((tab) => {
              const isTabActive = activeFile?.path === tab.path && activeView === "editor";
              return (
                <div
                  key={tab.path}
                  className={`sb-tab${isTabActive ? " active" : ""}`}
                  onClick={() => void selectFile(tab)}
                  role="button"
                  tabIndex={0}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") void selectFile(tab);
                  }}
                >
                  <FileText size={13} style={{ opacity: 0.65 }} />
                  <span>{displayNoteName(tab.name || tab.path)}</span>
                  <button
                    type="button"
                    className="sb-tab-close"
                    title="Close Tab"
                    onClick={(e) => {
                      e.stopPropagation();
                      closeTab(tab.path);
                    }}
                  >
                    <X size={12} />
                  </button>
                </div>
              );
            })}
          </div>

          <span className="sb-status-pill">
            <span className="sb-status-dot" />
            Local only
          </span>
          <button
            type="button"
            className={`sb-icon-btn${activeView === "graph" ? " active" : ""}`}
            onClick={() => setActiveView("graph")}
            title="Graph View"
          >
            <Network size={15} />
          </button>
          <button
            type="button"
            className="sb-icon-btn"
            onClick={() => setShowAccountSettings(true)}
            title="Settings"
          >
            <Settings size={15} />
          </button>
        </header>

        <div style={{ flex: 1, minHeight: 0, overflow: "auto" }}>
          {activeView === "editor" && <Editor />}
          {activeView === "search" && <SearchView />}
          {activeView === "graph" && <GraphView />}
          {activeView === "dashboard" && <DashboardView />}
          {activeView === "agents" && <AgentRunnerPanel />}
          {activeView === "skills" && <SkillsView />}
          {activeView === "viewer" && activeFile && <DocumentViewer path={activeFile.path} />}
        </div>

        {statusMessage && <footer className="sb-statusbar">{statusMessage}</footer>}
      </main>

      <AuthDialog />
      <AccountSettingsDialog />
      <VaultSettingsDialog />
      <ShareDialog />
    </div>
  );
};

export const App: React.FC = () => (
  <AppStateProvider>
    <WorkspaceShell />
  </AppStateProvider>
);

export default App;
