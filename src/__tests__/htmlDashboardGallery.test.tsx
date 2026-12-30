import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";

const refreshTree = vi.fn().mockResolvedValue(undefined);
const selectFile = vi.fn().mockResolvedValue(undefined);
const invokeMock = vi.fn();

const mockState = {
  vault: { name: "Test", path: "/tmp/test", epoch: 5 },
  tree: [
    { path: "Concepts", name: "Concepts", isDir: true },
    { path: "Examples", name: "Examples", isDir: true },
  ],
  refreshTree,
  selectFile,
};

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invokeMock(cmd, args),
}));

vi.mock("../state/appStore", () => ({
  useAppState: () => mockState,
}));

import { HtmlDashboardGalleryModal } from "../components/HtmlDashboardGalleryModal";
import { DASHBOARD_TEMPLATES } from "../lib/dashboardTemplates";

describe("HtmlDashboardGalleryModal", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    refreshTree.mockClear();
    selectFile.mockClear();
    const store = new Map<string, string>();
    Object.defineProperty(globalThis, "localStorage", {
      configurable: true,
      value: {
        getItem: (k: string) => store.get(k) ?? null,
        setItem: (k: string, v: string) => store.set(k, v),
        removeItem: (k: string) => store.delete(k),
      },
    });
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue({
        ok: true,
        status: 200,
        text: () => Promise.resolve("<html><body><h1>Material Dashboard</h1></body></html>"),
      })
    );
  });

  it("shows all 26 templates, creates missing folder, writes .html file, and sets Home", async () => {
    invokeMock.mockResolvedValue(null);
    const onClose = vi.fn();
    const onCreated = vi.fn();

    render(<HtmlDashboardGalleryModal open={true} onClose={onClose} onCreated={onCreated} />);

    expect(screen.getByText(`${DASHBOARD_TEMPLATES.length} of ${DASHBOARD_TEMPLATES.length} templates`)).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Agentic OS" }));
    expect(screen.getByText("Orbit Agentic OS")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "All styles" }));
    const useButtons = screen.getAllByRole("button", { name: "Use template" });
    fireEvent.click(useButtons[1]); // Material Dashboard

    await waitFor(() => {
      expect(screen.getByText("Set up Material Dashboard")).toBeTruthy();
    });

    fireEvent.change(screen.getByLabelText("Folder"), { target: { value: "Concepts" } });
    fireEvent.click(screen.getByRole("button", { name: "Set as Home" }));

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("ensure_folder", {
        path: "Concepts",
        expectedEpoch: 5,
      });
      expect(invokeMock).toHaveBeenCalledWith("write_note", {
        path: "Concepts/Material Dashboard.html",
        content: "<html><body><h1>Material Dashboard</h1></body></html>",
        expectedEpoch: 5,
        docId: null,
        expectedSha: null,
      });
      expect(refreshTree).toHaveBeenCalledTimes(1);
      expect(onCreated).toHaveBeenCalledWith("Concepts/Material Dashboard.html", "Concepts");
      expect(selectFile).toHaveBeenCalledWith({
        path: "Concepts/Material Dashboard.html",
        name: "Material Dashboard.html",
        isDir: false,
        ext: "html",
      });
      expect(onClose).toHaveBeenCalledTimes(1);
    });
  });
});
