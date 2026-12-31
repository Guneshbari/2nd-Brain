import React, { useEffect, useMemo, useRef, useState } from "react";
import {
  Activity,
  Bot,
  FilePlus,
  FileText,
  FolderKanban,
  FolderOpen,
  LayoutDashboard,
  Maximize2,
  Network,
  Search,
  Settings,
  Share2,
  ShieldCheck,
  Sliders,
  Sparkles,
  Sun,
  Wand2,
  X,
} from "lucide-react";
import { TreeEntry } from "../api/ipc";
import { useAppState } from "../state/appStore";

interface PaletteItem {
  id: string;
  group: "Actions" | "Views" | "Notes";
  label: string;
  hint?: string;
  icon: React.ReactNode;
  run: () => void;
}

interface CommandPaletteProps {
  open: boolean;
  onClose: () => void;
  onToggleFocusMode: () => void;
  onNewNote: () => void;
  onOpenSetup?: () => void;
}

function displayName(entry: TreeEntry): string {
  const base = entry.name || entry.path.split(/[\\/]/).pop() || entry.path;
  return base.replace(/\.(md|markdown)$/i, "");
}

export const CommandPalette: React.FC<CommandPaletteProps> = ({
  open,
  onClose,
  onToggleFocusMode,
  onNewNote,
  onOpenSetup,
}) => {
  const {
    tree,
    selectFile,
    setActiveView,
    toggleTheme,
    pickAndOpenVault,
    setShowVaultSettings,
    setShowAccountSettings,
    setShowShareDialog,
    shortcuts,
  } = useAppState();
  const [query, setQuery] = useState("");
  const [activeIdx, setActiveIdx] = useState(0);
  const [keyboardNav, setKeyboardNav] = useState(false);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const listRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (open) {
      setQuery("");
      setActiveIdx(0);
      setKeyboardNav(false);
      requestAnimationFrame(() => inputRef.current?.focus());
    }
  }, [open]);

  const items = useMemo<PaletteItem[]>(() => {
    const actions: PaletteItem[] = [
      {
        id: "act-new-note",
        group: "Actions",
        label: "New Note",
        hint: shortcuts.newNote,
        icon: <FilePlus size={15} />,
        run: onNewNote,
      },
      {
        id: "act-focus",
        group: "Actions",
        label: "Toggle Focus Mode",
        hint: "Editor",
        icon: <Maximize2 size={15} />,
        run: onToggleFocusMode,
      },
      {
        id: "act-theme",
        group: "Actions",
        label: "Toggle Light / Dark Theme",
        hint: shortcuts.toggleTheme,
        icon: <Sun size={15} />,
        run: toggleTheme,
      },
      {
        id: "act-open-vault",
        group: "Actions",
        label: "Switch Vault Folder",
        icon: <FolderOpen size={15} />,
        run: () => void pickAndOpenVault(),
      },
      {
        id: "act-vault-settings",
        group: "Actions",
        label: "Vault Settings",
        hint: shortcuts.vaultSettings,
        icon: <Sliders size={15} />,
        run: () => setShowVaultSettings(true),
      },
      {
        id: "act-account-settings",
        group: "Actions",
        label: "Settings & Shortcuts",
        hint: shortcuts.settings,
        icon: <Settings size={15} />,
        run: () => setShowAccountSettings(true),
      },
      {
        id: "act-share",
        group: "Actions",
        label: "Share Document",
        icon: <Share2 size={15} />,
        run: () => setShowShareDialog(true),
      },
      ...(onOpenSetup
        ? [
            {
              id: "act-setup",
              group: "Actions" as const,
              label: "Knowledge Workspace Setup",
              hint: "Wizard",
              icon: <Wand2 size={15} />,
              run: onOpenSetup,
            },
          ]
        : []),
    ];

    const views: PaletteItem[] = [
      {
        id: "view-search",
        group: "Views",
        label: "Full-Text Search",
        hint: shortcuts.search,
        icon: <Search size={15} />,
        run: () => setActiveView("search"),
      },
      {
        id: "view-graph",
        group: "Views",
        label: "Knowledge Graph",
        hint: shortcuts.graph,
        icon: <Network size={15} />,
        run: () => setActiveView("graph"),
      },
      {
        id: "view-dashboard",
        group: "Views",
        label: "Dashboards",
        icon: <LayoutDashboard size={14} />,
        run: () => setActiveView("dashboard"),
      },
      {
        id: "view-skills",
        group: "Views",
        label: "Skills",
        icon: <Sparkles size={14} />,
        run: () => setActiveView("skills"),
      },
      {
        id: "view-optimizer",
        group: "Views",
        label: "Knowledge Health & Optimizer",
        hint: "F1–F10",
        icon: <Activity size={14} />,
        run: () => setActiveView("optimizer"),
      },
      {
        id: "view-operators",
        group: "Views",
        label: "Autonomous Knowledge Operators",
        hint: "Schedules",
        icon: <Bot size={14} />,
        run: () => setActiveView("operators"),
      },
      {
        id: "view-projects",
        group: "Views",
        label: "Project Intelligence & Activity Timeline",
        hint: "Projects",
        icon: <FolderKanban size={14} />,
        run: () => setActiveView("projects"),
      },
      {
        id: "view-remote",
        group: "Views",
        label: "Remote Access & Interoperability",
        hint: "REST / MCP",
        icon: <ShieldCheck size={14} />,
        run: () => setActiveView("remote"),
      },
    ];

    const notes: PaletteItem[] = tree
      .filter((e) => e.kind !== "folder" && !e.isDir && !e.is_dir && /\.md$/i.test(e.path))
      .slice(0, 60)
      .map((entry) => ({
        id: `note-${entry.path}`,
        group: "Notes",
        label: displayName(entry),
        hint: entry.path,
        icon: <FileText size={14} />,
        run: () => void selectFile(entry),
      }));

    const q = query.trim().toLowerCase();
    const all = [...actions, ...views, ...notes];
    if (!q) return all.slice(0, 24);
    return all.filter(
      (item) =>
        item.label.toLowerCase().includes(q) ||
        (item.hint?.toLowerCase().includes(q) ?? false) ||
        item.group.toLowerCase().includes(q)
    );
  }, [
    tree,
    query,
    onNewNote,
    onToggleFocusMode,
    toggleTheme,
    pickAndOpenVault,
    setShowVaultSettings,
    setShowAccountSettings,
    setShowShareDialog,
    onOpenSetup,
    setActiveView,
    selectFile,
  ]);

  useEffect(() => {
    setActiveIdx(0);
  }, [query]);

  useEffect(() => {
    if (!open || !listRef.current) return;
    const activeEl = listRef.current.querySelector<HTMLElement>(".sb-palette-item.active");
    if (activeEl && typeof activeEl.scrollIntoView === "function") {
      activeEl.scrollIntoView({ block: "nearest", behavior: "smooth" });
    }
  }, [activeIdx, open, items.length]);

  if (!open) return null;

  const execute = (item: PaletteItem | undefined) => {
    if (!item) return;
    onClose();
    item.run();
  };

  const groups: Array<"Actions" | "Views" | "Notes"> = ["Actions", "Views", "Notes"];

  return (
    <div
      className="sb-backdrop"
      onClick={onClose}
      role="dialog"
      aria-modal="true"
      aria-label="Command palette"
    >
      <div className="sb-palette" onClick={(e) => e.stopPropagation()}>
        <div className="sb-palette-input-row">
          <Search size={16} style={{ color: "var(--sb-muted)", flexShrink: 0 }} />
          <input
            ref={inputRef}
            className="sb-palette-input"
            placeholder="Jump to a note, view, or command..."
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                e.preventDefault();
                onClose();
              } else if (e.key === "ArrowDown") {
                e.preventDefault();
                setKeyboardNav(true);
                setActiveIdx((i) => Math.min(i + 1, Math.max(0, items.length - 1)));
              } else if (e.key === "ArrowUp") {
                e.preventDefault();
                setKeyboardNav(true);
                setActiveIdx((i) => Math.max(i - 1, 0));
              } else if (e.key === "Home") {
                e.preventDefault();
                setKeyboardNav(true);
                setActiveIdx(0);
              } else if (e.key === "End") {
                e.preventDefault();
                setKeyboardNav(true);
                setActiveIdx(Math.max(0, items.length - 1));
              } else if (e.key === "Enter") {
                e.preventDefault();
                execute(items[activeIdx]);
              }
            }}
          />
          <kbd className="sb-kbd">Esc</kbd>
          <button
            type="button"
            className="sb-icon-btn sb-dialog-close"
            onClick={onClose}
            aria-label="Close"
            title="Close"
          >
            <X size={15} />
          </button>
        </div>

        <div
          className={`sb-palette-list${keyboardNav ? " is-kb-nav" : ""}`}
          ref={listRef}
          onMouseMove={() => {
            if (keyboardNav) setKeyboardNav(false);
          }}
        >
          {items.length === 0 ? (
            <div style={{ padding: "24px 12px", textAlign: "center", color: "var(--sb-muted)", fontSize: 13 }}>
              No matching commands or notes.
            </div>
          ) : (
            groups.map((group) => {
              const groupItems = items
                .map((item, idx) => ({ item, idx }))
                .filter(({ item }) => item.group === group);
              if (groupItems.length === 0) return null;
              return (
                <div key={group}>
                  <div className="sb-palette-group">{group}</div>
                  {groupItems.map(({ item, idx }) => (
                    <button
                      key={item.id}
                      type="button"
                      className={`sb-palette-item${idx === activeIdx ? " active" : ""}`}
                      onMouseEnter={() => {
                        if (!keyboardNav) setActiveIdx(idx);
                      }}
                      onClick={() => execute(item)}
                    >
                      <span style={{ opacity: 0.75, display: "inline-flex" }}>{item.icon}</span>
                      <span style={{ flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                        {item.label}
                      </span>
                      {item.hint && (
                        <span
                          style={{
                            fontSize: 12.5,
                            color: "var(--sb-muted)",
                            maxWidth: 180,
                            overflow: "hidden",
                            textOverflow: "ellipsis",
                            whiteSpace: "nowrap",
                          }}
                        >
                          {item.hint}
                        </span>
                      )}
                    </button>
                  ))}
                </div>
              );
            })
          )}
        </div>

        <div className="sb-palette-footer">
          <span>
            <kbd className="sb-kbd">↑</kbd> <kbd className="sb-kbd">↓</kbd> navigate
          </span>
          <span>
            <kbd className="sb-kbd">↵</kbd> select
          </span>
          <span>
            <kbd className="sb-kbd">Esc</kbd> close
          </span>
        </div>
      </div>
    </div>
  );
};
