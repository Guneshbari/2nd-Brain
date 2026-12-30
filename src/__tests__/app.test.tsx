import { describe, it, expect, vi, beforeEach } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";

const invokeMock = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
  Channel: class {
    onmessage: ((msg: unknown) => void) | null = null;
  },
}));

import App from "../App";
import { ipc } from "../api/ipc";

describe("2nd Brain Frontend & Typed IPC", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "get_recent_vaults") return [{ path: "/tmp/demo-vault", name: "Demo Vault" }];
      if (cmd === "get_server_url") return null;
      if (cmd === "get_last_vault") return null;
      if (cmd === "search_notes") return [{ id: "1", path: "note.md", title: "Note" }];
      return null;
    });
  });

  it("renders VaultPicker when no vault is open and displays recent vaults", async () => {
    render(<App />);
    await waitFor(() => {
      expect(screen.getByText("2nd Brain")).toBeTruthy();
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

  it("uses a single Home menu item to close the vault and supports safe shortcuts", async () => {
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "get_recent_vaults") return [{ path: "/tmp/demo-vault", name: "Demo Vault" }];
      if (cmd === "get_server_url") return null;
      if (cmd === "get_last_vault") return "/tmp/demo-vault";
      if (cmd === "open_vault") return { path: "/tmp/demo-vault", name: "Demo Vault", epoch: 1 };
      if (cmd === "list_tree") return [];
      if (cmd === "clear_last_vault") return null;
      return null;
    });

    render(<App />);
    await screen.findByRole("button", { name: "Vault menu" });

    // Toggle sidebar with Ctrl+\
    fireEvent.keyDown(window, { key: "\\", ctrlKey: true });
    expect(screen.queryByRole("button", { name: "Vault menu" })).toBeNull();
    fireEvent.keyDown(window, { key: "\\", ctrlKey: true });
    const freshMenuBtn = await screen.findByRole("button", { name: "Vault menu" });

    // Open Command Palette with Ctrl+P and close with Close button
    fireEvent.keyDown(window, { key: "p", ctrlKey: true });
    expect(await screen.findByRole("dialog", { name: "Command palette" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(screen.queryByRole("dialog", { name: "Command palette" })).toBeNull();

    // Vault dropdown has a single Home item (no duplicate Close vault)
    fireEvent.click(freshMenuBtn);
    expect(await screen.findByRole("menuitem", { name: "Home" })).toBeTruthy();
    expect(screen.queryByRole("menuitem", { name: "Close vault" })).toBeNull();

    // Clicking Home closes the vault and returns to Home screen
    fireEvent.click(screen.getByRole("menuitem", { name: "Home" }));
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("clear_last_vault", undefined);
      expect(screen.getByText("2nd Brain")).toBeTruthy();
    });
  });

  it("opens the Activity sidebar with the expected empty state copy and closes via ×", async () => {
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "get_recent_vaults") return [{ path: "/tmp/demo-vault", name: "Demo Vault" }];
      if (cmd === "get_server_url") return null;
      if (cmd === "get_last_vault") return "/tmp/demo-vault";
      if (cmd === "open_vault") return { path: "/tmp/demo-vault", name: "Demo Vault", epoch: 1 };
      if (cmd === "list_tree") return [];
      if (cmd === "list_trash_copies") return [];
      return null;
    });

    render(<App />);
    const toggleBtn = await screen.findByRole("button", { name: "Activity sidebar" });
    fireEvent.click(toggleBtn);

    expect(await screen.findByText("No activity yet.")).toBeTruthy();
    expect(screen.getByText("Deleted notes and recovery copies will appear here.")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Close activity sidebar" }));
    expect(screen.queryByRole("complementary", { name: "Activity sidebar" })).toBeNull();
  });

  it("creates notes inside an existing folder and inside a new folder", async () => {
    invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "get_recent_vaults") return [{ path: "/tmp/demo-vault", name: "Demo Vault" }];
      if (cmd === "get_server_url") return null;
      if (cmd === "get_last_vault") return "/tmp/demo-vault";
      if (cmd === "open_vault") return { path: "/tmp/demo-vault", name: "Demo Vault", epoch: 1 };
      if (cmd === "list_tree")
        return [{ id: "f1", path: "Concepts", name: "Concepts", isDir: true }];
      if (cmd === "create_note")
        return {
          id: "n1",
          path: `${args?.parent ? `${args.parent}/` : ""}${args?.name}.md`,
          name: `${args?.name}.md`,
          isDir: false,
        };
      if (cmd === "create_folder") return null;
      if (cmd === "read_note") return "# Inside\n";
      return null;
    });

    render(<App />);
    const addInConcepts = await screen.findByRole("button", { name: "New note in Concepts" });
    fireEvent.click(addInConcepts);
    const noteInput = await screen.findByPlaceholderText("New note in Concepts...");
    fireEvent.change(noteInput, { target: { value: "Idea" } });
    fireEvent.submit(noteInput.closest("form")!);

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("create_note", {
        parent: "Concepts",
        name: "Idea",
        expectedEpoch: null,
      });
    });

    const addSubfolder = await screen.findByRole("button", { name: "New folder in Concepts" });
    fireEvent.click(addSubfolder);
    const folderInput = await screen.findByPlaceholderText("New folder in Concepts...");
    fireEvent.change(folderInput, { target: { value: "Sub" } });
    fireEvent.submit(folderInput.closest("form")!);

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("create_folder", {
        parent: "Concepts",
        name: "Sub",
        expectedEpoch: null,
      });
    });
  });
});
