import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";

const invokeMock = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
  Channel: class {
    onmessage: ((msg: unknown) => void) | null = null;
  },
}));

import App from "../App";
import { ipc } from "../api/ipc";

describe("Agent Brain Reconstructed Frontend & Typed IPC", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "get_recent_vaults") return [{ path: "/tmp/demo-vault", name: "Demo Vault" }];
      if (cmd === "get_server_url") return "https://benai-os-production.up.railway.app";
      if (cmd === "get_last_vault") return null;
      if (cmd === "search_notes") return [{ id: "1", path: "note.md", title: "Note" }];
      return null;
    });
  });

  it("renders VaultPicker when no vault is open and displays recent vaults", async () => {
    render(<App />);
    await waitFor(() => {
      expect(screen.getByText("Agent Brain")).toBeTruthy();
      expect(screen.getByText("Demo Vault")).toBeTruthy();
    });
  });

  it("invokes typed IPC commands with exact recovered argument keys", async () => {
    await ipc.searchNotes("hello");
    expect(invokeMock).toHaveBeenCalledWith("search_notes", { query: "hello" });

    await ipc.writeNote("a.md", "# Hi", 2, "doc-1", "sha-1");
    expect(invokeMock).toHaveBeenCalledWith("write_note", {
      path: "a.md",
      content: "# Hi",
      expectedEpoch: 2,
      docId: "doc-1",
      expectedSha: "sha-1",
    });

    await ipc.googleOauthListen();
    expect(invokeMock).toHaveBeenCalledWith("google_oauth_listen", undefined);
  });
});
