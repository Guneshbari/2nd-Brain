import { describe, expect, it, vi, beforeEach } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";

const mockRefreshTree = vi.fn().mockResolvedValue(undefined);
const mockSelectFile = vi.fn().mockResolvedValue(undefined);
const mockState = {
  vault: { path: "/tmp/test-vault", name: "Test Vault", epoch: 1 },
  refreshTree: mockRefreshTree,
  selectFile: mockSelectFile,
};

vi.mock("../state/appStore", () => ({
  useAppState: () => mockState,
}));

vi.mock("../lib/workspaceUpdates", () => ({
  recordWorkspaceUpdate: vi.fn(),
}));

const mockIpc = vi.hoisted(() => ({
  setupGetState: vi.fn(),
  setupSaveState: vi.fn(),
  setupPreviewPlan: vi.fn(),
  setupApplyPlan: vi.fn(),
  optimizerRunAudit: vi.fn(),
  optimizerListRuns: vi.fn(),
  optimizerApplyFix: vi.fn(),
  optimizerExportHtml: vi.fn(),
  operatorList: vi.fn(),
  operatorCreate: vi.fn(),
  operatorSetEnabled: vi.fn(),
  operatorDelete: vi.fn(),
  operatorRunNow: vi.fn(),
  operatorListRuns: vi.fn(),
}));

vi.mock("../api/ipc", () => ({
  ipc: mockIpc,
}));

import { SetupWizardModal } from "../components/SetupWizardModal";
import { OptimizerView } from "../components/OptimizerView";
import { OperatorsView } from "../components/OperatorsView";

beforeEach(() => {
  vi.clearAllMocks();
});

describe("SetupWizardModal", () => {
  it("loads state, previews plan, and applies workspace setup", async () => {
    const baseState = {
      osMode: "professional" as const,
      profile: "professional",
      step: 0,
      completed: false,
      updatedMs: 0,
      answers: {
        name: "Alex",
        role: "Founder",
        location: "",
        pov: "",
        products: "",
        promise: "",
        customer: "",
        voice: "",
        positioning: "",
        priorities: "",
        projects: "",
        people: "",
        stack: "",
        drains: "",
        company: "",
        market: "",
        departments: "",
        stakeholders: "",
      },
      customFolders: [],
    };
    mockIpc.setupGetState.mockResolvedValue(baseState);
    mockIpc.setupSaveState.mockResolvedValue(baseState);
    mockIpc.setupPreviewPlan.mockResolvedValue({
      osMode: "professional",
      folders: ["Projects", "People", "Daily"],
      files: [
        {
          relPath: "AGENTS.md",
          content: "# Workspace Guide\n\nOwner: Alex",
          exists: false,
          action: "create",
        },
        {
          relPath: "Context/Profile.md",
          content: "# Profile\n\nFounder",
          exists: true,
          action: "skip",
        },
      ],
      conflicts: 1,
    });
    mockIpc.setupApplyPlan.mockResolvedValue({
      createdFolders: ["Projects", "People", "Daily"],
      createdFiles: ["AGENTS.md"],
      updatedFiles: [],
      skippedFiles: ["Context/Profile.md"],
    });

    render(<SetupWizardModal open={true} onClose={vi.fn()} />);

    expect(await screen.findByText("Choose your workspace mode")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /5\. Preview & Apply/i }));

    expect(await screen.findByText("AGENTS.md")).toBeTruthy();
    expect(screen.getByText(/1 existing conflicts detected/i)).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /Apply setup/i }));

    await waitFor(() => {
      expect(mockIpc.setupApplyPlan).toHaveBeenCalledTimes(1);
    });
    expect(await screen.findByText(/Workspace initialized!/i)).toBeTruthy();
    expect(mockRefreshTree).toHaveBeenCalledTimes(1);
  });

  it("shows interrupted-setup recovery banner and lets the user reset", async () => {
    mockIpc.setupGetState.mockResolvedValue({
      osMode: "business" as const,
      profile: "business",
      step: 2,
      completed: false,
      updatedMs: 1700000000000,
      answers: {
        name: "Sam",
        role: "CTO",
        location: "",
        pov: "",
        products: "",
        promise: "",
        customer: "",
        voice: "",
        positioning: "",
        priorities: "",
        projects: "",
        people: "",
        stack: "",
        drains: "",
        company: "Acme",
        market: "",
        departments: "",
        stakeholders: "",
      },
      customFolders: [],
    });
    mockIpc.setupSaveState.mockResolvedValue({});
    render(<SetupWizardModal open={true} onClose={vi.fn()} />);
    expect(await screen.findByText(/Resumed interrupted setup at step 3/i)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /Start over/i }));
    await waitFor(() => expect(mockIpc.setupSaveState).toHaveBeenCalled());
  });
});

describe("OptimizerView", () => {
  it("runs a 10-framework audit and applies a safe deterministic fix", async () => {
    const auditReport = {
      run: {
        id: "run-1",
        tsMs: 1700000000000,
        scope: "vault",
        totalFiles: 12,
        totalBytes: 4096,
        failCount: 1,
        warnCount: 0,
        infoCount: 0,
        score: 88,
      },
      frameworks: [
        { code: "F1", name: "Anthropic CLAUDE.md", fail: 0, warn: 0, info: 0 },
        { code: "F2", name: "Karpathy LLM Wiki", fail: 0, warn: 0, info: 0 },
        { code: "F3", name: "Caveman Compression", fail: 0, warn: 0, info: 0 },
        { code: "F4", name: "Chroma Context Rot", fail: 0, warn: 0, info: 0 },
        { code: "F5", name: "Anthropic Memory", fail: 0, warn: 0, info: 0 },
        { code: "F6", name: "Progressive Disclosure", fail: 0, warn: 0, info: 0 },
        { code: "G7", name: "General Hygiene", fail: 1, warn: 0, info: 0 },
        { code: "F8", name: "Reflection", fail: 0, warn: 0, info: 0 },
        { code: "F9", name: "Architecture & Discoverability", fail: 0, warn: 0, info: 0 },
        { code: "F10", name: "Claude 5 Rule Rewriting", fail: 0, warn: 0, info: 0 },
      ],
      findings: [
        {
          id: "finding-1",
          framework: "G7",
          frameworkName: "General Hygiene",
          severity: "fail" as const,
          relPath: "Notes/dup.md",
          line: 1,
          title: "Trailing whitespace cleanup",
          evidence: "Found trailing spaces",
          proposedFix: "Trim trailing spaces",
          deterministic: true,
          canAutoApply: true,
          expectedSha256: "abc123",
          proposedContent: "# Cleaned\n",
        },
      ],
    };

    mockIpc.optimizerListRuns.mockResolvedValue([]);
    mockIpc.optimizerRunAudit.mockResolvedValue(auditReport);
    mockIpc.optimizerApplyFix.mockResolvedValue(true);

    render(<OptimizerView />);

    fireEvent.click(screen.getByRole("button", { name: /Run 10-framework audit/i }));

    expect(await screen.findByText("88/100")).toBeTruthy();
    expect(screen.getByText(/G7 · General Hygiene/i)).toBeTruthy();
    expect(screen.getByText("Trailing whitespace cleanup")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /Approve & apply fix/i }));
    fireEvent.click(screen.getByRole("button", { name: /Confirm & apply/i }));

    await waitFor(() => {
      expect(mockIpc.optimizerApplyFix).toHaveBeenCalledWith(
        "Notes/dup.md",
        "abc123",
        "# Cleaned\n",
        "G7",
        "Trailing whitespace cleanup",
        1
      );
    });
  });

  it("shows empty state, history delta, and surfaces history load errors", async () => {
    mockIpc.optimizerListRuns.mockResolvedValueOnce([
      {
        id: "r2",
        tsMs: 1700000100000,
        scope: "vault",
        totalFiles: 10,
        totalBytes: 2048,
        failCount: 0,
        warnCount: 1,
        infoCount: 0,
        score: 94,
      },
      {
        id: "r1",
        tsMs: 1700000000000,
        scope: "vault",
        totalFiles: 10,
        totalBytes: 2048,
        failCount: 2,
        warnCount: 1,
        infoCount: 0,
        score: 78,
      },
    ]);
    const { unmount } = render(<OptimizerView />);
    expect(await screen.findByText(/No audit report loaded yet/i)).toBeTruthy();
    expect(await screen.findByText(/Latest vs Previous Audit Delta/i)).toBeTruthy();
    expect(screen.getByText(/Score \+16/i)).toBeTruthy();
    unmount();

    mockIpc.optimizerListRuns.mockRejectedValueOnce(new Error("db busy"));
    render(<OptimizerView />);
    expect(await screen.findByText(/Failed to load audit history: Error: db busy/i)).toBeTruthy();
  });
});

describe("OperatorsView", () => {
  it("creates, runs, pauses, previews prompt, and deletes an operator", async () => {
    const createdOp = {
      id: "op-1",
      name: "Daily Knowledge Briefing",
      workflow: "daily_briefing",
      objective: "Summarize recent notes and open tasks.",
      instructions: "",
      prompt: "You are the Daily Knowledge Briefing operator.",
      cadence: "daily",
      enabled: true,
      permissionMode: "read_only",
      allowedFolders: [],
      maxReads: 50,
      maxWrites: 0,
      outputFolder: "Daily",
      nextRunMs: null,
      lastRunMs: null,
      lastStatus: null,
    };

    mockIpc.operatorList.mockResolvedValueOnce([]).mockResolvedValue([createdOp]);
    mockIpc.operatorListRuns.mockResolvedValue([]);
    mockIpc.operatorCreate.mockResolvedValue(createdOp);
    mockIpc.operatorRunNow.mockResolvedValue({
      id: "run-op-1",
      operatorId: "op-1",
      startedMs: 1700000000000,
      status: "succeeded",
      summary: "Daily briefing generated.",
      outputPath: "Daily/briefing.md",
      readsUsed: 4,
      writesUsed: 0,
      error: null,
    });
    mockIpc.operatorSetEnabled.mockResolvedValue(undefined);
    mockIpc.operatorDelete.mockResolvedValue(undefined);

    render(<OperatorsView />);

    expect(await screen.findByText(/No operators configured yet/i)).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /Create operator/i }));
    fireEvent.click(screen.getByRole("button", { name: /Save operator/i }));

    expect(await screen.findByText("Daily Knowledge Briefing")).toBeTruthy();
    expect(mockIpc.operatorCreate).toHaveBeenCalledWith(
      expect.objectContaining({
        workflow: "daily_briefing",
        permissionMode: "read_only",
        maxWrites: 0,
      }),
      1
    );

    fireEvent.click(screen.getByRole("button", { name: /^Handoff spec$/i }));
    expect(await screen.findByText(/External-Agent Handoff Specification/i)).toBeTruthy();
    expect(await screen.findByText(/You are the Daily Knowledge Briefing operator/i)).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /Run now/i }));
    await waitFor(() => expect(mockIpc.operatorRunNow).toHaveBeenCalledWith("op-1", 1));
    expect(await screen.findByText("Daily briefing generated.")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /Pause/i }));
    await waitFor(() => expect(mockIpc.operatorSetEnabled).toHaveBeenCalledWith("op-1", false, 1));

    fireEvent.click(screen.getByRole("button", { name: /Delete/i }));
    await waitFor(() => expect(mockIpc.operatorDelete).toHaveBeenCalledWith("op-1", 1));
  });
});
