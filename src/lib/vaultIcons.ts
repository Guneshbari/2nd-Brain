import {
  BookOpen,
  Bot,
  Brain,
  Code2,
  Compass,
  FileText,
  Flame,
  Folder,
  Globe,
  KeyRound,
  Layers,
  Rocket,
  Sparkles,
  Zap,
  type LucideIcon,
} from "lucide-react";

export interface VaultIconConfig {
  icon: string;
  color: string;
  image?: string;
}

export const VAULT_ICON_STORAGE_PREFIX = "sb.vaultIcon.";

export const VAULT_ICON_OPTIONS: Array<{ id: string; Icon: LucideIcon; label: string }> = [
  { id: "book", Icon: BookOpen, label: "Book" },
  { id: "brain", Icon: Brain, label: "Brain" },
  { id: "folder", Icon: Folder, label: "Folder" },
  { id: "file", Icon: FileText, label: "Document" },
  { id: "key", Icon: KeyRound, label: "Key" },
  { id: "layers", Icon: Layers, label: "Layers" },
  { id: "sparkles", Icon: Sparkles, label: "Sparkles" },
  { id: "rocket", Icon: Rocket, label: "Rocket" },
  { id: "compass", Icon: Compass, label: "Compass" },
  { id: "code", Icon: Code2, label: "Code" },
  { id: "flame", Icon: Flame, label: "Flame" },
  { id: "zap", Icon: Zap, label: "Zap" },
  { id: "globe", Icon: Globe, label: "Globe" },
  { id: "bot", Icon: Bot, label: "Bot" },
];

export const VAULT_COLORS = [
  "#5260e6",
  "#059669",
  "#d97706",
  "#db2777",
  "#0891b2",
  "#7c3aed",
  "#3d4350",
];

const ICON_MAP = new Map<string, LucideIcon>(VAULT_ICON_OPTIONS.map((opt) => [opt.id, opt.Icon]));

export function getVaultIconById(id?: string | null): LucideIcon {
  if (id && ICON_MAP.has(id)) return ICON_MAP.get(id)!;
  return BookOpen;
}

export function readStoredVaultIcon(path: string): VaultIconConfig | null {
  try {
    const raw = localStorage.getItem(`${VAULT_ICON_STORAGE_PREFIX}${path}`);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as Partial<VaultIconConfig>;
    if (!parsed || typeof parsed !== "object") return null;
    return {
      icon: typeof parsed.icon === "string" && ICON_MAP.has(parsed.icon) ? parsed.icon : "book",
      color:
        typeof parsed.color === "string" && parsed.color.trim().length > 0
          ? parsed.color
          : VAULT_COLORS[0],
      ...(typeof parsed.image === "string" ? { image: parsed.image } : {}),
    };
  } catch {
    return null;
  }
}

export function saveStoredVaultIcon(path: string, cfg: VaultIconConfig | null): void {
  try {
    if (cfg) {
      localStorage.setItem(`${VAULT_ICON_STORAGE_PREFIX}${path}`, JSON.stringify(cfg));
    } else {
      localStorage.removeItem(`${VAULT_ICON_STORAGE_PREFIX}${path}`);
    }
  } catch {
    // ignore storage errors
  }
}

export function collectUsedVaultIcons(excludePath?: string): VaultIconConfig[] {
  const used: VaultIconConfig[] = [];
  try {
    for (let i = 0; i < localStorage.length; i++) {
      const key = localStorage.key(i);
      if (!key || !key.startsWith(VAULT_ICON_STORAGE_PREFIX)) continue;
      const path = key.slice(VAULT_ICON_STORAGE_PREFIX.length);
      if (excludePath && path === excludePath) continue;
      const cfg = readStoredVaultIcon(path);
      if (cfg) used.push(cfg);
    }
  } catch {
    // ignore storage errors
  }
  return used;
}

function hashSeed(seed: string): number {
  let hash = 2166136261;
  for (let i = 0; i < seed.length; i++) {
    hash ^= seed.charCodeAt(i);
    hash = Math.imul(hash, 16777619);
  }
  return hash >>> 0;
}

/**
 * Picks a unique (icon, color) pair not present in `used`.
 * First prefers an icon shape that has not been used at all (and a color not used at all
 * if available), so the first 14 vaults are visually distinct in both shape and color.
 * Once all 14 shapes are used, selects an unused (icon, color) combination.
 */
export function pickUniqueVaultIcon(
  used: VaultIconConfig[],
  seed = ""
): VaultIconConfig {
  const iconCount = VAULT_ICON_OPTIONS.length;
  const colorCount = VAULT_COLORS.length;
  const usedPairs = new Set(used.map((u) => `${u.icon}|${u.color}`));
  const usedIcons = new Set(used.map((u) => u.icon));
  const usedColors = new Set(used.map((u) => u.color));

  const startHash = seed ? hashSeed(seed) : used.length;
  const iconStart = startHash % iconCount;
  const colorStart = (Math.floor(startHash / iconCount) + used.length) % colorCount;

  // Pass 1: completely unused icon AND completely unused color
  for (let i = 0; i < iconCount; i++) {
    const icon = VAULT_ICON_OPTIONS[(iconStart + i) % iconCount].id;
    if (usedIcons.has(icon)) continue;
    for (let c = 0; c < colorCount; c++) {
      const color = VAULT_COLORS[(colorStart + c) % colorCount];
      if (!usedColors.has(color)) {
        return { icon, color };
      }
    }
  }

  // Pass 2: completely unused icon with next color offset
  for (let i = 0; i < iconCount; i++) {
    const icon = VAULT_ICON_OPTIONS[(iconStart + i) % iconCount].id;
    if (usedIcons.has(icon)) continue;
    const color = VAULT_COLORS[(colorStart + i) % colorCount];
    return { icon, color };
  }

  // Pass 3: any unused (icon, color) pair across all 98 combinations
  for (let c = 0; c < colorCount; c++) {
    const color = VAULT_COLORS[(colorStart + c) % colorCount];
    for (let i = 0; i < iconCount; i++) {
      const icon = VAULT_ICON_OPTIONS[(iconStart + i) % iconCount].id;
      if (!usedPairs.has(`${icon}|${color}`)) {
        return { icon, color };
      }
    }
  }

  // Deterministic fallback if all 98 combinations are occupied
  const idx = used.length % (iconCount * colorCount);
  return {
    icon: VAULT_ICON_OPTIONS[(iconStart + idx) % iconCount].id,
    color: VAULT_COLORS[(colorStart + Math.floor(idx / iconCount)) % colorCount],
  };
}

/**
 * Ensures `path` has a stored VaultIconConfig. If missing, assigns and persists a unique one
 * avoiding collisions with icons already stored for other vaults.
 */
export function ensureVaultIcon(path: string, otherVaultPaths: string[] = []): VaultIconConfig {
  const existing = readStoredVaultIcon(path);
  if (existing) return existing;

  const used = collectUsedVaultIcons(path);
  for (const otherPath of otherVaultPaths) {
    if (otherPath === path) continue;
    const cfg = readStoredVaultIcon(otherPath);
    if (cfg && !used.some((u) => u.icon === cfg.icon && u.color === cfg.color)) {
      used.push(cfg);
    }
  }

  const next = pickUniqueVaultIcon(used, path);
  saveStoredVaultIcon(path, next);
  return next;
}
