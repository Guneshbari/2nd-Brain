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

describe("Stage 4.1 GraphView parity & orphan/colorMode/layout tests", () => {
  beforeEach(() => {
    mockInvoke.mockReset();
    mockSelectFile.mockReset();
  });

  it("loads orphan notes with zero edges, toggles orphans, switches layouts and colorModes, and opens notes", async () => {
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "graph_edges") {
        return Promise.resolve([
          { srcPath: "projects/alpha.md", dstPath: "notes/beta.md" },
          { srcPath: "notes/beta.md", dstPath: "notes/gamma.md" },
        ]);
      }
      if (cmd === "list_note_titles") {
        return Promise.resolve([
          { id: "1", path: "projects/alpha.md", title: "Alpha" },
          { id: "2", path: "notes/beta.md", title: "Beta" },
          { id: "3", path: "notes/gamma.md", title: "Gamma" },
          { id: "4", path: "inbox/orphan.md", title: "Orphan" },
        ]);
      }
      return Promise.resolve([]);
    });

    const { container } = render(<GraphView />);
    await waitFor(() => expect(screen.getByText(/4 node\(s\) · 2 edge\(s\)/)).toBeTruthy());

    // Orphans toggle hides zero-edge note and shows it again.
    const orphanToggle = screen.getByLabelText(/Orphans/i);
    fireEvent.click(orphanToggle);
    expect(screen.getByText(/3 node\(s\) · 2 edge\(s\)/)).toBeTruthy();
    fireEvent.click(orphanToggle);
    expect(screen.getByText(/4 node\(s\) · 2 edge\(s\)/)).toBeTruthy();

    // Layout & colorMode controls update root attributes and render globe ring.
    fireEvent.change(screen.getByLabelText("Graph layout"), { target: { value: "globe" } });
    fireEvent.change(screen.getByLabelText("Color mode"), { target: { value: "degree" } });
    const root = container.querySelector('[data-viewer="graph"]');
    expect(root?.getAttribute("data-layout")).toBe("globe");
    expect(root?.getAttribute("data-color-mode")).toBe("degree");
    expect(container.querySelector("circle[stroke-dasharray]")).toBeTruthy();

    fireEvent.change(screen.getByLabelText("Graph layout"), { target: { value: "radial" } });
    expect(root?.getAttribute("data-layout")).toBe("radial");
    fireEvent.change(screen.getByLabelText("Color mode"), { target: { value: "uniform" } });
    expect(root?.getAttribute("data-color-mode")).toBe("uniform");

    fireEvent.change(screen.getByLabelText("Filter graph notes"), { target: { value: "alpha" } });
    expect(screen.getByText(/1 node\(s\) · 0 edge\(s\)/)).toBeTruthy();
    fireEvent.click(container.querySelector('[data-node="projects/alpha.md"]')!);
    expect(mockSelectFile).toHaveBeenCalledWith({
      path: "projects/alpha.md",
      name: "alpha.md",
      isDir: false,
    });
  });

  it("shows empty and error states cleanly", async () => {
    mockInvoke.mockImplementation(() => Promise.resolve([]));
    render(<GraphView />);
    await waitFor(() =>
      expect(screen.getByText("No notes or links match the current filters.")).toBeTruthy()
    );

    mockInvoke.mockImplementation((cmd: string) =>
      cmd === "graph_edges" ? Promise.reject(new Error("db error")) : Promise.resolve([])
    );
    render(<GraphView />);
    await waitFor(() => expect(screen.getByText("Couldn't load graph edges.")).toBeTruthy());
  });
});
