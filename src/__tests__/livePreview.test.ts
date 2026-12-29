import { describe, expect, it } from "vitest";
import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { resolveEmojiShortcode, searchEmojis } from "../lib/emoji";
import {
  handleMarkdownEnter,
  livePreviewPlugin,
  selectionTouchesRange,
  toggleTaskCheckboxOnLine,
  wrapSelection,
} from "../lib/markdownLivePreview";

function createEditor(doc: string, anchor = doc.length): { view: EditorView; destroy: () => void } {
  const parent = document.createElement("div");
  document.body.appendChild(parent);
  const view = new EditorView({
    state: EditorState.create({
      doc,
      selection: { anchor },
      extensions: [livePreviewPlugin],
    }),
    parent,
  });
  return {
    view,
    destroy: () => {
      view.destroy();
      parent.remove();
    },
  };
}

describe("Markdown Live Preview & Emoji support", () => {
  it("hides heading, bold, wikilink, and emoji syntax when cursor is away", () => {
    const doc = "# Heading\n\nSome **bold** word and [[Target]] :rocket:\n\nCursor line";
    const { view, destroy } = createEditor(doc, doc.length);
    try {
      const rendered = view.dom.textContent ?? "";
      expect(rendered).toContain("Heading");
      expect(rendered).toContain("bold");
      expect(rendered).toContain("Target");
      expect(rendered).toContain("🚀");
      expect(rendered).not.toContain("# Heading");
      expect(rendered).not.toContain("**bold**");
      expect(rendered).not.toContain("[[Target]]");
      expect(rendered).not.toContain(":rocket:");
    } finally {
      destroy();
    }
  });

  it("reveals raw markdown syntax when cursor moves onto a token", () => {
    const doc = "# Heading\n\nSome **bold** word";
    const boldStart = doc.indexOf("**bold**") + 3;
    const { view, destroy } = createEditor(doc, boldStart);
    try {
      expect(selectionTouchesRange(view.state, doc.indexOf("**"), doc.indexOf("**") + 8)).toBe(
        true
      );
      const rendered = view.dom.textContent ?? "";
      expect(rendered).toContain("**bold**");
      // Heading line is NOT touched by cursor, so its `# ` remains hidden.
      expect(rendered).not.toContain("# Heading");
    } finally {
      destroy();
    }
  });

  it("renders interactive checkboxes and toggles task state", () => {
    const doc = "- [ ] First task\n\nPlain line";
    const { view, destroy } = createEditor(doc, doc.length);
    try {
      const checkbox = view.dom.querySelector<HTMLInputElement>("input.cm-md-checkbox");
      expect(checkbox).toBeTruthy();
      expect(checkbox?.checked).toBe(false);

      // Toggle via helper
      view.dispatch({ selection: { anchor: 0 } });
      expect(toggleTaskCheckboxOnLine(view)).toBe(true);
      expect(view.state.doc.toString()).toContain("- [x] First task");

      expect(toggleTaskCheckboxOnLine(view)).toBe(true);
      expect(view.state.doc.toString()).toContain("- [ ] First task");
    } finally {
      destroy();
    }
  });

  it("continues task, bullet, and numbered lists on Enter and wraps selection", () => {
    const t = createEditor("- [ ] Item", 10);
    try {
      expect(handleMarkdownEnter(t.view)).toBe(true);
      expect(t.view.state.doc.toString()).toBe("- [ ] Item\n- [ ] ");
      // Empty task exits list on second Enter
      expect(handleMarkdownEnter(t.view)).toBe(true);
      expect(t.view.state.doc.toString()).toBe("- [ ] Item\n");
    } finally {
      t.destroy();
    }

    const n = createEditor("1. First", 8);
    try {
      expect(handleMarkdownEnter(n.view)).toBe(true);
      expect(n.view.state.doc.toString()).toBe("1. First\n2. ");
    } finally {
      n.destroy();
    }

    const w = createEditor("hello", 0);
    try {
      w.view.dispatch({ selection: { anchor: 0, head: 5 } });
      expect(wrapSelection(w.view, "**")).toBe(true);
      expect(w.view.state.doc.toString()).toBe("**hello**");
    } finally {
      w.destroy();
    }
  });

  it("resolves and searches emoji shortcodes", () => {
    expect(resolveEmojiShortcode("rocket")).toBe("🚀");
    expect(resolveEmojiShortcode("check")).toBe("✅");
    expect(resolveEmojiShortcode("nonexistent_xyz")).toBeNull();
    expect(searchEmojis("rock", 5).some((e) => e.shortcode === "rocket")).toBe(true);
  });
});
