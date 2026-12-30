export type WorkspaceUpdateKind = "info" | "success" | "warning";

export interface WorkspaceUpdateEntry {
  id: string;
  title: string;
  detail: string;
  kind: WorkspaceUpdateKind;
  timestamp: number;
}

export const WORKSPACE_UPDATE_EVENT = "sb-workspace-update";
const MAX_ENTRIES = 40;

function storageKey(vaultKey?: string | null): string {
  return `sb.updates.${vaultKey || "default"}`;
}

export function loadWorkspaceUpdates(vaultKey?: string | null): WorkspaceUpdateEntry[] {
  try {
    const raw = localStorage.getItem(storageKey(vaultKey));
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? (parsed as WorkspaceUpdateEntry[]) : [];
  } catch {
    return [];
  }
}

export function recordWorkspaceUpdate(
  entry: Omit<WorkspaceUpdateEntry, "id" | "timestamp">,
  vaultKey?: string | null
): void {
  const nextEntry: WorkspaceUpdateEntry = {
    ...entry,
    id: `${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
    timestamp: Date.now(),
  };
  try {
    const prev = loadWorkspaceUpdates(vaultKey);
    const updated = [nextEntry, ...prev].slice(0, MAX_ENTRIES);
    localStorage.setItem(storageKey(vaultKey), JSON.stringify(updated));
  } catch {
    // ignore storage errors
  }
  if (typeof window !== "undefined") {
    window.dispatchEvent(new CustomEvent(WORKSPACE_UPDATE_EVENT, { detail: nextEntry }));
  }
}

export function clearWorkspaceUpdates(vaultKey?: string | null): void {
  try {
    localStorage.removeItem(storageKey(vaultKey));
  } catch {
    // ignore storage errors
  }
  if (typeof window !== "undefined") {
    window.dispatchEvent(new CustomEvent(WORKSPACE_UPDATE_EVENT, { detail: null }));
  }
}

export function formatUpdateTime(timestamp: number): string {
  const diffSec = Math.max(0, Math.floor((Date.now() - timestamp) / 1000));
  if (diffSec < 60) return "Just now";
  if (diffSec < 3600) return `${Math.floor(diffSec / 60)}m ago`;
  if (diffSec < 86400) return `${Math.floor(diffSec / 3600)}h ago`;
  return new Date(timestamp).toLocaleDateString();
}
