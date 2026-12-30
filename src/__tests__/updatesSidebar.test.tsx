import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";

const invokeMock = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invokeMock(cmd, args),
}));

import { ActivitySidebar } from "../components/ActivitySidebar";
import { recordWorkspaceUpdate } from "../lib/workspaceUpdates";

describe("ActivitySidebar Updates tab", () => {
  beforeEach(() => {
    invokeMock.mockReset();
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

  it("shows live vault health notices, recent events, and clears events", async () => {
    const onOpenGraph = vi.fn();
    const onOpenTrash = vi.fn();
    recordWorkspaceUpdate(
      { kind: "success", title: "Note restored", detail: 'Restored "Idea.md" from Trash.' },
      "/tmp/vault"
    );

    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "list_trash_copies") {
        return Promise.resolve([{ stamp: "1700000000000", relPath: "Old.md" }]);
      }
      if (cmd === "vault_stats") {
        return Promise.resolve({
          notes: { count: 12 },
          links: 8,
          brokenLinks: 2,
          tags: 4,
          activity: { modifiedLast7d: 3, modifiedLast30d: 9 },
        });
      }
      return Promise.resolve(null);
    });

    render(
      <ActivitySidebar
        epoch={1}
        vaultPath="/tmp/vault"
        onClose={vi.fn()}
        onOpenTrash={onOpenTrash}
        onOpenGraph={onOpenGraph}
      />
    );

    fireEvent.click(screen.getByRole("tab", { name: "Updates" }));

    await waitFor(() => {
      expect(screen.getByText("2 unresolved links")).toBeTruthy();
      expect(screen.getByText("1 recovery copy in Trash")).toBeTruthy();
      expect(screen.getByText("Note restored")).toBeTruthy();
    });

    fireEvent.click(screen.getByRole("button", { name: "Inspect Graph" }));
    expect(onOpenGraph).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole("button", { name: "Open Trash" }));
    expect(onOpenTrash).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole("button", { name: "Clear" }));
    await waitFor(() => {
      expect(screen.queryByText("Note restored")).toBeNull();
    });
  });
});
