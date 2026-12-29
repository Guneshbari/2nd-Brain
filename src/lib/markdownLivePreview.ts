import { type EditorState, type Range } from "@codemirror/state";
import {
  Decoration,
  type DecorationSet,
  EditorView,
  ViewPlugin,
  type ViewUpdate,
  WidgetType,
} from "@codemirror/view";
import { resolveEmojiShortcode } from "./emoji";

const hideDeco = Decoration.replace({});
const boldDeco = Decoration.mark({ class: "cm-md-bold" });
const italicDeco = Decoration.mark({ class: "cm-md-italic" });
const strikeDeco = Decoration.mark({ class: "cm-md-strike" });
const highlightDeco = Decoration.mark({ class: "cm-md-highlight" });
const codeDeco = Decoration.mark({ class: "cm-md-code" });
const tagDeco = Decoration.mark({ class: "cm-md-tag" });
const taskDoneDeco = Decoration.mark({ class: "cm-md-task-done" });
const quoteLineDeco = Decoration.line({ class: "cm-md-quote-line" });
const codeBlockLineDeco = Decoration.line({ class: "cm-md-codeblock-line" });
const headingLineDecos = [
  Decoration.line({ class: "cm-md-h1" }),
  Decoration.line({ class: "cm-md-h2" }),
  Decoration.line({ class: "cm-md-h3" }),
  Decoration.line({ class: "cm-md-h4" }),
  Decoration.line({ class: "cm-md-h5" }),
  Decoration.line({ class: "cm-md-h6" }),
];

class CheckboxWidget extends WidgetType {
  constructor(
    readonly checked: boolean,
    readonly bracketFrom: number,
    readonly bracketTo: number
  ) {
    super();
  }

  eq(other: CheckboxWidget): boolean {
    return (
      other.checked === this.checked &&
      other.bracketFrom === this.bracketFrom &&
      other.bracketTo === this.bracketTo
    );
  }

  toDOM(view: EditorView): HTMLElement {
    const input = document.createElement("input");
    input.type = "checkbox";
    input.className = "cm-md-checkbox";
    input.checked = this.checked;
    input.setAttribute("aria-label", this.checked ? "Mark task incomplete" : "Mark task complete");
    input.onmousedown = (e) => {
      e.preventDefault();
      e.stopPropagation();
      const next = this.checked ? "[ ]" : "[x]";
      view.dispatch({
        changes: { from: this.bracketFrom, to: this.bracketTo, insert: next },
      });
    };
    return input;
  }

  ignoreEvent(): boolean {
    return true;
  }
}

class BulletWidget extends WidgetType {
  eq(): boolean {
    return true;
  }

  toDOM(): HTMLElement {
    const span = document.createElement("span");
    span.className = "cm-md-bullet";
    span.setAttribute("aria-hidden", "true");
    span.textContent = "•";
    return span;
  }
}

class HrWidget extends WidgetType {
  eq(): boolean {
    return true;
  }

  toDOM(): HTMLElement {
    const hr = document.createElement("hr");
    hr.className = "cm-md-hr";
    return hr;
  }
}

class EmojiWidget extends WidgetType {
  constructor(
    readonly emoji: string,
    readonly shortcode: string
  ) {
    super();
  }

  eq(other: EmojiWidget): boolean {
    return other.emoji === this.emoji && other.shortcode === this.shortcode;
  }

  toDOM(): HTMLElement {
    const span = document.createElement("span");
    span.className = "cm-md-emoji";
    span.textContent = this.emoji;
    span.title = `:${this.shortcode}:`;
    return span;
  }
}

export function selectionTouchesRange(state: EditorState, from: number, to: number): boolean {
  for (const sel of state.selection.ranges) {
    if (sel.from <= to && sel.to >= from) return true;
  }
  return false;
}

export function buildLivePreviewDecorations(view: EditorView): DecorationSet {
  const { state } = view;
  const doc = state.doc;
  const lineRanges: Array<Range<Decoration>> = [];
  const replaceRanges: Array<{ from: number; to: number; deco: Decoration }> = [];
  const markRanges: Array<Range<Decoration>> = [];

  const canReplace = (from: number, to: number): boolean => {
    if (from >= to) return false;
    for (const r of replaceRanges) {
      if (from < r.to && to > r.from) return false;
    }
    return true;
  };

  const addReplace = (from: number, to: number, deco: Decoration = hideDeco) => {
    if (canReplace(from, to)) {
      replaceRanges.push({ from, to, deco });
    }
  };

  const addMark = (from: number, to: number, deco: Decoration) => {
    if (from < to) markRanges.push(deco.range(from, to));
  };

  // Track fenced code blocks across the visible region.
  const firstVisible = view.visibleRanges[0]?.from ?? 0;
  const lastVisible = view.visibleRanges[view.visibleRanges.length - 1]?.to ?? doc.length;
  const startLineNum = doc.lineAt(firstVisible).number;
  const endLineNum = doc.lineAt(lastVisible).number;

  // Check if we enter the visible region inside an already-opened code fence.
  let inCodeBlock = false;
  for (let ln = 1; ln < startLineNum; ln++) {
    if (/^\s{0,3}(```|~~~)/.test(doc.line(ln).text)) {
      inCodeBlock = !inCodeBlock;
    }
  }

  for (let ln = startLineNum; ln <= endLineNum; ln++) {
    const line = doc.line(ln);
    const text = line.text;
    const lineActive = selectionTouchesRange(state, line.from, line.to);

    // Fenced code blocks
    const fenceMatch = /^\s{0,3}(```|~~~)(.*)$/.exec(text);
    if (fenceMatch) {
      lineRanges.push(codeBlockLineDeco.range(line.from));
      if (!lineActive) {
        addReplace(line.from, line.to, hideDeco);
      }
      inCodeBlock = !inCodeBlock;
      continue;
    }
    if (inCodeBlock) {
      lineRanges.push(codeBlockLineDeco.range(line.from));
      continue;
    }

    // Horizontal rule
    if (/^\s{0,3}(?:-\s*){3,}$|^\s{0,3}(?:\*\s*){3,}$|^\s{0,3}(?:_\s*){3,}$/.test(text)) {
      if (!lineActive) {
        addReplace(line.from, line.to, Decoration.replace({ widget: new HrWidget() }));
      }
      continue;
    }

    // Headings (# .. ######)
    const headingMatch = /^(\s{0,3})(#{1,6})(\s+)/.exec(text);
    let isHeading = false;
    if (headingMatch) {
      isHeading = true;
      const level = headingMatch[2].length;
      lineRanges.push(headingLineDecos[Math.min(5, level - 1)].range(line.from));
      if (!lineActive) {
        addReplace(line.from, line.from + headingMatch[0].length);
      }
    }

    // Blockquotes
    const quoteMatch = /^(\s{0,3}>\s?)/.exec(text);
    if (quoteMatch) {
      lineRanges.push(quoteLineDeco.range(line.from));
      if (!lineActive) {
        addReplace(line.from, line.from + quoteMatch[0].length);
      }
    }

    // Interactive task checkboxes: - [ ] / - [x] / * [ ] / + [ ]
    const taskMatch = /^(\s*[-*+]\s+)(\[([ xX])\])(\s?)/.exec(text);
    if (taskMatch) {
      const checked = taskMatch[3].toLowerCase() === "x";
      const markerFrom = line.from;
      const markerTo = line.from + taskMatch[1].length + taskMatch[2].length;
      const bracketFrom = line.from + taskMatch[1].length;
      const bracketTo = bracketFrom + taskMatch[2].length;
      const markerActive = selectionTouchesRange(state, markerFrom, markerTo);
      if (!markerActive) {
        addReplace(
          markerFrom + taskMatch[1].length - (taskMatch[1].length > 0 ? taskMatch[1].length : 0),
          markerTo,
          Decoration.replace({ widget: new CheckboxWidget(checked, bracketFrom, bracketTo) })
        );
      }
      if (checked && line.from + taskMatch[0].length < line.to) {
        addMark(line.from + taskMatch[0].length, line.to, taskDoneDeco);
      }
    } else if (!isHeading) {
      // Unordered bullet list marker
      const bulletMatch = /^(\s*)([-*+])(\s+)/.exec(text);
      if (bulletMatch) {
        const bFrom = line.from + bulletMatch[1].length;
        const bTo = bFrom + bulletMatch[2].length;
        if (!selectionTouchesRange(state, line.from, line.from + bulletMatch[0].length)) {
          addReplace(bFrom, bTo, Decoration.replace({ widget: new BulletWidget() }));
        }
      }
    }

    // Inline code (parse first so we don't hide markdown syntax inside backticks)
    const inlineCodeSpans: Array<{ from: number; to: number }> = [];
    const codeRe = /(`+)([^`\n]+?)\1/g;
    let cm: RegExpExecArray | null;
    while ((cm = codeRe.exec(text)) !== null) {
      const fullFrom = line.from + cm.index;
      const fullTo = fullFrom + cm[0].length;
      const tickLen = cm[1].length;
      inlineCodeSpans.push({ from: fullFrom, to: fullTo });
      addMark(fullFrom, fullTo, codeDeco);
      if (!selectionTouchesRange(state, fullFrom, fullTo)) {
        addReplace(fullFrom, fullFrom + tickLen);
        addReplace(fullTo - tickLen, fullTo);
      }
    }

    const insideCode = (from: number, to: number) =>
      inlineCodeSpans.some((s) => from < s.to && to > s.from);

    // Wikilinks: [[target]] or [[target|alias]]
    const wikiRe = /\[\[([^\]|\n]+)(?:\|([^\]\n]+))?\]\]/g;
    let wm: RegExpExecArray | null;
    while ((wm = wikiRe.exec(text)) !== null) {
      const fullFrom = line.from + wm.index;
      const fullTo = fullFrom + wm[0].length;
      if (insideCode(fullFrom, fullTo)) continue;
      const target = wm[1].trim();
      const alias = wm[2];
      const active = selectionTouchesRange(state, fullFrom, fullTo);
      const linkDeco = Decoration.mark({
        class: "cm-wikilink",
        attributes: { "data-wikilink": target, role: "link" },
      });
      addMark(fullFrom, fullTo, linkDeco);
      if (!active) {
        if (alias !== undefined) {
          const aliasStart = fullFrom + 2 + wm[1].length + 1;
          addReplace(fullFrom, aliasStart);
          addReplace(fullTo - 2, fullTo);
        } else {
          addReplace(fullFrom, fullFrom + 2);
          addReplace(fullTo - 2, fullTo);
        }
      }
    }

    // Markdown links: [label](url)
    const linkRe = /\[([^\]\n]+)\]\(([^)\n]+)\)/g;
    let lm: RegExpExecArray | null;
    while ((lm = linkRe.exec(text)) !== null) {
      const fullFrom = line.from + lm.index;
      const fullTo = fullFrom + lm[0].length;
      if (insideCode(fullFrom, fullTo)) continue;
      const labelLen = lm[1].length;
      const url = lm[2].trim();
      const active = selectionTouchesRange(state, fullFrom, fullTo);
      addMark(
        fullFrom,
        fullTo,
        Decoration.mark({
          class: "cm-md-link",
          attributes: { "data-href": url, role: "link" },
        })
      );
      if (!active) {
        addReplace(fullFrom, fullFrom + 1);
        addReplace(fullFrom + 1 + labelLen, fullTo);
      }
    }

    // Bold + Italic (***text***)
    const boldItalicRe = /\*\*\*([^*\n]+)\*\*\*/g;
    let bim: RegExpExecArray | null;
    while ((bim = boldItalicRe.exec(text)) !== null) {
      const fullFrom = line.from + bim.index;
      const fullTo = fullFrom + bim[0].length;
      if (insideCode(fullFrom, fullTo)) continue;
      addMark(fullFrom, fullTo, boldDeco);
      addMark(fullFrom, fullTo, italicDeco);
      if (!selectionTouchesRange(state, fullFrom, fullTo)) {
        addReplace(fullFrom, fullFrom + 3);
        addReplace(fullTo - 3, fullTo);
      }
    }

    // Bold (**text** or __text__)
    const boldRe = /(\*\*|__)(?=\S)([^\n]+?)(?<=\S)\1/g;
    let bm: RegExpExecArray | null;
    while ((bm = boldRe.exec(text)) !== null) {
      const fullFrom = line.from + bm.index;
      const fullTo = fullFrom + bm[0].length;
      if (insideCode(fullFrom, fullTo)) continue;
      addMark(fullFrom, fullTo, boldDeco);
      if (!selectionTouchesRange(state, fullFrom, fullTo)) {
        addReplace(fullFrom, fullFrom + 2);
        addReplace(fullTo - 2, fullTo);
      }
    }

    // Italic (*text* or _text_)
    const italicRe = /(?<![*\w])(\*|_)([^*\n_]+)\1(?![*\w])/g;
    let im: RegExpExecArray | null;
    while ((im = italicRe.exec(text)) !== null) {
      const fullFrom = line.from + im.index;
      const fullTo = fullFrom + im[0].length;
      if (insideCode(fullFrom, fullTo)) continue;
      addMark(fullFrom, fullTo, italicDeco);
      if (!selectionTouchesRange(state, fullFrom, fullTo)) {
        addReplace(fullFrom, fullFrom + 1);
        addReplace(fullTo - 1, fullTo);
      }
    }

    // Strikethrough (~~text~~)
    const strikeRe = /~~([^~\n]+)~~/g;
    let sm: RegExpExecArray | null;
    while ((sm = strikeRe.exec(text)) !== null) {
      const fullFrom = line.from + sm.index;
      const fullTo = fullFrom + sm[0].length;
      if (insideCode(fullFrom, fullTo)) continue;
      addMark(fullFrom, fullTo, strikeDeco);
      if (!selectionTouchesRange(state, fullFrom, fullTo)) {
        addReplace(fullFrom, fullFrom + 2);
        addReplace(fullTo - 2, fullTo);
      }
    }

    // Highlight (==text==)
    const hlRe = /==([^=\n]+)==/g;
    let hlm: RegExpExecArray | null;
    while ((hlm = hlRe.exec(text)) !== null) {
      const fullFrom = line.from + hlm.index;
      const fullTo = fullFrom + hlm[0].length;
      if (insideCode(fullFrom, fullTo)) continue;
      addMark(fullFrom, fullTo, highlightDeco);
      if (!selectionTouchesRange(state, fullFrom, fullTo)) {
        addReplace(fullFrom, fullFrom + 2);
        addReplace(fullTo - 2, fullTo);
      }
    }

    // Inline #tags (excluding heading markers and URLs)
    if (!isHeading) {
      const tagRe = /(^|\s)(#[a-zA-Z][\w/-]*)/g;
      let tm: RegExpExecArray | null;
      while ((tm = tagRe.exec(text)) !== null) {
        const tagFrom = line.from + tm.index + tm[1].length;
        const tagTo = tagFrom + tm[2].length;
        if (insideCode(tagFrom, tagTo)) continue;
        addMark(tagFrom, tagTo, tagDeco);
      }
    }

    // Emoji shortcodes (:rocket:, :check:, etc.)
    const emojiRe = /:([a-z0-9_+-]+):/gi;
    let em: RegExpExecArray | null;
    while ((em = emojiRe.exec(text)) !== null) {
      const fullFrom = line.from + em.index;
      const fullTo = fullFrom + em[0].length;
      if (insideCode(fullFrom, fullTo)) continue;
      const emoji = resolveEmojiShortcode(em[1]);
      if (!emoji) continue;
      if (!selectionTouchesRange(state, fullFrom, fullTo)) {
        addReplace(
          fullFrom,
          fullTo,
          Decoration.replace({ widget: new EmojiWidget(emoji, em[1]) })
        );
      }
    }
  }

  const allRanges: Array<Range<Decoration>> = [
    ...lineRanges,
    ...replaceRanges.map((r) => r.deco.range(r.from, r.to)),
    ...markRanges,
  ];
  return Decoration.set(allRanges, true);
}

export const livePreviewPlugin = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    constructor(view: EditorView) {
      this.decorations = buildLivePreviewDecorations(view);
    }
    update(update: ViewUpdate) {
      if (
        update.docChanged ||
        update.viewportChanged ||
        update.selectionSet ||
        update.focusChanged
      ) {
        this.decorations = buildLivePreviewDecorations(update.view);
      }
    }
  },
  { decorations: (v) => v.decorations }
);

/**
 * Handles Enter on Markdown lists (tasks `- [ ] `, bullets `- /* /+ `, numbered `1. `).
 */
export function handleMarkdownEnter(view: EditorView): boolean {
  const { state } = view;
  const sel = state.selection.main;
  if (!sel.empty) return false;
  const line = state.doc.lineAt(sel.head);
  const before = line.text.slice(0, sel.head - line.from);

  // Task list item
  const taskMatch = /^(\s*)([-*+]\s+\[[ xX]\]\s)(.*)$/.exec(before);
  if (taskMatch) {
    if (taskMatch[3].length === 0 && sel.head === line.to) {
      view.dispatch({ changes: { from: line.from, to: line.to, insert: "" } });
      return true;
    }
    const insert = `\n${taskMatch[1]}- [ ] `;
    view.dispatch({
      changes: { from: sel.head, to: sel.head, insert },
      selection: { anchor: sel.head + insert.length },
    });
    return true;
  }

  // Unordered list item
  const bulletMatch = /^(\s*)([-*+]\s)(.*)$/.exec(before);
  if (bulletMatch) {
    if (bulletMatch[3].length === 0 && sel.head === line.to) {
      view.dispatch({ changes: { from: line.from, to: line.to, insert: "" } });
      return true;
    }
    const insert = `\n${bulletMatch[1]}${bulletMatch[2]}`;
    view.dispatch({
      changes: { from: sel.head, to: sel.head, insert },
      selection: { anchor: sel.head + insert.length },
    });
    return true;
  }

  // Ordered list item
  const orderedMatch = /^(\s*)(\d+)(\.\s)(.*)$/.exec(before);
  if (orderedMatch) {
    if (orderedMatch[4].length === 0 && sel.head === line.to) {
      view.dispatch({ changes: { from: line.from, to: line.to, insert: "" } });
      return true;
    }
    const nextNum = Number(orderedMatch[2]) + 1;
    const insert = `\n${orderedMatch[1]}${nextNum}${orderedMatch[3]}`;
    view.dispatch({
      changes: { from: sel.head, to: sel.head, insert },
      selection: { anchor: sel.head + insert.length },
    });
    return true;
  }

  return false;
}

/**
 * Wraps the current selection in inline Markdown markers (e.g., `**`, `*`, `~~`, `==`, `` ` ``).
 */
export function wrapSelection(view: EditorView, marker: string): boolean {
  const { state } = view;
  const sel = state.selection.main;
  const selected = state.doc.sliceString(sel.from, sel.to);
  const insert = `${marker}${selected}${marker}`;
  view.dispatch({
    changes: { from: sel.from, to: sel.to, insert },
    selection: {
      anchor: sel.from + marker.length,
      head: sel.to + marker.length,
    },
  });
  return true;
}

/**
 * Toggles a `- [ ] ` task checkbox prefix on the current line.
 */
export function toggleTaskCheckboxOnLine(view: EditorView): boolean {
  const { state } = view;
  const line = state.doc.lineAt(state.selection.main.head);
  const taskMatch = /^(\s*)[-*+]\s+\[([ xX])\]\s?/.exec(line.text);
  if (taskMatch) {
    const next = taskMatch[2].toLowerCase() === "x" ? `${taskMatch[1]}- [ ] ` : `${taskMatch[1]}- [x] `;
    view.dispatch({
      changes: { from: line.from, to: line.from + taskMatch[0].length, insert: next },
    });
    return true;
  }
  const bulletMatch = /^(\s*)[-*+]\s+/.exec(line.text);
  if (bulletMatch) {
    view.dispatch({
      changes: { from: line.from, to: line.from + bulletMatch[0].length, insert: `${bulletMatch[1]}- [ ] ` },
    });
    return true;
  }
  view.dispatch({
    changes: { from: line.from, to: line.from, insert: "- [ ] " },
  });
  return true;
}
