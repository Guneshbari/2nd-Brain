export type AccentPresetId = "indigo" | "emerald" | "amber" | "rose" | "cyan" | "violet";
export type FontScaleId = "compact" | "comfortable" | "large";
export type EditorFontId = "sans" | "serif" | "mono";

export interface ThemePreferences {
  accent: AccentPresetId;
  fontScale: FontScaleId;
  editorFont: EditorFontId;
}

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
    accent: "#059669",
    hover: "#10b981",
    soft: "rgba(5, 150, 105, 0.18)",
    text: "#6ee7b7",
  },
  {
    id: "amber",
    label: "Amber",
    accent: "#d97706",
    hover: "#f59e0b",
    soft: "rgba(217, 119, 6, 0.18)",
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
    accent: "#0891b2",
    hover: "#06b6d4",
    soft: "rgba(8, 145, 178, 0.18)",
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
  editorFont: "sans",
};

const STORAGE_KEY = "sb.themePrefs.v1";

export function loadThemePrefs(): ThemePreferences {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return DEFAULT_THEME_PREFS;
    const parsed = JSON.parse(raw) as Partial<ThemePreferences>;
    return {
      accent:
        parsed.accent && ACCENT_PRESETS.some((p) => p.id === parsed.accent)
          ? parsed.accent
          : DEFAULT_THEME_PREFS.accent,
      fontScale:
        parsed.fontScale === "compact" ||
        parsed.fontScale === "comfortable" ||
        parsed.fontScale === "large"
          ? parsed.fontScale
          : DEFAULT_THEME_PREFS.fontScale,
      editorFont:
        parsed.editorFont === "sans" ||
        parsed.editorFont === "serif" ||
        parsed.editorFont === "mono"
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

  const scale =
    prefs.fontScale === "compact"
      ? { base: "14px", editor: "15.5px" }
      : prefs.fontScale === "large"
        ? { base: "16.5px", editor: "18.5px" }
        : { base: "15px", editor: "17px" };
  root.style.setProperty("--sb-text-base", scale.base);
  root.style.setProperty("--sb-editor-font-size", scale.editor);

  const editorFont =
    prefs.editorFont === "serif"
      ? '"Georgia", "Iowan Old Style", "Times New Roman", "Noto Color Emoji", serif'
      : prefs.editorFont === "mono"
        ? 'var(--sb-font-mono)'
        : 'var(--sb-font)';
  root.style.setProperty("--sb-editor-font-family", editorFont);
}

export function saveThemePrefs(prefs: ThemePreferences): void {
  applyThemePrefs(prefs);
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(prefs));
  } catch {
    // ignore storage errors
  }
}
