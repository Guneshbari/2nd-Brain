export type AccentPresetId = "indigo" | "emerald" | "amber" | "rose" | "cyan" | "violet";
export type FontScaleId = "compact" | "comfortable" | "large";
export type UiFontId =
  | "system"
  | "inter"
  | "plus-jakarta"
  | "ibm-plex"
  | "manrope"
  | "serif"
  | "mono";
export type EditorFontId =
  | "sans"
  | "inter"
  | "ibm-plex"
  | "serif"
  | "editorial"
  | "mono"
  | "fira-code";

export interface ThemePreferences {
  accent: AccentPresetId;
  fontScale: FontScaleId;
  uiFontSize: number;
  editorFontSize: number;
  uiFont: UiFontId;
  editorFont: EditorFontId;
}

export const UI_FONT_MIN = 13;
export const UI_FONT_MAX = 22;
export const EDITOR_FONT_MIN = 13;
export const EDITOR_FONT_MAX = 26;

export const UI_FONT_OPTIONS: Array<{ id: UiFontId; label: string; stack: string }> = [
  {
    id: "system",
    label: "System UI",
    stack:
      'system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", "Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji", sans-serif',
  },
  {
    id: "inter",
    label: "Inter",
    stack:
      '"Inter", "Open Sauce Two", system-ui, -apple-system, "Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji", sans-serif',
  },
  {
    id: "plus-jakarta",
    label: "Plus Jakarta Sans",
    stack:
      '"Plus Jakarta Sans", "Inter", system-ui, -apple-system, "Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji", sans-serif',
  },
  {
    id: "ibm-plex",
    label: "IBM Plex Sans",
    stack:
      '"IBM Plex Sans", "Inter", system-ui, -apple-system, "Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji", sans-serif',
  },
  {
    id: "manrope",
    label: "Manrope",
    stack:
      '"Manrope", "Inter", system-ui, -apple-system, "Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji", sans-serif',
  },
  {
    id: "serif",
    label: "Serif (Georgia)",
    stack:
      '"Georgia", "Iowan Old Style", "Times New Roman", "Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji", serif',
  },
  {
    id: "mono",
    label: "Monospace",
    stack:
      '"JetBrains Mono", ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji", monospace',
  },
];

export const EDITOR_FONT_OPTIONS: Array<{ id: EditorFontId; label: string; stack: string }> = [
  { id: "sans", label: "Match UI", stack: "var(--sb-font)" },
  {
    id: "inter",
    label: "Inter",
    stack:
      '"Inter", "Open Sauce Two", system-ui, -apple-system, "Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji", sans-serif',
  },
  {
    id: "ibm-plex",
    label: "IBM Plex Sans",
    stack:
      '"IBM Plex Sans", "Inter", system-ui, -apple-system, "Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji", sans-serif',
  },
  {
    id: "serif",
    label: "Georgia Serif",
    stack:
      '"Georgia", "Iowan Old Style", "Times New Roman", "Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji", serif',
  },
  {
    id: "editorial",
    label: "Editorial Serif",
    stack:
      '"Palatino Linotype", "Book Antiqua", Palatino, Charter, Georgia, "Noto Color Emoji", serif',
  },
  {
    id: "mono",
    label: "JetBrains Mono",
    stack:
      '"JetBrains Mono", ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji", monospace',
  },
  {
    id: "fira-code",
    label: "Fira Code",
    stack:
      '"Fira Code", "JetBrains Mono", ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji", monospace',
  },
];

export const ACCENT_PRESETS: Array<{
  id: AccentPresetId;
  label: string;
  accent: string;
  hover: string;
  soft: string;
  text: string;
}> = [
  {
    id: "indigo",
    label: "Indigo",
    accent: "#5260e6",
    hover: "#6270f0",
    soft: "rgba(82, 96, 230, 0.18)",
    text: "#b7c0ff",
  },
  {
    id: "emerald",
    label: "Emerald",
    accent: "#047857",
    hover: "#065f46",
    soft: "rgba(4, 120, 87, 0.18)",
    text: "#6ee7b7",
  },
  {
    id: "amber",
    label: "Amber",
    accent: "#b45309",
    hover: "#92400e",
    soft: "rgba(180, 83, 9, 0.18)",
    text: "#fcd34d",
  },
  {
    id: "rose",
    label: "Rose",
    accent: "#db2777",
    hover: "#ec4899",
    soft: "rgba(219, 39, 119, 0.18)",
    text: "#f9a8d4",
  },
  {
    id: "cyan",
    label: "Cyan",
    accent: "#0e7490",
    hover: "#155e75",
    soft: "rgba(14, 116, 144, 0.18)",
    text: "#67e8f9",
  },
  {
    id: "violet",
    label: "Violet",
    accent: "#7c3aed",
    hover: "#8b5cf6",
    soft: "rgba(124, 58, 237, 0.18)",
    text: "#c4b5fd",
  },
];

export const DEFAULT_THEME_PREFS: ThemePreferences = {
  accent: "indigo",
  fontScale: "comfortable",
  uiFontSize: 16,
  editorFontSize: 17,
  uiFont: "inter",
  editorFont: "sans",
};

const STORAGE_KEY = "sb.themePrefs.v1";

function clamp(n: number, min: number, max: number, fallback: number): number {
  if (!Number.isFinite(n)) return fallback;
  return Math.min(max, Math.max(min, Math.round(n)));
}

export function loadThemePrefs(): ThemePreferences {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return DEFAULT_THEME_PREFS;
    const parsed = JSON.parse(raw) as Partial<ThemePreferences>;
    const fontScale: FontScaleId =
      parsed.fontScale === "compact" ||
      parsed.fontScale === "comfortable" ||
      parsed.fontScale === "large"
        ? parsed.fontScale
        : DEFAULT_THEME_PREFS.fontScale;
    const legacyUi = fontScale === "compact" ? 14 : fontScale === "large" ? 18 : 16;
    const legacyEd = fontScale === "compact" ? 15 : fontScale === "large" ? 19 : 17;
    return {
      accent:
        parsed.accent && ACCENT_PRESETS.some((p) => p.id === parsed.accent)
          ? parsed.accent
          : DEFAULT_THEME_PREFS.accent,
      fontScale,
      uiFontSize: clamp(
        typeof parsed.uiFontSize === "number" ? parsed.uiFontSize : legacyUi,
        UI_FONT_MIN,
        UI_FONT_MAX,
        DEFAULT_THEME_PREFS.uiFontSize
      ),
      editorFontSize: clamp(
        typeof parsed.editorFontSize === "number" ? parsed.editorFontSize : legacyEd,
        EDITOR_FONT_MIN,
        EDITOR_FONT_MAX,
        DEFAULT_THEME_PREFS.editorFontSize
      ),
      uiFont:
        parsed.uiFont && UI_FONT_OPTIONS.some((f) => f.id === parsed.uiFont)
          ? parsed.uiFont
          : DEFAULT_THEME_PREFS.uiFont,
      editorFont:
        parsed.editorFont && EDITOR_FONT_OPTIONS.some((f) => f.id === parsed.editorFont)
          ? parsed.editorFont
          : DEFAULT_THEME_PREFS.editorFont,
    };
  } catch {
    return DEFAULT_THEME_PREFS;
  }
}

export function applyThemePrefs(prefs: ThemePreferences): void {
  if (typeof document === "undefined") return;
  const root = document.documentElement;
  const preset = ACCENT_PRESETS.find((p) => p.id === prefs.accent) ?? ACCENT_PRESETS[0];
  root.style.setProperty("--sb-accent", preset.accent);
  root.style.setProperty("--sb-accent-hover", preset.hover);
  root.style.setProperty("--sb-accent-soft", preset.soft);
  root.style.setProperty("--sb-accent-text", preset.text);

  const ui = clamp(prefs.uiFontSize, UI_FONT_MIN, UI_FONT_MAX, DEFAULT_THEME_PREFS.uiFontSize);
  const ed = clamp(
    prefs.editorFontSize,
    EDITOR_FONT_MIN,
    EDITOR_FONT_MAX,
    DEFAULT_THEME_PREFS.editorFontSize
  );
  root.style.setProperty("--sb-text-xs", `${Math.max(12, Math.round(ui - 3))}px`);
  root.style.setProperty("--sb-text-sm", `${Math.max(13, Math.round((ui - 1.5) * 10) / 10)}px`);
  root.style.setProperty("--sb-text-base", `${ui}px`);
  root.style.setProperty("--sb-text-md", `${Math.round((ui + 1.5) * 10) / 10}px`);
  root.style.setProperty("--sb-text-lg", `${ui + 5}px`);
  root.style.setProperty("--sb-text-xl", `${ui + 10}px`);
  root.style.setProperty("--sb-editor-font-size", `${ed}px`);

  const uiFontOpt = UI_FONT_OPTIONS.find((f) => f.id === prefs.uiFont) ?? UI_FONT_OPTIONS[1];
  root.style.setProperty("--sb-font", uiFontOpt.stack);

  const edFontOpt =
    EDITOR_FONT_OPTIONS.find((f) => f.id === prefs.editorFont) ?? EDITOR_FONT_OPTIONS[0];
  root.style.setProperty("--sb-editor-font-family", edFontOpt.stack);
}

export function saveThemePrefs(prefs: ThemePreferences): void {
  applyThemePrefs(prefs);
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(prefs));
  } catch {
    // ignore storage errors
  }
}
