import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";

const refreshTree = vi.fn().mockResolvedValue(undefined);
const invokeMock = vi.fn();

const mockState = {
  showVaultSettings: true,
  vaultSettingsTab: "trash",
  setShowVaultSettings: vi.fn(),
  vault: { name: "Test", path: "/tmp/test", epoch: 7 },
  recentVaults: [],
  openVaultByPath: vi.fn(),
  pickAndOpenVault: vi.fn(),
  removeRecentVault: vi.fn(),
  refreshTree,
  vaultIcon: null,
  setVaultIcon: vi.fn(),
  setActiveView: vi.fn(),
};

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invokeMock(cmd, args),
}));

vi.mock("../state/appStore", () => ({
  useAppState: () => mockState,
}));

import { ActivitySidebar } from "../components/ActivitySidebar";
import { VaultSettingsDialog } from "../components/Dialogs";

describe("Trash recovery UI", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    refreshTree.mockClear();
  });

  it("restores a deleted note from Settings -> Trash and refreshes the tree", async () => {
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "list_trash_copies") {
        return Promise.resolve([{ stamp: "1700000000000", relPath: "Projects/Idea.md" }]);
      }
      if (cmd === "restore_trash_copy") {
        return Promise.resolve("Projects/Idea.md");
      }
      return Promise.resolve(null);
    });

    render(<VaultSettingsDialog />);

    await waitFor(() => {
      expect(screen.getByText("Projects/Idea.md")).toBeTruthy();
    });

    fireEvent.click(screen.getByRole("button", { name: /Restore/i }));

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("restore_trash_copy", {
        stamp: "1700000000000",
        relPath: "Projects/Idea.md",
        expectedEpoch: 7,
      });
    });

    await waitFor(() => {
      expect(refreshTree).toHaveBeenCalledTimes(1);
      expect(screen.getByText('Restored to "Projects/Idea.md".')).toBeTruthy();
      expect(screen.getByText("Trash is empty.")).toBeTruthy();
    });
  });

  it("restores a recovery copy directly from ActivitySidebar", async () => {
    const onRestored = vi.fn().mockResolvedValue(undefined);
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "list_trash_copies") {
        return Promise.resolve([{ stamp: "1700000000001", relPath: "Notes/Draft.md" }]);
      }
      if (cmd === "restore_trash_copy") {
        return Promise.resolve("Notes/Draft (restored).md");
      }
      return Promise.resolve(null);
    });

    render(<ActivitySidebar epoch={7} onClose={vi.fn()} onOpenTrash={vi.fn()} onRestored={onRestored} />);

    await waitFor(() => {
      expect(screen.getByText("Notes/Draft.md")).toBeTruthy();
    });

    fireEvent.click(screen.getByRole("button", { name: "Restore Notes/Draft.md" }));

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("restore_trash_copy", {
        stamp: "1700000000001",
        relPath: "Notes/Draft.md",
        expectedEpoch: 7,
      });
    });

    await waitFor(() => {
      expect(onRestored).toHaveBeenCalledTimes(1);
      expect(screen.getByText("No activity yet.")).toBeTruthy();
    });
  });
});
