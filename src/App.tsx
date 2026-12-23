import React, { useEffect, useState } from "react";
import {
  Bot,
  FileText,
  FolderOpen,
  LayoutDashboard,
  Network,
  Search,
  Settings,
  Share2,
  Sliders,
  Sparkles,
  Sun,
  User,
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
import { ipc } from "./api/ipc";

const DashboardView: React.FC = () => {
  const [templates, setTemplates] = useState<string[]>([]);
  useEffect(() => {
    fetch("/dashboard-templates/DEPLOYMENTS.json")
      .then((r) => (r.ok ? r.json() : {}))
      .then((d) => setTemplates(Object.keys(d || {})))
      .catch(() => setTemplates([]));
  }, []);

  return (
    <div style={{ padding: 20 }}>
      <h2 style={{ marginTop: 0 }}>Dashboards (benaios-view://)</h2>
      <p style={{ fontSize: 13, opacity: 0.7 }}>
        Recovered {templates.length} dashboard deployment templates.
      </p>
      <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(180px, 1fr))", gap: 12 }}>
        {templates.slice(0, 12).map((t) => (
          <div key={t} style={{ border: "1px solid var(--benai-line, #ddd)", borderRadius: 6, padding: 8 }}>
            <div style={{ fontSize: 12, fontWeight: 600 }}>{t}</div>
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
    <div style={{ padding: 20 }}>
      <h2 style={{ marginTop: 0 }}>Skills Sync</h2>
      <p style={{ fontSize: 13, opacity: 0.7 }}>Detected {targets.length} skill target locations.</p>
      <pre style={{ fontSize: 12 }}>{JSON.stringify(targets, null, 2)}</pre>
    </div>
  );
};

const WorkspaceShell: React.FC = () => {
  const {
    vault,
    tree,
    activeFile,
    activeView,
    setActiveView,
    selectFile,
    pickAndOpenVault,
    toggleTheme,
    setShowAuthDialog,
    setShowAccountSettings,
    setShowVaultSettings,
    setShowShareDialog,
    statusMessage,
  } = useAppState();

  if (!vault) {
    return (
      <>
        <VaultPicker />
        <AuthDialog />
        <AccountSettingsDialog />
      </>
    );
  }

  return (
    <div className="app-shell" style={{ display: "flex", height: "100vh", overflow: "hidden" }}>
      <aside style={{ width: 260, borderRight: "1px solid var(--benai-line, #ddd)", display: "flex", flexDirection: "column" }}>
        <div style={{ padding: "12px 14px", borderBottom: "1px solid var(--benai-line, #ddd)", display: "flex", alignItems: "center", justifyContent: "space-between" }}>
          <strong style={{ fontSize: 14 }}>{vault.name || vault.path.split("/").pop()}</strong>
          <button type="button" onClick={pickAndOpenVault} title="Switch Vault"><FolderOpen size={15} /></button>
        </div>

        <nav style={{ display: "flex", flexWrap: "wrap", gap: 4, padding: 8, borderBottom: "1px solid var(--benai-line, #ddd)" }}>
          <button type="button" onClick={() => setActiveView("editor")} title="Editor"><FileText size={15} /></button>
          <button type="button" onClick={() => setActiveView("search")} title="Search"><Search size={15} /></button>
          <button type="button" onClick={() => setActiveView("graph")} title="Graph"><Network size={15} /></button>
          <button type="button" onClick={() => setActiveView("dashboard")} title="Dashboards"><LayoutDashboard size={15} /></button>
          <button type="button" onClick={() => setActiveView("agents")} title="Agents"><Bot size={15} /></button>
          <button type="button" onClick={() => setActiveView("skills")} title="Skills"><Sparkles size={15} /></button>
        </nav>

        <div style={{ flex: 1, overflow: "auto", padding: 8 }}>
          {tree.map((entry) => (
            <button
              key={entry.path}
              type="button"
              onClick={() => selectFile(entry)}
              style={{
                display: "block",
                width: "100%",
                textAlign: "left",
                padding: "5px 8px",
                fontWeight: activeFile?.path === entry.path ? 700 : 400,
                background: "transparent",
                border: "none",
                cursor: "pointer",
              }}
            >
              {entry.name || entry.path}
            </button>
          ))}
        </div>

        <div style={{ padding: 8, borderTop: "1px solid var(--benai-line, #ddd)", display: "flex", gap: 6, justifyContent: "space-between" }}>
          <button type="button" onClick={toggleTheme} title="Toggle Theme"><Sun size={15} /></button>
          <button type="button" onClick={() => setShowVaultSettings(true)} title="Vault Settings"><Sliders size={15} /></button>
          <button type="button" onClick={() => setShowShareDialog(true)} title="Share"><Share2 size={15} /></button>
          <button type="button" onClick={() => setShowAuthDialog(true)} title="Sign In"><User size={15} /></button>
          <button type="button" onClick={() => setShowAccountSettings(true)} title="Account Settings"><Settings size={15} /></button>
        </div>
      </aside>

      <main style={{ flex: 1, display: "flex", flexDirection: "column", overflow: "hidden" }}>
        <div style={{ flex: 1, overflow: "auto" }}>
          {activeView === "editor" && <Editor />}
          {activeView === "search" && <SearchView />}
          {activeView === "graph" && <GraphView />}
          {activeView === "dashboard" && <DashboardView />}
          {activeView === "agents" && <AgentRunnerPanel />}
          {activeView === "skills" && <SkillsView />}
          {activeView === "viewer" && activeFile && <DocumentViewer path={activeFile.path} />}
        </div>
        {statusMessage && (
          <footer style={{ padding: "4px 12px", fontSize: 11, borderTop: "1px solid var(--benai-line, #ddd)", opacity: 0.75 }}>
            {statusMessage}
          </footer>
        )}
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
