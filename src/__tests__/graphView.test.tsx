import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { GraphView } from "../components/Viewers";

const mockInvoke = vi.fn();
const mockSelectFile = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
  Channel: vi.fn(),
}));

vi.mock("../state/appStore", () => ({
  useAppState: () => ({
    vault: { path: "/vault", name: "Test", epoch: 1 },
    activeFile: null,
    selectFile: mockSelectFile,
  }),
}));

describe("Stage 4 GraphView interactions & states", () => {
  beforeEach(() => {
    mockInvoke.mockReset();
    mockSelectFile.mockReset();
  });

  it("renders nodes/edges, filters by search and folder, switches layouts, and opens notes", async () => {
    mockInvoke.mockResolvedValueOnce([
      { srcPath: "projects/alpha.md", dstPath: "notes/beta.md" },
      { srcPath: "notes/beta.md", dstPath: "notes/gamma.md" },
    ]);

    const { container } = render(<GraphView />);
    await waitFor(() => expect(screen.getByText(/3 node\(s\) · 2 edge\(s\)/)).toBeTruthy());

    fireEvent.change(screen.getByLabelText("Graph layout"), { target: { value: "globe" } });
    fireEvent.change(screen.getByLabelText("Filter graph notes"), { target: { value: "alpha" } });
    expect(screen.getByText(/1 node\(s\) · 0 edge\(s\)/)).toBeTruthy();

    fireEvent.click(container.querySelector('[data-node="projects/alpha.md"]')!);
    expect(mockSelectFile).toHaveBeenCalledWith({
      path: "projects/alpha.md",
      name: "alpha.md",
      isDir: false,
    });

    fireEvent.change(screen.getByLabelText("Filter graph notes"), { target: { value: "" } });
    fireEvent.change(screen.getByLabelText("Filter by folder"), { target: { value: "notes" } });
    expect(screen.getByText(/2 node\(s\) · 1 edge\(s\)/)).toBeTruthy();
  });

  it("shows empty and error states cleanly", async () => {
    mockInvoke.mockResolvedValueOnce([]);
    const { rerender } = render(<GraphView />);
    await waitFor(() =>
      expect(screen.getByText("No notes or links match the current filters.")).toBeTruthy()
    );

    mockInvoke.mockRejectedValueOnce(new Error("db error"));
    rerender(<GraphView />);
    // Fresh mount triggers error state
    render(<GraphView />);
    await waitFor(() => expect(screen.getByText("Couldn't load graph edges.")).toBeTruthy());
  });
});
