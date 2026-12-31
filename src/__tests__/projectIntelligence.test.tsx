import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";

const mockState = {
  vault: { path: "/tmp/test-vault", name: "Test Vault", epoch: 1 },
};

vi.mock("../state/appStore", () => ({
  useAppState: () => mockState,
}));

const mockIpc = vi.hoisted(() => ({
  projectsList: vi.fn(),
  projectsWorkspaceContext: vi.fn(),
  projectsGetContext: vi.fn(),
  projectsListAuditLog: vi.fn(),
  workspaceListAuditLog: vi.fn(),
  projectsCreate: vi.fn(),
  projectsUpdateStatus: vi.fn(),
  projectsCreateTask: vi.fn(),
  projectsUpdateTaskStatus: vi.fn(),
  projectsCreateMilestone: vi.fn(),
  projectsUpdateMilestoneStatus: vi.fn(),
  projectsUpdateTask: vi.fn(),
  projectsDeleteTask: vi.fn(),
  projectsRecordDecision: vi.fn(),
  projectsSupersedeDecision: vi.fn(),
  projectsCreateHandoff: vi.fn(),
  projectsListHandoffs: vi.fn(() => Promise.resolve([])),
  syncGetStatus: vi.fn(),
  syncGetChanges: vi.fn(),
  syncListConflicts: vi.fn(),
  syncResolveConflict: vi.fn(),
}));

vi.mock("../api/ipc", () => ({
  ipc: mockIpc,
}));

import { ProjectIntelligenceView } from "../components/ProjectIntelligenceView";

const sampleProjects = [
  {
    id: "proj-alpha",
    slug: "alpha",
    name: "Alpha Launch",
    description: "Core desktop release",
    status: "active" as const,
    priority: "high",
    owner: "alex",
    goals: ["Ship v1.0", "Pass CI"],
    repoLinks: ["https://github.com/Guneshbari/2nd-Brain"],
    stack: ["Rust", "React"],
    folderPath: "Projects/alpha",
    version: 2,
    updatedMs: 1_700_000_000_000,
    updatedBy: "desktop:desktop-user",
  },
  {
    id: "proj-beta",
    slug: "beta",
    name: "Beta Research",
    description: "Blocked on upstream spec",
    status: "blocked" as const,
    priority: "normal",
    owner: null,
    goals: [],
    repoLinks: [],
    stack: [],
    folderPath: "Projects/beta",
    version: 1,
    updatedMs: 1_700_000_001_000,
    updatedBy: "mcp-stdio:default",
  },
];

const sampleWsContext = {
  activeProjects: [
    {
      id: "proj-alpha",
      slug: "alpha",
      name: "Alpha Launch",
      status: "active",
      openTasks: 3,
      blockedTasks: 1,
    },
  ],
  blockedProjects: [
    {
      id: "proj-beta",
      slug: "beta",
      name: "Beta Research",
      status: "blocked",
      openTasks: 2,
      blockedTasks: 2,
    },
  ],
  totalAccessibleProjects: 3,
  openTasksTotal: 7, // Includes 2 tasks from a planned project not in active/blocked arrays
  blockedTasksTotal: 3,
  plannedProjectsCount: 1,
  pausedProjectsCount: 0,
  completedProjectsCount: 0,
  archivedProjectsCount: 0,
};

const sampleDetail = {
  projectIdentity: sampleProjects[0],
  completedWork: [
    {
      id: "task-done",
      projectId: "proj-alpha",
      milestoneId: null,
      title: "Setup repository",
      description: "",
      status: "done" as const,
      priority: "normal",
      version: 2,
      updatedMs: 1_700_000_000_000,
      updatedBy: "desktop:desktop-user",
    },
  ],
  currentTasks: [
    {
      id: "task-open",
      projectId: "proj-alpha",
      milestoneId: null,
      title: "Wire timeline filters",
      description: "",
      status: "open" as const,
      priority: "high",
      version: 1,
      updatedMs: 1_700_000_000_000,
      updatedBy: "mcp-stdio:default",
    },
  ],
  blockers: [
    {
      id: "task-blocked",
      projectId: "proj-alpha",
      milestoneId: null,
      title: "Await API review",
      description: "",
      status: "blocked" as const,
      priority: "high",
      version: 3,
      updatedMs: 1_700_000_000_000,
      updatedBy: "cli:codex",
    },
  ],
  milestones: [
    {
      id: "ms-1",
      title: "Public Beta",
      targetDate: "2027-01-15",
      completionCriteria: "All core flows verified",
      status: "open",
      updatedMs: 1_700_000_000_000,
      updatedBy: "desktop:desktop-user",
    },
  ],
  decisions: [
    {
      id: "dec-1",
      title: "Use canonical project.json",
      decision: "Persist structured state to project.json alongside README.md",
      rationale: "Keeps SQLite rebuildable",
      alternatives: "SQLite only",
      consequences: "Snapshot writes on mutation",
      author: "desktop:desktop-user",
      tsMs: 1_700_000_000_000,
    },
  ],
  recentActivity: [
    {
      id: "ev-1",
      projectId: "proj-alpha",
      eventType: "task_updated",
      summary: "MCP updated task status",
      detail: null,
      actor: "mcp-stdio:default",
      transport: "mcp",
      agentId: "default",
      sessionId: "sess-mcp-1",
      tsMs: 1_700_000_005_000,
    },
    {
      id: "ev-2",
      projectId: "proj-alpha",
      eventType: "progress",
      summary: "CLI recorded benchmark run",
      detail: null,
      actor: "cli:codex",
      transport: "cli",
      agentId: "codex",
      sessionId: "sess-cli-1",
      tsMs: 1_700_000_004_000,
    },
  ],
  latestHandoff: {
    id: "ho-1",
    completedWork: ["Setup repository"],
    currentState: "Core dashboard wired",
    changedFiles: ["src/App.tsx"],
    tests: "unit tests passing",
    unresolvedIssues: ["Await API review"],
    nextSteps: ["Run CI verification"],
    actor: "desktop:desktop-user",
    sessionId: "sess-1",
    tsMs: 1_700_000_003_000,
  },
};

const sampleAlphaAuditLogs = [
  {
    id: 1,
    tsMs: 1_700_000_006_000,
    actor: "desktop:desktop-user",
    transport: "desktop",
    agentId: "desktop-user",
    module: "projects",
    action: "create_task",
    targetPath: "Projects/alpha/project.json",
    decision: "allow",
    outcome: "ok",
    detail: null,
  },
  {
    id: 3,
    tsMs: 1_700_000_001_000,
    actor: "legacy-bot",
    transport: "unknown",
    agentId: "legacy-bot",
    module: "projects",
    action: "legacy_touch",
    targetPath: "Projects/alpha/README.md",
    decision: "allow",
    outcome: "ok",
    detail: null,
  },
];

const sampleWorkspaceAuditLogs = [
  ...sampleAlphaAuditLogs,
  {
    id: 2,
    tsMs: 1_700_000_002_000,
    actor: "mcp-stdio:readonly",
    transport: "mcp",
    agentId: "readonly",
    module: "knowledge",
    action: "write_note",
    targetPath: "Projects/beta/README.md",
    decision: "deny",
    outcome: "denied",
    detail: "outside write scope",
  },
  {
    id: 4,
    tsMs: 1_700_000_000_500,
    actor: "user",
    transport: "unknown",
    agentId: "user",
    module: "setup",
    action: "init_workspace",
    targetPath: null,
    decision: "allow",
    outcome: "ok",
    detail: null,
  },
];

beforeEach(() => {
  vi.clearAllMocks();
  mockIpc.projectsList.mockResolvedValue(sampleProjects);
  mockIpc.projectsWorkspaceContext.mockResolvedValue(sampleWsContext);
  mockIpc.projectsGetContext.mockResolvedValue(sampleDetail);
  mockIpc.projectsListAuditLog.mockResolvedValue(sampleAlphaAuditLogs);
  mockIpc.workspaceListAuditLog.mockResolvedValue(sampleWorkspaceAuditLogs);
  mockIpc.projectsCreate.mockResolvedValue({
    ...sampleProjects[0],
    id: "proj-gamma",
    slug: "gamma",
    name: "Gamma Notes",
  });
  mockIpc.projectsUpdateStatus.mockResolvedValue(sampleProjects[0]);
  mockIpc.projectsCreateTask.mockResolvedValue(sampleDetail.currentTasks[0]);
  mockIpc.projectsUpdateTaskStatus.mockResolvedValue(sampleDetail.currentTasks[0]);
  mockIpc.projectsCreateMilestone.mockResolvedValue(sampleDetail.milestones[0]);
  mockIpc.projectsRecordDecision.mockResolvedValue(sampleDetail.decisions[0]);
  mockIpc.projectsCreateHandoff.mockResolvedValue(sampleDetail.latestHandoff);
  mockIpc.syncGetStatus.mockResolvedValue({
    syncVersion: 1,
    vaultId: "vlt_1",
    highWatermark: 0,
    latestSeq: 0,
    accessibleChanges: 0,
    unresolvedConflicts: 0,
    agentContributions: [],
    modelExecution: false,
  });
  mockIpc.syncGetChanges.mockResolvedValue({
    syncVersion: 1,
    vaultId: "vlt_1",
    nextCursor: "v1:vlt_1:0",
    hasMore: false,
    returnedCount: 0,
    highWatermark: 0,
    truncated: false,
    omittedCount: 0,
    changes: [],
  });
  mockIpc.syncListConflicts.mockResolvedValue([]);
  mockIpc.syncResolveConflict.mockResolvedValue({});
});

describe("ProjectIntelligenceView", () => {
  it("loads backend-derived KPIs across all accessible projects and filters by status/search", async () => {
    render(<ProjectIntelligenceView />);

    expect(await screen.findByText("Project Intelligence")).toBeTruthy();
    expect((await screen.findAllByText("Alpha Launch")).length).toBeGreaterThan(0);
    expect(screen.getByText("Beta Research")).toBeTruthy();
    expect(screen.getByText("Open Tasks (All Projects)")).toBeTruthy();
    expect(screen.getByText("7")).toBeTruthy();
    expect(screen.getByText("Blocked Tasks (All Projects)")).toBeTruthy();
    expect(screen.getByText("3")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /^blocked$/i }));
    expect(screen.queryByRole("button", { name: /Alpha Launch/i })).toBeNull();
    expect(screen.getByRole("button", { name: /Beta Research/i })).toBeTruthy();

    fireEvent.click(screen.getAllByRole("button", { name: /^all$/i })[0]);
    fireEvent.change(screen.getByPlaceholderText("Search projects..."), {
      target: { value: "alpha" },
    });
    expect(screen.getByRole("button", { name: /Alpha Launch/i })).toBeTruthy();
    expect(screen.queryByRole("button", { name: /Beta Research/i })).toBeNull();
  });

  it("shows unavailable KPI metrics as em-dash rather than zero", async () => {
    mockIpc.projectsWorkspaceContext.mockResolvedValueOnce({
      activeProjects: [],
      blockedProjects: [],
      totalAccessibleProjects: 0,
    });
    render(<ProjectIntelligenceView />);
    expect(await screen.findByText("Open Tasks (All Projects)")).toBeTruthy();
    expect(screen.getAllByText("—").length).toBeGreaterThanOrEqual(2);
  });

  it("creates a new project through the form", async () => {
    render(<ProjectIntelligenceView />);
    await screen.findAllByText("Alpha Launch");

    fireEvent.click(screen.getByRole("button", { name: /New project/i }));
    fireEvent.change(screen.getByLabelText("Project name"), {
      target: { value: "Gamma Notes" },
    });
    fireEvent.change(screen.getByLabelText("Description"), {
      target: { value: "Research workspace" },
    });
    fireEvent.change(screen.getByLabelText("Stack (comma-separated)"), {
      target: { value: "Rust, TypeScript" },
    });
    fireEvent.change(screen.getByLabelText("Goals (one per line)"), {
      target: { value: "Build index\nWrite tests" },
    });
    fireEvent.click(screen.getByRole("button", { name: /^Create project$/i }));

    await waitFor(() => {
      expect(mockIpc.projectsCreate).toHaveBeenCalledWith(
        {
          name: "Gamma Notes",
          description: "Research workspace",
          status: "active",
          priority: "normal",
          owner: null,
          goals: ["Build index", "Write tests"],
          repoLinks: [],
          stack: ["Rust", "TypeScript"],
        },
        1
      );
    });
    expect(await screen.findByText(/Created project "Gamma Notes"/i)).toBeTruthy();
  });

  it("manages tasks, milestones, decisions, and handoffs", async () => {
    render(<ProjectIntelligenceView />);
    await screen.findAllByText("Alpha Launch");

    fireEvent.click(screen.getByRole("button", { name: /Tasks \(3\)/i }));
    expect(await screen.findByText("Wire timeline filters")).toBeTruthy();
    fireEvent.change(screen.getByPlaceholderText("New task title..."), {
      target: { value: "Add smoke test" },
    });
    fireEvent.click(screen.getByRole("button", { name: /Add task/i }));
    await waitFor(() => {
      expect(mockIpc.projectsCreateTask).toHaveBeenCalledWith(
        "proj-alpha",
        "Add smoke test",
        "",
        null,
        "normal",
        1
      );
    });

    fireEvent.change(screen.getByLabelText("Status for Wire timeline filters"), {
      target: { value: "done" },
    });
    await waitFor(() => {
      expect(mockIpc.projectsUpdateTaskStatus).toHaveBeenCalledWith(
        "proj-alpha",
        "task-open",
        "done",
        1,
        1
      );
    });

    fireEvent.click(screen.getByRole("button", { name: /Milestones \(1\)/i }));
    expect(await screen.findByText("Public Beta")).toBeTruthy();
    fireEvent.change(screen.getByPlaceholderText("Milestone title..."), {
      target: { value: "GA Release" },
    });
    fireEvent.change(screen.getByPlaceholderText("YYYY-MM-DD"), {
      target: { value: "2027-03-01" },
    });
    fireEvent.click(screen.getByRole("button", { name: /Add milestone/i }));
    await waitFor(() => {
      expect(mockIpc.projectsCreateMilestone).toHaveBeenCalledWith(
        "proj-alpha",
        "GA Release",
        "2027-03-01",
        "",
        1
      );
    });

    fireEvent.click(screen.getByRole("button", { name: /Decisions \(1\)/i }));
    expect(await screen.findByText("Use canonical project.json")).toBeTruthy();
    fireEvent.change(screen.getByPlaceholderText("Decision title"), {
      target: { value: "Poll every 30s" },
    });
    fireEvent.change(screen.getByPlaceholderText("Decision made"), {
      target: { value: "Use manual + focus + 30s polling" },
    });
    fireEvent.change(screen.getByPlaceholderText("Rationale"), {
      target: { value: "Simple and reliable" },
    });
    fireEvent.click(screen.getByRole("button", { name: /Record decision/i }));
    await waitFor(() => {
      expect(mockIpc.projectsRecordDecision).toHaveBeenCalledWith(
        "proj-alpha",
        "Poll every 30s",
        "Use manual + focus + 30s polling",
        "Simple and reliable",
        "",
        "",
        1
      );
    });

    fireEvent.click(screen.getByRole("button", { name: /Handoffs/i }));
    expect(await screen.findByText("Core dashboard wired")).toBeTruthy();
    fireEvent.change(screen.getByPlaceholderText("Current project state summary..."), {
      target: { value: "Ready for CI" },
    });
    fireEvent.change(screen.getByPlaceholderText("Next steps (one per line)"), {
      target: { value: "Push branch\nWatch CI" },
    });
    fireEvent.click(screen.getByRole("button", { name: /Create handoff/i }));
    await waitFor(() => {
      expect(mockIpc.projectsCreateHandoff).toHaveBeenCalled();
    });
    expect(await screen.findByText(/Session handoff saved/i)).toBeTruthy();
  });

  it("isolates project timeline from other projects and separates workspace-wide audit", async () => {
    render(<ProjectIntelligenceView />);
    await screen.findAllByText("Alpha Launch");

    fireEvent.click(screen.getByRole("button", { name: /Activity Timeline/i }));
    expect(mockIpc.projectsListAuditLog).toHaveBeenCalledWith("proj-alpha", 80, 1);

    // Project timeline shows Alpha entries ONLY (excludes Beta & unassociated).
    const projectPanel = screen.getByLabelText("Project sections").closest("section")!;
    expect(await within(projectPanel).findByText(/MCP updated task status/i)).toBeTruthy();
    expect(within(projectPanel).getByText(/CLI recorded benchmark run/i)).toBeTruthy();
    expect(within(projectPanel).getByText(/create_task → Projects\/alpha\/project\.json/i)).toBeTruthy();
    expect(within(projectPanel).getByText(/legacy_touch → Projects\/alpha\/README\.md/i)).toBeTruthy();
    expect(within(projectPanel).queryByText(/write_note → Projects\/beta\/README\.md/i)).toBeNull();
    expect(within(projectPanel).queryByText(/init_workspace/i)).toBeNull();

    // Workspace-wide section explicitly shows Beta & unassociated entries.
    const wsPanel = screen.getByLabelText("Workspace-wide audit activity");
    expect(within(wsPanel).getByText(/write_note → Projects\/beta\/README\.md/i)).toBeTruthy();
    expect(within(wsPanel).getAllByText(/init_workspace/i).length).toBeGreaterThan(0);

    // Normalized transport filters
    fireEvent.click(within(projectPanel).getByRole("button", { name: /^desktop$/i }));
    expect(within(projectPanel).getByText(/create_task → Projects\/alpha\/project\.json/i)).toBeTruthy();
    expect(within(projectPanel).queryByText(/MCP updated task status/i)).toBeNull();

    fireEvent.click(within(projectPanel).getByRole("button", { name: /^mcp$/i }));
    expect(within(projectPanel).getByText(/MCP updated task status/i)).toBeTruthy();
    expect(within(projectPanel).queryByText(/CLI recorded benchmark run/i)).toBeNull();

    fireEvent.click(within(projectPanel).getByRole("button", { name: /^cli$/i }));
    expect(within(projectPanel).getByText(/CLI recorded benchmark run/i)).toBeTruthy();
    expect(within(projectPanel).queryByText(/MCP updated task status/i)).toBeNull();

    fireEvent.click(within(projectPanel).getByRole("button", { name: /^external$/i }));
    expect(within(projectPanel).getByText(/MCP updated task status/i)).toBeTruthy();
    expect(within(projectPanel).getByText(/CLI recorded benchmark run/i)).toBeTruthy();
    expect(within(projectPanel).queryByText(/create_task → Projects\/alpha\/project\.json/i)).toBeNull();

    fireEvent.click(within(projectPanel).getByRole("button", { name: /^unknown$/i }));
    expect(within(projectPanel).getByText(/legacy_touch → Projects\/alpha\/README\.md/i)).toBeTruthy();
    expect(within(projectPanel).queryByText(/create_task → Projects\/alpha\/project\.json/i)).toBeNull();
    expect(within(projectPanel).queryByText(/MCP updated task status/i)).toBeNull();
  });

  it("shows empty and error states cleanly", async () => {
    mockIpc.projectsList.mockResolvedValueOnce([]);
    mockIpc.projectsWorkspaceContext.mockResolvedValueOnce({
      activeProjects: [],
      blockedProjects: [],
      totalAccessibleProjects: 0,
      openTasksTotal: 0,
      blockedTasksTotal: 0,
    });
    mockIpc.workspaceListAuditLog.mockResolvedValueOnce([]);

    const { unmount } = render(<ProjectIntelligenceView />);
    expect(await screen.findByText(/No projects found/i)).toBeTruthy();
    unmount();

    mockIpc.projectsList.mockRejectedValueOnce(new Error("index locked"));
    render(<ProjectIntelligenceView />);
    expect(
      await screen.findByText(/Failed to refresh Project Intelligence: Error: index locked/i)
    ).toBeTruthy();
  });

  it("supports inline task editing with validation, save, and conflict reload", async () => {
    render(<ProjectIntelligenceView />);
    await screen.findAllByText("Alpha Launch");

    fireEvent.click(screen.getByRole("button", { name: /^Tasks \(/i }));
    const editBtn = await screen.findByRole("button", { name: /Edit Setup repository/i });
    fireEvent.click(editBtn);

    const titleInput = screen.getByLabelText("Edit task title") as HTMLInputElement;
    const descInput = screen.getByLabelText("Edit task description") as HTMLTextAreaElement;
    const prioSelect = screen.getByLabelText("Edit task priority") as HTMLSelectElement;
    expect(titleInput.value).toBe("Setup repository");

    // Required-field validation
    fireEvent.change(titleInput, { target: { value: "   " } });
    fireEvent.click(screen.getByRole("button", { name: "Save task" }));
    expect(await screen.findByText("Task title is required.")).toBeTruthy();
    expect(mockIpc.projectsUpdateTask).not.toHaveBeenCalled();

    // Conflict preserves unsaved edits and shows Reload latest without auto-overwrite
    fireEvent.change(titleInput, { target: { value: "Setup repository v2" } });
    fireEvent.change(descInput, { target: { value: "Updated desc" } });
    fireEvent.change(prioSelect, { target: { value: "critical" } });
    mockIpc.projectsUpdateTask.mockRejectedValueOnce(
      new Error("conflict on task: expected version 1, found 2")
    );
    fireEvent.click(screen.getByRole("button", { name: "Save task" }));
    expect(
      await screen.findByText(/changed since you opened it \(conflict\)/i)
    ).toBeTruthy();
    expect(titleInput.value).toBe("Setup repository v2");
    expect(screen.getByRole("button", { name: "Reload latest" })).toBeTruthy();

    // Successful save
    mockIpc.projectsUpdateTask.mockResolvedValueOnce({ id: "t-1", title: "Setup repository v2" });
    fireEvent.click(screen.getByRole("button", { name: "Save task" }));
    await waitFor(() => {
      expect(mockIpc.projectsUpdateTask).toHaveBeenCalledWith(
        expect.any(String),
        expect.objectContaining({
          title: "Setup repository v2",
          description: "Updated desc",
          priority: "critical",
        }),
        1
      );
    });
    expect(await screen.findByText(/Updated task "Setup repository v2"/i)).toBeTruthy();
  });
});
