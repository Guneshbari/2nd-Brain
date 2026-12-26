import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { Editor } from "../components/Editor";

const mockInvoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
  Channel: vi.fn(),
}));

const mockSaveCurrentNote = vi.fn().mockResolvedValue(undefined);
let mockAppState: Record<string, unknown> = {};

vi.mock("../state/appStore", () => ({
  useAppState: () => mockAppState,
}));

function emptyGpeFrame(): ArrayBuffer {
  const buf = new ArrayBuffer(1 + 4 + 4 + 9);
  return buf;
}

describe("Editor CodeMirror 6 + Yjs lifecycle", () => {
  beforeEach(() => {
    mockInvoke.mockReset();
    mockSaveCurrentNote.mockClear();
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "load_yjs_state") return Promise.resolve(emptyGpeFrame());
      return Promise.resolve(undefined);
    });
    mockAppState = {
      vault: { path: "/vault", name: "Test", epoch: 1 },
      activeFile: { id: "doc-1", path: "note.md", name: "note.md", isDir: false },
      noteContent: "initial text",
      saveCurrentNote: mockSaveCurrentNote,
    };
  });

  it("does not remount or reload Yjs state when only noteContent changes", async () => {
    const { rerender } = render(<Editor />);
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("load_yjs_state", {
        docId: "doc-1",
        expectedEpoch: 1,
      });
    });
    const loadCalls = () =>
      mockInvoke.mock.calls.filter(([cmd]) => cmd === "load_yjs_state");
    expect(loadCalls()).toHaveLength(1);

    mockAppState = { ...mockAppState, noteContent: "updated externally after save" };
    rerender(<Editor />);
    await waitFor(() => {
      expect(screen.getByText("note")).toBeTruthy();
    });
    // load_yjs_state must NOT fire again just because noteContent changed.
    expect(loadCalls()).toHaveLength(1);
  });

  it("reloads Yjs state on document switch and sends binary G1 snapshot on Save", async () => {
    const { rerender } = render(<Editor />);
    await waitFor(() =>
      expect(
        mockInvoke.mock.calls.filter(([cmd]) => cmd === "load_yjs_state")
      ).toHaveLength(1)
    );

    // Switch to a different note.
    mockAppState = {
      ...mockAppState,
      activeFile: { id: "doc-2", path: "other.md", name: "other.md", isDir: false },
      noteContent: "second note",
    };
    rerender(<Editor />);
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("load_yjs_state", {
        docId: "doc-2",
        expectedEpoch: 1,
      });
    });

    fireEvent.click(screen.getByRole("button", { name: /save/i }));
    await waitFor(() => {
      expect(mockSaveCurrentNote).toHaveBeenCalledWith("second note");
      expect(mockInvoke).toHaveBeenCalledWith("save_yjs_snapshot", expect.any(Uint8Array));
    });
  });
});
