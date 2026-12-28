import React, { createContext, useContext, useEffect, useState } from "react";
import { ipc, AgentInfo, NoteSearchResult, TreeEntry, VaultSummary } from "../api/ipc";

export type ActiveView =
  | "editor"
  | "search"
  | "graph"
  | "dashboard"
  | "viewer"
  | "agents"
  | "skills";

export interface AppStateContextValue {
  vault: VaultSummary | null;
  recentVaults: VaultSummary[];
  tree: TreeEntry[];
  openTabs: TreeEntry[];
  activeFile: TreeEntry | null;
  noteContent: string;
  searchQuery: string;
  searchResults: NoteSearchResult[];
  agents: AgentInfo[];
  serverUrl: string;
  theme: "light" | "dark";
  activeView: ActiveView;
  showAuthDialog: boolean;
  showAccountSettings: boolean;
  showVaultSettings: boolean;
  showShareDialog: boolean;
  statusMessage: string | null;
  openVaultByPath: (path: string) => Promise<void>;
  pickAndOpenVault: () => Promise<void>;
  selectFile: (entry: TreeEntry) => Promise<void>;
  closeTab: (path: string) => void;
  refreshTree: () => Promise<void>;
  createNoteInVault: (parent: string, name: string) => Promise<void>;
  createFolderInVault: (parent: string, name: string) => Promise<void>;
  saveCurrentNote: (content: string) => Promise<void>;
  runSearch: (query: string) => Promise<void>;
  setActiveView: (view: ActiveView) => void;
  toggleTheme: () => void;
  setServerUrl: (url: string) => Promise<void>;
  setShowAuthDialog: (open: boolean) => void;
  setShowAccountSettings: (open: boolean) => void;
  setShowVaultSettings: (open: boolean) => void;
  setShowShareDialog: (open: boolean) => void;
  refreshAgents: () => Promise<void>;
}

const AppStateContext = createContext<AppStateContextValue | null>(null);

export const AppStateProvider: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  const [vault, setVault] = useState<VaultSummary | null>(null);
  const [recentVaults, setRecentVaults] = useState<VaultSummary[]>([]);
  const [tree, setTree] = useState<TreeEntry[]>([]);
  const [openTabs, setOpenTabs] = useState<TreeEntry[]>([]);
  const [activeFile, setActiveFile] = useState<TreeEntry | null>(null);
  const [noteContent, setNoteContent] = useState<string>("");
  const [searchQuery, setSearchQuery] = useState<string>("");
  const [searchResults, setSearchResults] = useState<NoteSearchResult[]>([]);
  const [agents, setAgents] = useState<AgentInfo[]>([]);
  const [serverUrl, setServerUrlState] = useState<string>("");
  const [theme, setTheme] = useState<"light" | "dark">(() => {
    try {
      const saved = localStorage.getItem("cbk-theme");
      if (saved === "light" || saved === "dark") return saved;
    } catch {
      // ignore
    }
    const attr = document.documentElement.getAttribute("data-theme");
    return attr === "light" ? "light" : "dark";
  });

  useEffect(() => {
    document.documentElement.setAttribute("data-theme", theme);
  }, [theme]);
  const [activeView, setActiveView] = useState<ActiveView>("editor");
  const [showAuthDialog, setShowAuthDialog] = useState(false);
  const [showAccountSettings, setShowAccountSettings] = useState(false);
  const [showVaultSettings, setShowVaultSettings] = useState(false);
  const [showShareDialog, setShowShareDialog] = useState(false);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const [recents, srv, last] = await Promise.all([
          ipc.getRecentVaults().catch(() => []),
          ipc.getServerUrl().catch(() => null),
          ipc.getLastVault().catch(() => null),
        ]);
        if (cancelled) return;
        setRecentVaults(Array.isArray(recents) ? recents : []);
        if (srv) setServerUrlState(srv);
        if (last) {
          const opened = await ipc.openVault(last).catch(() => null);
          if (!cancelled && opened) {
            setVault(opened);
            const entries = await ipc.listTree(opened.epoch ?? null).catch(() => []);
            if (!cancelled) setTree(Array.isArray(entries) ? entries : []);
          }
        }
      } catch (err) {
        if (!cancelled) setStatusMessage(String(err));
      }
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  const openVaultByPath = async (path: string) => {
    const opened = await ipc.openVault(path);
    setVault(opened);
    const entries = await ipc.listTree(opened.epoch ?? null).catch(() => []);
    setTree(Array.isArray(entries) ? entries : []);
    setOpenTabs([]);
    setActiveFile(null);
    setNoteContent("");
    setStatusMessage(`Opened vault: ${opened.path}`);
  };

  const refreshTree = async () => {
    if (!vault) return;
    const entries = await ipc.listTree(vault.epoch ?? null).catch(() => []);
    setTree(Array.isArray(entries) ? entries : []);
  };

  const createNoteInVault = async (parent: string, name: string) => {
    if (!vault || !name.trim()) return;
    const created = await ipc.createNote(parent, name.trim());
    await refreshTree();
    if (created && typeof created === "object" && "path" in created) {
      const entry = created as TreeEntry;
      await selectFile(entry);
    }
    setStatusMessage(`Created note: ${name.trim()}`);
  };

  const createFolderInVault = async (parent: string, name: string) => {
    if (!vault || !name.trim()) return;
    await ipc.createFolder(parent, name.trim());
    await refreshTree();
    setStatusMessage(`Created folder: ${name.trim()}`);
  };

  const pickAndOpenVault = async () => {
    const picked = await ipc.pickVault();
    if (picked) await openVaultByPath(picked);
  };

  const selectFile = async (entry: TreeEntry) => {
    setActiveFile(entry);
    setOpenTabs((prev) =>
      prev.some((t) => t.path === entry.path) ? prev : [...prev, entry]
    );
    const ext = (entry.ext || entry.path.split(".").pop() || "").toLowerCase();
    if (["docx", "xlsx", "mp3", "wav", "ogg", "csv"].includes(ext)) {
      setActiveView("viewer");
      return;
    }
    const text = await ipc.readNote(entry.path, vault?.epoch ?? null).catch(() => "");
    setNoteContent(typeof text === "string" ? text : "");
    setActiveView("editor");
  };

  const closeTab = (path: string) => {
    setOpenTabs((prev) => {
      const next = prev.filter((t) => t.path !== path);
      if (activeFile?.path === path) {
        const fallback = next[next.length - 1] ?? null;
        if (fallback) {
          void selectFile(fallback);
        } else {
          setActiveFile(null);
          setNoteContent("");
        }
      }
      return next;
    });
  };

  const saveCurrentNote = async (content: string) => {
    setNoteContent(content);
    if (!activeFile) return;
    await ipc.writeNote(activeFile.path, content, vault?.epoch ?? null);
    setStatusMessage(`Saved ${activeFile.path}`);
  };

  const runSearch = async (query: string) => {
    setSearchQuery(query);
    if (!query.trim()) {
      setSearchResults([]);
      return;
    }
    const hits = await ipc.searchNotes(query).catch(() => []);
    setSearchResults(Array.isArray(hits) ? hits : []);
  };

  const toggleTheme = () => {
    const next = theme === "dark" ? "light" : "dark";
    setTheme(next);
    document.documentElement.setAttribute("data-theme", next);
    try {
      localStorage.setItem("cbk-theme", next);
    } catch {
      // ignore
    }
  };

  const setServerUrl = async (url: string) => {
    await ipc.setServerUrl(url || null);
    setServerUrlState(url);
  };

  const refreshAgents = async () => {
    const list = await ipc.detectAgents().catch(() => []);
    setAgents(Array.isArray(list) ? list : []);
  };

  return (
    <AppStateContext.Provider
      value={{
        vault,
        recentVaults,
        tree,
        openTabs,
        activeFile,
        noteContent,
        searchQuery,
        searchResults,
        agents,
        serverUrl,
        theme,
        activeView,
        showAuthDialog,
        showAccountSettings,
        showVaultSettings,
        showShareDialog,
        statusMessage,
        openVaultByPath,
        pickAndOpenVault,
        selectFile,
        closeTab,
        refreshTree,
        createNoteInVault,
        createFolderInVault,
        saveCurrentNote,
        runSearch,
        setActiveView,
        toggleTheme,
        setServerUrl,
        setShowAuthDialog,
        setShowAccountSettings,
        setShowVaultSettings,
        setShowShareDialog,
        refreshAgents,
      }}
    >
      {children}
    </AppStateContext.Provider>
  );
};

export function useAppState(): AppStateContextValue {
  const ctx = useContext(AppStateContext);
  if (!ctx) throw new Error("useAppState must be used inside AppStateProvider");
  return ctx;
}
