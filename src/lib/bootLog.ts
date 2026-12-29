import { invoke } from "@tauri-apps/api/core";

const ORIGIN = typeof performance !== "undefined" ? performance.timeOrigin : Date.now();

function elapsedMs(): number {
  return Math.round(typeof performance !== "undefined" ? performance.now() : 0);
}

/**
 * Logs structured `[boot]` milestones through `tauri-plugin-log` when running inside
 * Tauri, and falls back gracefully to `console.info` in browser/test environments.
 */
export function logBoot(stage: string, detail?: string): void {
  const suffix = detail ? ` ${detail}` : "";
  const message = `[boot] ${stage} +${elapsedMs()}ms${suffix}`;
  if (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window) {
    void invoke("plugin:log|log", {
      level: 3, // INFO
      message,
      file: undefined,
      line: undefined,
      keyValues: undefined,
    }).catch(() => {});
  } else {
    console.info(message);
  }
}

export function logBootStart(): void {
  logBoot("webview-start", `(timeOrigin ${Math.round(ORIGIN)})`);
}
