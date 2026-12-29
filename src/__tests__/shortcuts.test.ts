import { beforeEach, describe, expect, it } from "vitest";
import {
  DEFAULT_SHORTCUTS,
  detectShortcutConflicts,
  eventMatchesShortcut,
  loadShortcutBindings,
  normalizeBinding,
  saveShortcutBindings,
} from "../lib/shortcuts";

describe("Keyboard shortcuts & conflict detection", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it("has zero conflicts across all default shortcuts", () => {
    const conflicts = detectShortcutConflicts(DEFAULT_SHORTCUTS);
    for (const list of Object.values(conflicts)) {
      expect(list).toEqual([]);
    }
  });

  it("detects duplicate bindings and OS/editor reserved warnings", () => {
    const custom = {
      ...DEFAULT_SHORTCUTS,
      newNote: "Ctrl+Shift+F", // duplicates search
      graph: "Ctrl+S", // conflicts with Save
      toggleTheme: "Meta+T", // WM/OS conflict warning
    };
    const conflicts = detectShortcutConflicts(custom);
    expect(conflicts.newNote.some((c) => c.severity === "error")).toBe(true);
    expect(conflicts.search.some((c) => c.severity === "error")).toBe(true);
    expect(conflicts.graph.some((c) => c.severity === "warning")).toBe(true);
    expect(conflicts.toggleTheme.some((c) => c.severity === "warning")).toBe(true);
  });

  it("matches KeyboardEvents and persists customized shortcuts", () => {
    expect(normalizeBinding("shift+ctrl+e")).toBe("Ctrl+Shift+E");
    const ev = new KeyboardEvent("keydown", { key: "k", ctrlKey: true });
    expect(eventMatchesShortcut(ev, "Ctrl+K")).toBe(true);
    expect(eventMatchesShortcut(ev, "Ctrl+Shift+K")).toBe(false);

    const updated = { ...DEFAULT_SHORTCUTS, graph: "Ctrl+Alt+G" };
    saveShortcutBindings(updated);
    expect(loadShortcutBindings().graph).toBe("Ctrl+Alt+G");
  });
});
