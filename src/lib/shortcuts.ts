export type ShortcutActionId =
  | "palette"
  | "newNote"
  | "newFolder"
  | "toggleSidebar"
  | "toggleActivity"
  | "search"
  | "graph"
  | "toggleTheme"
  | "fontSizeUp"
  | "fontSizeDown"
  | "fontSizeReset"
  | "vaultSettings"
  | "settings"
  | "closeTab"
  | "nextTab"
  | "prevTab";

export interface ShortcutDef {
  id: ShortcutActionId;
  label: string;
  group: "Navigation" | "Files" | "Workspace" | "Settings";
  defaultBinding: string;
}

export const SHORTCUT_DEFS: ShortcutDef[] = [
  { id: "palette", label: "Command palette / Quick jump", group: "Navigation", defaultBinding: "Ctrl+K" },
  { id: "search", label: "Full-text search", group: "Navigation", defaultBinding: "Ctrl+Shift+F" },
  { id: "graph", label: "Toggle knowledge graph", group: "Navigation", defaultBinding: "Ctrl+Shift+G" },
  { id: "nextTab", label: "Next open tab", group: "Navigation", defaultBinding: "Ctrl+PageDown" },
  { id: "prevTab", label: "Previous open tab", group: "Navigation", defaultBinding: "Ctrl+PageUp" },
  { id: "newNote", label: "New note", group: "Files", defaultBinding: "Ctrl+N" },
  { id: "newFolder", label: "New folder", group: "Files", defaultBinding: "Ctrl+Shift+N" },
  { id: "closeTab", label: "Close active tab", group: "Files", defaultBinding: "Ctrl+W" },
  { id: "toggleSidebar", label: "Toggle sidebar", group: "Workspace", defaultBinding: "Ctrl+\\" },
  { id: "toggleActivity", label: "Toggle activity sidebar", group: "Workspace", defaultBinding: "Ctrl+Shift+E" },
  { id: "toggleTheme", label: "Toggle light / dark theme", group: "Workspace", defaultBinding: "Ctrl+Shift+L" },
  { id: "fontSizeUp", label: "Increase font size", group: "Workspace", defaultBinding: "Ctrl+=" },
  { id: "fontSizeDown", label: "Decrease font size", group: "Workspace", defaultBinding: "Ctrl+-" },
  { id: "fontSizeReset", label: "Reset font size", group: "Workspace", defaultBinding: "Ctrl+0" },
  { id: "vaultSettings", label: "Vault settings", group: "Settings", defaultBinding: "Ctrl+," },
  { id: "settings", label: "App settings & shortcuts", group: "Settings", defaultBinding: "Ctrl+Shift+," },
];

export type ShortcutBindings = Record<ShortcutActionId, string>;

export const DEFAULT_SHORTCUTS: ShortcutBindings = SHORTCUT_DEFS.reduce((acc, def) => {
  acc[def.id] = def.defaultBinding;
  return acc;
}, {} as ShortcutBindings);

const STORAGE_KEY = "sb.shortcuts.v1";

const RESERVED_SYSTEM_BINDINGS = new Map<string, string>([
  ["Alt+Tab", "Reserved by OS window switcher"],
  ["Alt+F4", "Reserved by OS to close window"],
  ["Ctrl+Q", "Commonly reserved to quit app/window"],
  ["Ctrl+Alt+Delete", "Reserved by OS security screen"],
  ["Ctrl+C", "Conflicts with Copy"],
  ["Ctrl+V", "Conflicts with Paste"],
  ["Ctrl+X", "Conflicts with Cut"],
  ["Ctrl+Z", "Conflicts with Undo"],
  ["Ctrl+Y", "Conflicts with Redo"],
  ["Ctrl+A", "Conflicts with Select All"],
  ["Ctrl+S", "Conflicts with Save Note"],
  ["Ctrl+B", "Conflicts with Editor Bold"],
  ["Ctrl+I", "Conflicts with Editor Italic"],
]);

function normalizeKeyName(key: string): string {
  if (key === " ") return "Space";
  if (key.length === 1) return key.toUpperCase();
  return key;
}

export function normalizeBinding(raw: string): string {
  const parts = raw
    .split("+")
    .map((p) => p.trim())
    .filter(Boolean);
  if (parts.length === 0) return "";
  const mods: string[] = [];
  let key = "";
  for (const p of parts) {
    const lower = p.toLowerCase();
    if (lower === "ctrl" || lower === "control" || lower === "mod") {
      if (!mods.includes("Ctrl")) mods.push("Ctrl");
    } else if (lower === "shift") {
      if (!mods.includes("Shift")) mods.push("Shift");
    } else if (lower === "alt" || lower === "option") {
      if (!mods.includes("Alt")) mods.push("Alt");
    } else if (lower === "meta" || lower === "super" || lower === "cmd") {
      if (!mods.includes("Meta")) mods.push("Meta");
    } else {
      key = normalizeKeyName(p);
    }
  }
  const orderedMods = ["Ctrl", "Alt", "Shift", "Meta"].filter((m) => mods.includes(m));
  return key ? [...orderedMods, key].join("+") : "";
}

export function loadShortcutBindings(): ShortcutBindings {
  const base: ShortcutBindings = { ...DEFAULT_SHORTCUTS };
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return base;
    const parsed = JSON.parse(raw) as Partial<Record<ShortcutActionId, string>>;
    for (const def of SHORTCUT_DEFS) {
      const val = parsed[def.id];
      if (typeof val === "string" && val.trim().length > 0) {
        const norm = normalizeBinding(val);
        if (norm) base[def.id] = norm;
      }
    }
  } catch {
    // ignore storage errors
  }
  return base;
}

export function saveShortcutBindings(bindings: ShortcutBindings): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(bindings));
  } catch {
    // ignore storage errors
  }
}

export function eventToShortcutString(e: KeyboardEvent): string | null {
  if (["Control", "Shift", "Alt", "Meta"].includes(e.key)) return null;
  const parts: string[] = [];
  if (e.ctrlKey) parts.push("Ctrl");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  if (e.metaKey) parts.push("Meta");
  if (parts.length === 0) return null;
  let key = e.key;
  if (e.key === "<") key = ",";
  parts.push(normalizeKeyName(key));
  return normalizeBinding(parts.join("+"));
}

export function eventMatchesShortcut(e: KeyboardEvent, binding: string): boolean {
  const norm = normalizeBinding(binding);
  if (!norm) return false;
  const parts = norm.split("+");
  const keyPart = parts[parts.length - 1];
  const needsCtrl = parts.includes("Ctrl");
  const needsAlt = parts.includes("Alt");
  const needsShift = parts.includes("Shift");
  const needsMeta = parts.includes("Meta");

  const modMatches = needsCtrl ? e.ctrlKey || e.metaKey : !e.ctrlKey && !(needsMeta ? false : e.metaKey);
  if (!modMatches) return false;
  if (needsAlt !== e.altKey) return false;
  if (needsShift !== e.shiftKey) return false;

  const pressedKey = e.key === "<" && needsShift ? "," : normalizeKeyName(e.key);
  return pressedKey.toLowerCase() === keyPart.toLowerCase();
}

export interface ShortcutConflict {
  actionId: ShortcutActionId;
  binding: string;
  severity: "warning" | "error";
  message: string;
}

export function detectShortcutConflicts(
  bindings: ShortcutBindings
): Record<ShortcutActionId, ShortcutConflict[]> {
  const result = {} as Record<ShortcutActionId, ShortcutConflict[]>;
  const byBinding = new Map<string, ShortcutActionId[]>();

  for (const def of SHORTCUT_DEFS) {
    result[def.id] = [];
    const norm = normalizeBinding(bindings[def.id]);
    if (!norm) continue;
    const list = byBinding.get(norm) ?? [];
    list.push(def.id);
    byBinding.set(norm, list);
  }

  for (const def of SHORTCUT_DEFS) {
    const norm = normalizeBinding(bindings[def.id]);
    if (!norm) continue;

    // Duplicate app-level shortcuts
    const dupes = byBinding.get(norm) ?? [];
    if (dupes.length > 1) {
      const others = dupes
        .filter((id) => id !== def.id)
        .map((id) => SHORTCUT_DEFS.find((d) => d.id === id)?.label ?? id);
      result[def.id].push({
        actionId: def.id,
        binding: norm,
        severity: "error",
        message: `Duplicates: ${others.join(", ")}`,
      });
    }

    // System / WM / editor reserved warnings
    if (norm.startsWith("Meta+") || norm.includes("+Meta+")) {
      result[def.id].push({
        actionId: def.id,
        binding: norm,
        severity: "warning",
        message: "Super/Meta shortcuts often conflict with your window manager or OS.",
      });
    } else if (RESERVED_SYSTEM_BINDINGS.has(norm)) {
      result[def.id].push({
        actionId: def.id,
        binding: norm,
        severity: "warning",
        message: RESERVED_SYSTEM_BINDINGS.get(norm)!,
      });
    }
  }

  return result;
}
