import { beforeEach, describe, expect, it } from "vitest";
import {
  ensureVaultIcon,
  pickUniqueVaultIcon,
  readStoredVaultIcon,
  VAULT_COLORS,
  VAULT_ICON_OPTIONS,
  type VaultIconConfig,
} from "../lib/vaultIcons";

describe("vaultIcons", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it("assigns distinct icon shapes for the first 14 vaults", () => {
    const used: VaultIconConfig[] = [];
    for (let i = 0; i < VAULT_ICON_OPTIONS.length; i++) {
      const next = pickUniqueVaultIcon(used, `/vaults/vault-${i}`);
      expect(used.some((u) => u.icon === next.icon)).toBe(false);
      used.push(next);
    }
    expect(new Set(used.map((u) => u.icon)).size).toBe(VAULT_ICON_OPTIONS.length);
  });

  it("avoids collisions across all 98 (icon, color) combinations", () => {
    const total = VAULT_ICON_OPTIONS.length * VAULT_COLORS.length;
    const used: VaultIconConfig[] = [];
    const seenPairs = new Set<string>();
    for (let i = 0; i < total; i++) {
      const next = pickUniqueVaultIcon(used, `/vaults/project-${i}`);
      const pair = `${next.icon}|${next.color}`;
      expect(seenPairs.has(pair)).toBe(false);
      seenPairs.add(pair);
      used.push(next);
    }
    expect(seenPairs.size).toBe(total);
  });

  it("falls back cleanly when all 98 combinations are occupied", () => {
    const used: VaultIconConfig[] = [];
    for (const opt of VAULT_ICON_OPTIONS) {
      for (const color of VAULT_COLORS) {
        used.push({ icon: opt.id, color });
      }
    }
    const next = pickUniqueVaultIcon(used, "/vaults/overflow");
    expect(VAULT_ICON_OPTIONS.some((o) => o.id === next.icon)).toBe(true);
    expect(VAULT_COLORS.includes(next.color)).toBe(true);
  });

  it("persists unique icons per vault path via ensureVaultIcon", () => {
    const a = ensureVaultIcon("/home/u/vaults/Alpha");
    const b = ensureVaultIcon("/home/u/vaults/Beta", ["/home/u/vaults/Alpha"]);
    const c = ensureVaultIcon("/home/u/vaults/Gamma", [
      "/home/u/vaults/Alpha",
      "/home/u/vaults/Beta",
    ]);

    expect(`${a.icon}|${a.color}`).not.toBe(`${b.icon}|${b.color}`);
    expect(`${b.icon}|${b.color}`).not.toBe(`${c.icon}|${c.color}`);
    expect(`${a.icon}|${a.color}`).not.toBe(`${c.icon}|${c.color}`);

    // Re-reading returns the exact same persisted icon
    expect(ensureVaultIcon("/home/u/vaults/Alpha")).toEqual(a);
    expect(readStoredVaultIcon("/home/u/vaults/Beta")).toEqual(b);
  });
});
