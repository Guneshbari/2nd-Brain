export type AccentPresetId = "indigo" | "emerald" | "amber" | "rose" | "cyan" | "violet";
export type FontScaleId = "compact" | "comfortable" | "large";
export type UiFontId =
  | "system"
  | "inter"
  | "plus-jakarta"
  | "ibm-plex"
  | "manrope"
  | "geometric"
  | "serif"
  | "editorial"
  | "book-serif"
  | "mono"
  | "typewriter"
  | (string & {});
export type EditorFontId =
  | "sans"
  | "inter"
  | "ibm-plex"
  | "geometric"
  | "serif"
  | "editorial"
  | "book-serif"
  | "mono"
  | "fira-code"
  | "typewriter"
  | (string & {});

export interface CustomFontEntry {
  id: string;
  label: string;
  family: string;
  dataUrl: string;
}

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

export const CUSTOM_FONTS_STORAGE_KEY = "sb.customFonts.v1";
const MAX_CUSTOM_FONT_BYTES = 4 * 1024 * 1024; // 4 MB safety limit for localStorage

export const UI_FONT_OPTIONS: Array<{ id: UiFontId; label: string; stack: string }> = [
  {
    id: "system",
    label: "System UI (Default Sans)",
    stack:
      'system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", "Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji", sans-serif',
  },
  {
    id: "geometric",
    label: "Geometric Sans (Century / URW Gothic)",
    stack:
      '"Century Gothic", "URW Gothic", "Avant Garde", "Trebuchet MS", "Noto Color Emoji", sans-serif',
  },
  {
    id: "ibm-plex",
    label: "Clean Sans (IBM Plex / DejaVu)",
    stack:
      '"IBM Plex Sans", "Liberation Sans", "DejaVu Sans", system-ui, "Noto Color Emoji", sans-serif',
  },
  {
    id: "serif",
    label: "Classic Serif (Georgia / Noto Serif)",
    stack:
      '"Georgia", "Noto Serif", "DejaVu Serif", "Liberation Serif", "Apple Color Emoji", "Noto Color Emoji", serif',
  },
  {
    id: "editorial",
    label: "Editorial Serif (Palatino)",
    stack:
      '"Palatino Linotype", "Book Antiqua", Palatino, "URW Palladio L", Georgia, "Noto Color Emoji", serif',
  },
  {
    id: "book-serif",
    label: "Book Serif (Times / Nimbus Roman)",
    stack:
      '"FreeSerif", "Nimbus Roman", "Times New Roman", Times, "Noto Color Emoji", serif',
  },
  {
    id: "mono",
    label: "Monospace (JetBrains / DejaVu Mono)",
    stack:
      '"JetBrains Mono", "DejaVu Sans Mono", "Liberation Mono", ui-monospace, Menlo, Consolas, "Noto Color Emoji", monospace',
  },
  {
    id: "typewriter",
    label: "Typewriter (Courier / Nimbus Mono)",
    stack:
      '"Courier New", "FreeMono", "Nimbus Mono PS", Courier, monospace',
  },
];

export const EDITOR_FONT_OPTIONS: Array<{ id: EditorFontId; label: string; stack: string }> = [
  { id: "sans", label: "Match Interface Font", stack: "var(--sb-font)" },
  {
    id: "geometric",
    label: "Geometric Sans (Century / URW Gothic)",
    stack:
      '"Century Gothic", "URW Gothic", "Avant Garde", "Trebuchet MS", "Noto Color Emoji", sans-serif',
  },
  {
    id: "ibm-plex",
    label: "Clean Sans (IBM Plex / DejaVu)",
    stack:
      '"IBM Plex Sans", "Liberation Sans", "DejaVu Sans", system-ui, "Noto Color Emoji", sans-serif',
  },
  {
    id: "serif",
    label: "Classic Serif (Georgia / Noto Serif)",
    stack:
      '"Georgia", "Noto Serif", "DejaVu Serif", "Liberation Serif", "Apple Color Emoji", "Noto Color Emoji", serif',
  },
  {
    id: "editorial",
    label: "Editorial Serif (Palatino)",
    stack:
      '"Palatino Linotype", "Book Antiqua", Palatino, "URW Palladio L", Georgia, "Noto Color Emoji", serif',
  },
  {
    id: "book-serif",
    label: "Book Serif (Times / Nimbus Roman)",
    stack:
      '"FreeSerif", "Nimbus Roman", "Times New Roman", Times, "Noto Color Emoji", serif',
  },
  {
    id: "mono",
    label: "Monospace (JetBrains / DejaVu Mono)",
    stack:
      '"JetBrains Mono", "DejaVu Sans Mono", "Liberation Mono", ui-monospace, Menlo, Consolas, "Noto Color Emoji", monospace',
  },
  {
    id: "fira-code",
    label: "Fira Code (Coding Mono)",
    stack:
      '"Fira Code", "JetBrains Mono", "DejaVu Sans Mono", ui-monospace, Menlo, Consolas, "Noto Color Emoji", monospace',
  },
  {
    id: "typewriter",
    label: "Typewriter (Courier / Nimbus Mono)",
    stack:
      '"Courier New", "FreeMono", "Nimbus Mono PS", Courier, monospace',
  },
];

// Legacy built-in IDs kept valid so previously saved preferences don't reset.
const LEGACY_FONT_STACKS = new Map<string, string>([
  [
    "inter",
    '"Inter", "Liberation Sans", "DejaVu Sans", system-ui, "Noto Color Emoji", sans-serif',
  ],
  [
    "plus-jakarta",
    '"Plus Jakarta Sans", "Century Gothic", "URW Gothic", system-ui, "Noto Color Emoji", sans-serif',
  ],
  [
    "manrope",
    '"Manrope", "Trebuchet MS", "Liberation Sans", system-ui, "Noto Color Emoji", sans-serif',
  ],
]);

export function loadCustomFonts(): CustomFontEntry[] {
  try {
    const raw = localStorage.getItem(CUSTOM_FONTS_STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(
      (f): f is CustomFontEntry =>
        Boolean(f) &&
        typeof f.id === "string" &&
        typeof f.label === "string" &&
        typeof f.family === "string" &&
        typeof f.dataUrl === "string"
    );
  } catch {
    return [];
  }
}

export function saveCustomFonts(fonts: CustomFontEntry[]): void {
  try {
    localStorage.setItem(CUSTOM_FONTS_STORAGE_KEY, JSON.stringify(fonts));
  } catch {
    throw new Error("Storage full — remove an existing custom font or use a smaller file.");
  }
}

const loadedCustomFontIds = new Set<string>();

export async function registerCustomFont(entry: CustomFontEntry): Promise<void> {
  if (typeof document === "undefined" || typeof FontFace === "undefined") return;
  if (loadedCustomFontIds.has(entry.id)) return;
  try {
    const face = new FontFace(entry.family, `url("${entry.dataUrl}")`);
    await face.load();
    document.fonts.add(face);
    loadedCustomFontIds.add(entry.id);
  } catch {
    // Ignore malformed or unsupported font data at startup.
  }
}

export function registerAllCustomFonts(): void {
  for (const entry of loadCustomFonts()) {
    void registerCustomFont(entry);
  }
}

export async function addCustomFontFromFile(file: File): Promise<CustomFontEntry> {
  if (file.size > MAX_CUSTOM_FONT_BYTES) {
    throw new Error("Font file must be 4 MB or smaller.");
  }
  const ext = file.name.split(".").pop()?.toLowerCase() ?? "";
  if (!["ttf", "otf", "woff", "woff2"].includes(ext)) {
    throw new Error("Supported font formats: .ttf, .otf, .woff, .woff2");
  }
  const dataUrl = await new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result ?? ""));
    reader.onerror = () => reject(new Error("Failed to read font file."));
    reader.readAsDataURL(file);
  });
  const baseLabel = file.name.replace(/\.(ttf|otf|woff2?)$/i, "").trim() || "Custom Font";
  const slug = baseLabel
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  const id = `custom:${slug || "font"}-${Date.now().toString(36)}`;
  const family = `sb-custom-${slug || "font"}-${Date.now().toString(36)}`;
  const entry: CustomFontEntry = { id, label: baseLabel, family, dataUrl };
  await registerCustomFont(entry);
  const existing = loadCustomFonts();
  saveCustomFonts([...existing, entry]);
  return entry;
}

export function removeCustomFont(id: string): CustomFontEntry[] {
  const next = loadCustomFonts().filter((f) => f.id !== id);
  saveCustomFonts(next);
  loadedCustomFontIds.delete(id);
  return next;
}

export function resolveFontStack(
  fontId: string,
  kind: "ui" | "editor",
  customFonts: CustomFontEntry[] = loadCustomFonts()
): string {
  const custom = customFonts.find((f) => f.id === fontId);
  if (custom) {
    const fallback = kind === "editor" ? "var(--sb-font)" : "system-ui, sans-serif";
    return `"${custom.family}", ${fallback}`;
  }
  if (kind === "ui") {
    return (
      UI_FONT_OPTIONS.find((f) => f.id === fontId)?.stack ??
      LEGACY_FONT_STACKS.get(fontId) ??
      UI_FONT_OPTIONS[0].stack
    );
  }
  return (
    EDITOR_FONT_OPTIONS.find((f) => f.id === fontId)?.stack ??
    LEGACY_FONT_STACKS.get(fontId) ??
    EDITOR_FONT_OPTIONS[0].stack
  );
}

function isValidFontId(
  fontId: unknown,
  kind: "ui" | "editor",
  customFonts: CustomFontEntry[]
): fontId is string {
  if (typeof fontId !== "string") return false;
  if (customFonts.some((f) => f.id === fontId)) return true;
  if (LEGACY_FONT_STACKS.has(fontId)) return true;
  return kind === "ui"
    ? UI_FONT_OPTIONS.some((f) => f.id === fontId)
    : EDITOR_FONT_OPTIONS.some((f) => f.id === fontId);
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
  uiFont: "system",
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
    const customFonts = loadCustomFonts();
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
      uiFont: isValidFontId(parsed.uiFont, "ui", customFonts)
        ? parsed.uiFont
        : DEFAULT_THEME_PREFS.uiFont,
      editorFont: isValidFontId(parsed.editorFont, "editor", customFonts)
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

  registerAllCustomFonts();
  const customFonts = loadCustomFonts();
  root.style.setProperty("--sb-font", resolveFontStack(prefs.uiFont, "ui", customFonts));
  root.style.setProperty(
    "--sb-editor-font-family",
    resolveFontStack(prefs.editorFont, "editor", customFonts)
  );
}

export function saveThemePrefs(prefs: ThemePreferences): void {
  applyThemePrefs(prefs);
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(prefs));
  } catch {
    // ignore storage errors
  }
}
