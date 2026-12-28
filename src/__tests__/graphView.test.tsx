import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { GraphView } from "../components/GraphView";

const mockInvoke = vi.fn();
const mockSelectFile = vi.fn();
const mockSetActiveView = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
  Channel: vi.fn(),
}));

vi.mock("../state/appStore", () => ({
  useAppState: () => ({
    vault: { path: "/vault", name: "Test", epoch: 1 },
    activeFile: null,
    theme: "dark",
    selectFile: mockSelectFile,
    setActiveView: mockSetActiveView,
  }),
}));

describe("GraphView — real Rust backend edge resolution and full dock parity", () => {
  beforeEach(() => {
    mockInvoke.mockReset();
    mockSelectFile.mockReset();
    mockSetActiveView.mockReset();
    if (typeof localStorage !== "undefined" && typeof localStorage.clear === "function") {
      localStorage.clear();
    }
  });

  it("resolves src_note_id / dst_note_id UUID edges, hides unlinked by default, switches shapes/colors/sheets, and opens notes", async () => {
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "graph_edges") {
        return Promise.resolve([
          {
            src_note_id: "id-1",
            dst_note_id: "id-2",
            dst_path_raw: "Beta",
            link_text: "Beta",
            position: 10,
          },
          {
            src_note_id: "id-2",
            dst_note_id: "id-3",
            dst_path_raw: "Gamma",
            link_text: "Gamma",
            position: 20,
          },
          // Duplicate reverse edge should deduplicate visually.
          {
            src_note_id: "id-2",
            dst_note_id: "id-1",
            dst_path_raw: "Alpha",
            link_text: "Alpha",
            position: 30,
          },
        ]);
      }
      if (cmd === "list_note_titles") {
        return Promise.resolve([
          { id: "id-1", path: "projects/alpha.md", title: "Alpha" },
          { id: "id-2", path: "notes/beta.md", title: "Beta" },
          { id: "id-3", path: "notes/gamma.md", title: "Gamma" },
          { id: "id-4", path: "inbox/orphan.md", title: "Orphan" },
        ]);
      }
      return Promise.resolve([]);
    });

    const { container } = render(<GraphView />);
    // Default hideOrphans=true shows 3 linked notes & 2 deduplicated curved edges.
    await waitFor(() => expect(screen.getByText(/3 node\(s\) · 2 edge\(s\)/)).toBeTruthy());
    expect(container.querySelectorAll(".gv-edges path").length).toBe(2);

    const root = container.querySelector('[data-viewer="graph"]');
    expect(root?.getAttribute("data-layout")).toBe("ring");
    expect(root?.getAttribute("data-color-mode")).toBe("folder");

    // Open Filter sheet and show unlinked orphan note.
    fireEvent.click(screen.getByRole("button", { name: "Filter" }));
    const orphanSwitch = screen.getByRole("switch", { name: /Hide unlinked/i });
    fireEvent.click(orphanSwitch);
    expect(screen.getByText(/4 node\(s\) · 2 edge\(s\)/)).toBeTruthy();

    // Open Forces sheet (disabled on ring, enabled on flat).
    fireEvent.click(screen.getByRole("button", { name: "Forces" }));
    expect(screen.getByText(/Forces apply to the Flat layout/i)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Flat" }));
    expect(root?.getAttribute("data-layout")).toBe("flat");
    expect(screen.queryByText(/Forces apply to the Flat layout/i)).toBeNull();

    // Switch to Globe and verify sphere outline renders.
    fireEvent.click(screen.getByRole("button", { name: "Globe" }));
    expect(root?.getAttribute("data-layout")).toBe("globe");
    expect(container.querySelector("circle[stroke-dasharray]")).toBeTruthy();

    // Switch to Radial and color modes.
    fireEvent.click(screen.getByRole("button", { name: "Radial" }));
    expect(root?.getAttribute("data-layout")).toBe("radial");
    fireEvent.click(screen.getByRole("button", { name: "Degree" }));
    expect(root?.getAttribute("data-color-mode")).toBe("degree");

    // Display sheet shows sliders and legend.
    fireEvent.click(screen.getByRole("button", { name: "Display" }));
    expect(screen.getByLabelText("Legend")).toBeTruthy();

    // Search filters nodes and clicking opens the note.
    fireEvent.change(screen.getByLabelText("Filter by title"), { target: { value: "alpha" } });
    expect(screen.getByText(/1 node\(s\) · 0 edge\(s\)/)).toBeTruthy();
    fireEvent.click(container.querySelector('[data-node="projects/alpha.md"]')!);
    expect(mockSelectFile).toHaveBeenCalledWith({
      path: "projects/alpha.md",
      name: "alpha.md",
      isDir: false,
    });

    // Reset restores defaults.
    fireEvent.click(screen.getByRole("button", { name: "Reset all graph settings" }));
    expect(root?.getAttribute("data-layout")).toBe("ring");
    expect(root?.getAttribute("data-color-mode")).toBe("folder");
    expect(screen.getByText(/3 node\(s\) · 2 edge\(s\)/)).toBeTruthy();

    // Close returns to editor.
    fireEvent.click(screen.getByRole("button", { name: "Close graph" }));
    expect(mockSetActiveView).toHaveBeenCalledWith("editor");
  });

  it("shows empty and error states cleanly", async () => {
    mockInvoke.mockImplementation(() => Promise.resolve([]));
    render(<GraphView />);
    await waitFor(() => expect(screen.getByText("Your graph is empty")).toBeTruthy());

    mockInvoke.mockImplementation((cmd: string) =>
      cmd === "graph_edges" ? Promise.reject(new Error("db error")) : Promise.resolve([])
    );
    render(<GraphView />);
    await waitFor(() => expect(screen.getByText("Couldn't load the graph")).toBeTruthy());
  });
});
