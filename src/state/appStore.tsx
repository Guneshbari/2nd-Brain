import React, { createContext, useContext, useEffect, useState } from "react";
import { ipc, NoteSearchResult, TreeEntry, VaultSummary } from "../api/ipc";
import { logBoot } from "../lib/bootLog";
import {
  ensureVaultIcon,
  saveStoredVaultIcon,
  type VaultIconConfig,
} from "../lib/vaultIcons";
import {
  applyThemePrefs,
  DEFAULT_THEME_PREFS,
  loadThemePrefs,
  saveThemePrefs,
  type ThemePreferences,
} from "../lib/themePrefs";
import {
  DEFAULT_SHORTCUTS,
  loadShortcutBindings,
  normalizeBinding,
  saveShortcutBindings,
  type ShortcutActionId,
  type ShortcutBindings,
} from "../lib/shortcuts";

export type { VaultIconConfig };

export type ActiveView =
  | "editor"
  | "search"
  | "graph"
  | "remote"
  | "dashboard"
  | "viewer"
  | "skills"
  | "optimizer"
  | "operators"
  | "projects"
  | "backups";

export type ThemeMode = "system" | "light" | "dark";

export interface AppStateContextValue {
  vault: VaultSummary | null;
  recentVaults: VaultSummary[];
  tree: TreeEntry[];
  openTabs: TreeEntry[];
  activeFile: TreeEntry | null;
  noteContent: string;
  searchQuery: string;
  searchResults: NoteSearchResult[];
  theme: "light" | "dark";
  themeMode: ThemeMode;
  themePrefs: ThemePreferences;
  shortcuts: ShortcutBindings;
  activeView: ActiveView;
  vaultIcon: VaultIconConfig | null;
  showAccountSettings: boolean;
  showVaultSettings: boolean;
  vaultSettingsTab: string;
  showShareDialog: boolean;
  statusMessage: string | null;
  openVaultByPath: (path: string) => Promise<void>;
  pickAndOpenVault: () => Promise<void>;
  closeVault: () => Promise<void>;
  removeRecentVault: (path: string) => Promise<void>;
  setVaultIcon: (icon: VaultIconConfig | null) => void;
  selectFile: (entry: TreeEntry) => Promise<void>;
  closeTab: (path: string) => void;
  refreshTree: () => Promise<void>;
  createNoteInVault: (parent: string, name: string) => Promise<void>;
  createFolderInVault: (parent: string, name: string) => Promise<void>;
  saveCurrentNote: (content: string) => Promise<void>;
  runSearch: (query: string) => Promise<void>;
  setActiveView: (view: ActiveView) => void;
  toggleTheme: () => void;
  setThemeMode: (mode: ThemeMode) => void;
  setThemePrefs: (prefs: ThemePreferences) => void;
  resetThemePrefs: () => void;
  setShortcut: (id: ShortcutActionId, binding: string) => void;
  resetShortcuts: () => void;
  setShowAccountSettings: (open: boolean) => void;
  setShowVaultSettings: (open: boolean, initialTab?: string) => void;
  setShowShareDialog: (open: boolean) => void;
}

const AppStateContext = createContext<AppStateContextValue | null>(null);

function resolveTheme(mode: ThemeMode): "light" | "dark" {
  if (mode === "light" || mode === "dark") return mode;
  if (typeof window !== "undefined" && typeof window.matchMedia === "function") {
    return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
  }
  return "dark";
}

function loadThemeMode(): ThemeMode {
  try {
    const saved = localStorage.getItem("cbk-theme");
    if (saved === "light" || saved === "dark" || saved === "system") return saved;
  } catch {
    // ignore
  }
  return "dark";
}

export const AppStateProvider: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  const [vault, setVault] = useState<VaultSummary | null>(null);
  const [recentVaults, setRecentVaults] = useState<VaultSummary[]>([]);
  const [tree, setTree] = useState<TreeEntry[]>([]);
  const [openTabs, setOpenTabs] = useState<TreeEntry[]>([]);
  const [activeFile, setActiveFile] = useState<TreeEntry | null>(null);
  const [noteContent, setNoteContent] = useState<string>("");
  const [searchQuery, setSearchQuery] = useState<string>("");
  const [searchResults, setSearchResults] = useState<NoteSearchResult[]>([]);
  const [themeMode, setThemeModeState] = useState<ThemeMode>(loadThemeMode);
  const [theme, setTheme] = useState<"light" | "dark">(() => resolveTheme(loadThemeMode()));
  const [themePrefs, setThemePrefsState] = useState<ThemePreferences>(loadThemePrefs);
  const [shortcuts, setShortcutsState] = useState<ShortcutBindings>(loadShortcutBindings);
  const [vaultIcon, setVaultIconState] = useState<VaultIconConfig | null>(null);

  useEffect(() => {
    applyThemePrefs(themePrefs);
  }, [themePrefs]);

  useEffect(() => {
    const resolved = resolveTheme(themeMode);
    setTheme(resolved);
    document.documentElement.setAttribute("data-theme", resolved);
    if (themeMode !== "system" || typeof window === "undefined" || !window.matchMedia) return;
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const onChange = (e: MediaQueryListEvent) => {
      const next = e.matches ? "dark" : "light";
      setTheme(next);
      document.documentElement.setAttribute("data-theme", next);
    };
    mq.addEventListener?.("change", onChange);
    return () => mq.removeEventListener?.("change", onChange);
  }, [themeMode]);

  const [activeView, setActiveView] = useState<ActiveView>("editor");
  const [showAccountSettings, setShowAccountSettings] = useState(false);
  const [showVaultSettingsState, setShowVaultSettingsState] = useState(false);
  const [vaultSettingsTab, setVaultSettingsTab] = useState("general");
  const [showShareDialog, setShowShareDialog] = useState(false);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);

  useEffect(() => {
    if (!vault?.path) {
      setVaultIconState(null);
      return;
    }
    const others = recentVaults.map((v) => v.path).filter((p) => p !== vault.path);
    setVaultIconState(ensureVaultIcon(vault.path, others));
  }, [vault?.path]);

  const setVaultIcon = (cfg: VaultIconConfig | null) => {
    setVaultIconState(cfg);
    if (!vault?.path) return;
    saveStoredVaultIcon(vault.path, cfg);
  };

  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const [recents, last] = await Promise.all([
          ipc.getRecentVaults().catch(() => []),
          ipc.getLastVault().catch(() => null),
        ]);
        if (cancelled) return;
        setRecentVaults(Array.isArray(recents) ? recents : []);
        if (last) {
          const opened = await ipc.openVault(last).catch(() => null);
          if (!cancelled && opened) {
            setVault(opened);
            const entries = await ipc.listTree(opened.epoch ?? null).catch(() => []);
            if (!cancelled) {
              setTree(Array.isArray(entries) ? entries : []);
              logBoot("tree-ready");
              requestAnimationFrame(() => logBoot("tree-painted"));
            }
          }
        }
        if (!cancelled) logBoot("auth-resolved");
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
    const otherPaths = recentVaults.map((v) => v.path).filter((p) => p !== opened.path);
    const assignedIcon = ensureVaultIcon(opened.path, otherPaths);
    setVaultIconState(assignedIcon);
    setVault(opened);
    setRecentVaults((prev) => [opened, ...prev.filter((v) => v.path !== opened.path)].slice(0, 12));
    const entries = await ipc.listTree(opened.epoch ?? null).catch(() => []);
    const list = Array.isArray(entries) ? entries : [];
    setTree(list);
    logBoot("tree-ready");
    requestAnimationFrame(() => logBoot("tree-painted"));
    setOpenTabs([]);
    setActiveFile(null);
    setNoteContent("");
    setActiveView("editor");
    const welcome = list.find((e) => !e.isDir && e.path.toLowerCase() === "welcome.md");
    if (welcome) {
      const text = await ipc.readNote(welcome.path, opened.epoch ?? null).catch(() => "");
      setActiveFile(welcome);
      setOpenTabs([welcome]);
      setNoteContent(typeof text === "string" ? text : "");
    }
    setStatusMessage(`Opened vault: ${opened.path}`);
  };

  const closeVault = async () => {
    await ipc.clearLastVault().catch(() => {});
    setVault(null);
    setTree([]);
    setOpenTabs([]);
    setActiveFile(null);
    setNoteContent("");
    setStatusMessage(null);
  };

  const removeRecentVault = async (path: string) => {
    await ipc.removeRecentVault(path).catch(() => {});
    setRecentVaults((prev) => prev.filter((v) => v.path !== path));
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
    if (["docx", "xlsx", "mp3", "wav", "ogg", "csv", "html", "htm"].includes(ext)) {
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

  const setThemeMode = (mode: ThemeMode) => {
    setThemeModeState(mode);
    const resolved = resolveTheme(mode);
    setTheme(resolved);
    document.documentElement.setAttribute("data-theme", resolved);
    try {
      localStorage.setItem("cbk-theme", mode);
    } catch {
      // ignore
    }
  };

  const toggleTheme = () => {
    const next: ThemeMode = theme === "dark" ? "light" : "dark";
    setThemeMode(next);
  };

  const setThemePrefs = (next: ThemePreferences) => {
    setThemePrefsState(next);
    saveThemePrefs(next);
  };

  const resetThemePrefs = () => {
    setThemePrefsState(DEFAULT_THEME_PREFS);
    saveThemePrefs(DEFAULT_THEME_PREFS);
    setThemeMode("dark");
  };

  const setShortcut = (id: ShortcutActionId, binding: string) => {
    const norm = normalizeBinding(binding);
    if (!norm) return;
    setShortcutsState((prev) => {
      const next = { ...prev, [id]: norm };
      saveShortcutBindings(next);
      return next;
    });
  };

  const resetShortcuts = () => {
    const next = { ...DEFAULT_SHORTCUTS };
    setShortcutsState(next);
    saveShortcutBindings(next);
  };

  const setShowVaultSettings = (open: boolean, initialTab?: string) => {
    if (initialTab) setVaultSettingsTab(initialTab);
    setShowVaultSettingsState(open);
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
        theme,
        themeMode,
        themePrefs,
        shortcuts,
        activeView,
        vaultIcon,
        showAccountSettings,
        showVaultSettings: showVaultSettingsState,
        vaultSettingsTab,
        showShareDialog,
        statusMessage,
        openVaultByPath,
        pickAndOpenVault,
        closeVault,
        removeRecentVault,
        setVaultIcon,
        selectFile,
        closeTab,
        refreshTree,
        createNoteInVault,
        createFolderInVault,
        saveCurrentNote,
        runSearch,
        setActiveView,
        toggleTheme,
        setThemeMode,
        setThemePrefs,
        resetThemePrefs,
        setShortcut,
        resetShortcuts,
        setShowAccountSettings,
        setShowVaultSettings,
        setShowShareDialog,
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
