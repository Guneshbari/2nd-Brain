import { beforeEach, describe, expect, it } from "vitest";
import {
  applyThemePrefs,
  DEFAULT_THEME_PREFS,
  EDITOR_FONT_MAX,
  EDITOR_FONT_MIN,
  loadThemePrefs,
  UI_FONT_MAX,
  UI_FONT_MIN,
} from "../lib/themePrefs";

describe("themePrefs", () => {
  beforeEach(() => {
    const store = new Map<string, string>();
    Object.defineProperty(globalThis, "localStorage", {
      configurable: true,
      value: {
        getItem: (k: string) => store.get(k) ?? null,
        setItem: (k: string, v: string) => store.set(k, v),
        removeItem: (k: string) => store.delete(k),
      },
    });
  });

  it("migrates legacy fontScale to pixel sizes", () => {
    localStorage.setItem("sb.themePrefs.v1", JSON.stringify({ fontScale: "large" }));
    const prefs = loadThemePrefs();
    expect(prefs.uiFontSize).toBe(18);
    expect(prefs.editorFontSize).toBe(19);
    expect(prefs.uiFont).toBe(DEFAULT_THEME_PREFS.uiFont);
  });

  it("clamps out-of-range pixel sizes and ignores unknown fonts", () => {
    localStorage.setItem(
      "sb.themePrefs.v1",
      JSON.stringify({
        uiFontSize: 99,
        editorFontSize: 4,
        uiFont: "nonexistent",
        editorFont: "fira-code",
      })
    );
    const prefs = loadThemePrefs();
    expect(prefs.uiFontSize).toBe(UI_FONT_MAX);
    expect(prefs.editorFontSize).toBe(EDITOR_FONT_MIN);
    expect(prefs.uiFont).toBe(DEFAULT_THEME_PREFS.uiFont);
    expect(prefs.editorFont).toBe("fira-code");
  });

  it("applies pixel font sizes and font stacks as CSS variables", () => {
    applyThemePrefs({
      accent: "emerald",
      fontScale: "comfortable",
      uiFontSize: 19,
      editorFontSize: EDITOR_FONT_MAX,
      uiFont: "ibm-plex",
      editorFont: "editorial",
    });
    const style = document.documentElement.style;
    expect(style.getPropertyValue("--sb-text-base")).toBe("19px");
    expect(style.getPropertyValue("--sb-editor-font-size")).toBe(`${EDITOR_FONT_MAX}px`);
    expect(style.getPropertyValue("--sb-font")).toContain("IBM Plex Sans");
    expect(style.getPropertyValue("--sb-editor-font-family")).toContain("Palatino");
    expect(UI_FONT_MIN).toBe(13);
  });
});
