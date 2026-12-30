import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";

const refreshTree = vi.fn().mockResolvedValue(undefined);
const invokeMock = vi.fn();

const mockState = {
  vault: { name: "Test", path: "/tmp/test", epoch: 3 },
  tree: [],
  selectFile: vi.fn(),
  createNoteInVault: vi.fn(),
  refreshTree,
  setActiveView: vi.fn(),
  setShowVaultSettings: vi.fn(),
};

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invokeMock(cmd, args),
}));

vi.mock("../state/appStore", () => ({
  useAppState: () => mockState,
}));

import { BuiltInDashboardView } from "../components/BuiltInDashboards";

describe("BuiltInDashboardView", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    refreshTree.mockClear();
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

  it("renders sample visualizations on an empty vault and seeds linked sample data", async () => {
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "vault_stats") {
        return Promise.resolve({
          notes: { count: 0, bytes: 0 },
          links: 0,
          brokenLinks: 0,
          tags: 0,
          attachments: { count: 0, bytes: 0 },
          activity: { modifiedLast7d: 0, modifiedLast30d: 0, weeks: Array(12).fill(0), days: [] },
        });
      }
      if (cmd === "list_tags") return Promise.resolve([]);
      if (cmd === "ensure_folder") return Promise.resolve(null);
      if (cmd === "write_note_if_missing") return Promise.resolve(true);
      if (cmd === "flush_deferred_links") return Promise.resolve(null);
      return Promise.resolve(null);
    });

    render(<BuiltInDashboardView />);

    await waitFor(() => {
      expect(screen.getByRole("img", { name: "Weekly vault activity chart" })).toBeTruthy();
      expect(screen.getByRole("img", { name: "Knowledge composition donut chart" })).toBeTruthy();
      expect(screen.getByText("Sample preview")).toBeTruthy();
    });

    fireEvent.click(screen.getByRole("button", { name: /Generate sample data/i }));

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("ensure_folder", {
        path: "Sample Data",
        expectedEpoch: 3,
      });
      expect(invokeMock).toHaveBeenCalledWith(
        "write_note_if_missing",
        expect.objectContaining({ path: "Sample Data/Dashboard Overview.md", expectedEpoch: 3 })
      );
      expect(refreshTree).toHaveBeenCalledTimes(1);
      expect(screen.getByText(/Added 6 linked sample notes/i)).toBeTruthy();
    });
  });
});
