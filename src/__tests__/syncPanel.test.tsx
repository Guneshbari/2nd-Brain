import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";

const mockState = {
  vault: { path: "/tmp/test-vault", name: "Test Vault", epoch: 1 },
};

vi.mock("../state/appStore", () => ({
  useAppState: () => mockState,
}));

const mockIpc = vi.hoisted(() => ({
  syncGetStatus: vi.fn(),
  syncGetChanges: vi.fn(),
  syncListConflicts: vi.fn(),
  syncResolveConflict: vi.fn(),
}));

vi.mock("../api/ipc", () => ({
  ipc: mockIpc,
}));

import { SyncPanel } from "../components/SyncPanel";

beforeEach(() => {
  vi.clearAllMocks();
  mockIpc.syncGetStatus.mockResolvedValue({
    syncVersion: 1,
    vaultId: "vlt_123",
    highWatermark: 4,
    latestSeq: 4,
    accessibleChanges: 2,
    unresolvedConflicts: 1,
    agentContributions: [
      {
        actor: "mcp-http:claude",
        transport: "mcp",
        agentId: "claude",
        changeCount: 1,
        lastTsMs: 1_700_000_002_000,
        lastSeq: 4,
      },
    ],
    modelExecution: false,
  });
  mockIpc.syncGetChanges.mockResolvedValue({
    syncVersion: 1,
    vaultId: "vlt_123",
    nextCursor: "v1:vlt_123:4",
    hasMore: false,
    returnedCount: 2,
    highWatermark: 4,
    truncated: false,
    omittedCount: 0,
    changes: [
      {
        seq: 4,
        changeId: "chg_4",
        entityType: "note",
        entityId: "n1",
        operation: "update",
        relPath: "Projects/alpha/README.md",
        projectId: "p1",
        prevRev: "sha-old",
        newRev: "sha-new",
        actor: "mcp-http:claude",
        transport: "mcp",
        agentId: "claude",
        sessionId: "sess-1",
        tsMs: 1_700_000_002_000,
        sourceRef: null,
        summary: "Updated alpha README",
      },
      {
        seq: 3,
        changeId: "chg_3",
        entityType: "task",
        entityId: "t1",
        operation: "status_change",
        relPath: "Projects/alpha",
        projectId: "p1",
        prevRev: "v1",
        newRev: "v2",
        actor: "cli:codex",
        transport: "cli",
        agentId: "codex",
        sessionId: "sess-2",
        tsMs: 1_700_000_001_000,
        sourceRef: null,
        summary: "Task status -> done",
      },
    ],
  });
  mockIpc.syncListConflicts.mockResolvedValue([
    {
      conflictId: "cnf_1",
      entityType: "note",
      entityId: "Projects/alpha/README.md",
      relPath: "Projects/alpha/README.md",
      projectId: "p1",
      agentId: "codex",
      sessionId: "sess-2",
      transport: "cli",
      expectedRev: "sha-old",
      actualRev: "sha-new",
      category: "stale_note_revision",
      detectedMs: 1_700_000_003_000,
      status: "unresolved",
      resolvedBy: null,
      resolvedMs: null,
      resolutionStrategy: null,
      relatedChangeSeq: 4,
      detail: null,
    },
  ]);
  mockIpc.syncResolveConflict.mockResolvedValue({ status: "resolved" });
});

describe("SyncPanel", () => {
  it("renders high-watermark, filters ledger by transport, and resolves conflicts with confirmation", async () => {
    render(<SyncPanel />);

    expect(await screen.findByText("Synchronization & Conflict Center")).toBeTruthy();
    expect(await screen.findByText("Updated alpha README")).toBeTruthy();
    expect(screen.getByText("Task status -> done")).toBeTruthy();
    expect(screen.getByText("stale_note_revision")).toBeTruthy();

    // Filter changes by transport
    fireEvent.click(screen.getByRole("button", { name: /^cli$/i }));
    expect(screen.getByText("Task status -> done")).toBeTruthy();
    expect(screen.queryByText("Updated alpha README")).toBeNull();

    // Two-step conflict resolution confirmation
    fireEvent.click(screen.getByRole("button", { name: /Accept canonical/i }));
    fireEvent.click(screen.getByRole("button", { name: /Confirm accept_canonical/i }));
    await waitFor(() => {
      expect(mockIpc.syncResolveConflict).toHaveBeenCalledWith(
        "cnf_1",
        "accept_canonical",
        "sha-new",
        1
      );
    });
  });

  it("surfaces load errors cleanly", async () => {
    mockIpc.syncGetStatus.mockRejectedValueOnce(new Error("sqlite busy"));
    render(<SyncPanel />);
    expect(
      await screen.findByText(/Failed to load synchronization state: Error: sqlite busy/i)
    ).toBeTruthy();
  });
});
