import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";

const mockState = {
  vault: { path: "/tmp/test-vault", name: "Test Vault", epoch: 1 },
};

vi.mock("../state/appStore", () => ({
  useAppState: () => mockState,
}));

const mockIpc = vi.hoisted(() => ({
  dbVerifyIntegrity: vi.fn(),
  backupCreate: vi.fn(),
  backupList: vi.fn(),
  backupVerify: vi.fn(),
  backupRestore: vi.fn(),
}));

vi.mock("../api/ipc", () => ({
  ipc: mockIpc,
}));

import { BackupsView } from "../components/BackupsView";

describe("BackupsView", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockIpc.backupList.mockResolvedValue([
      {
        filename: "backup-100-abcd1234.zip",
        archivePath: "/tmp/test-vault/.context/backups/backup-100-abcd1234.zip",
        sizeBytes: 4096,
        createdMs: 1700000000000,
        vaultId: "vault-1",
        vaultName: "Test Vault",
        formatVersion: 1,
        schemaVersion: 2,
        integrityStatus: "healthy",
        fileCount: 5,
      },
    ]);
  });

  it("runs integrity check and creates/verifies backups", async () => {
    mockIpc.dbVerifyIntegrity.mockResolvedValueOnce({
      status: "healthy",
      integrityMessages: ["ok"],
      foreignKeyViolations: [],
      schemaVersion: 2,
      checkedMs: 1700000000000,
      error: null,
    });
    mockIpc.backupCreate.mockResolvedValueOnce({
      filename: "backup-200-efgh5678.zip",
      archivePath: "/tmp/test-vault/.context/backups/backup-200-efgh5678.zip",
      sizeBytes: 8192,
      createdMs: 1700000001000,
      vaultId: "vault-1",
      vaultName: "Test Vault",
      formatVersion: 1,
      schemaVersion: 2,
      integrityStatus: "healthy",
      fileCount: 6,
    });
    mockIpc.backupVerify.mockResolvedValueOnce({
      valid: true,
      archivePath: "/tmp/test-vault/.context/backups/backup-100-abcd1234.zip",
      formatVersion: 1,
      vaultId: "vault-1",
      vaultName: "Test Vault",
      schemaVersion: 2,
      fileCount: 5,
      dbIntegrity: { status: "healthy" },
      errors: [],
    });

    render(<BackupsView />);
    expect(await screen.findByText("backup-100-abcd1234.zip")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /Run Integrity Check/i }));
    expect(await screen.findByText(/Status: healthy/i)).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /Create Backup/i }));
    expect(await screen.findByText(/Backup created: backup-200-efgh5678.zip/i)).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /^Verify$/i }));
    expect(await screen.findByText(/all checksums and SQLite integrity checks passed/i)).toBeTruthy();
  });

  it("requires explicit destination and confirmation before restoring", async () => {
    mockIpc.backupRestore.mockResolvedValueOnce({
      targetDir: "/tmp/restored",
      restoredFiles: 5,
    });

    render(<BackupsView />);
    expect(await screen.findByText("backup-100-abcd1234.zip")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /Restore…/i }));
    fireEvent.click(screen.getByRole("button", { name: "Confirm Restore" }));
    expect(await screen.findByText(/specify a destination directory/i)).toBeTruthy();
    expect(mockIpc.backupRestore).not.toHaveBeenCalled();

    fireEvent.change(screen.getByLabelText("Restore destination directory"), {
      target: { value: "/tmp/restored" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Confirm Restore" }));
    expect(await screen.findByText(/confirm you understand/i)).toBeTruthy();
    expect(mockIpc.backupRestore).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("checkbox"));
    fireEvent.click(screen.getByRole("button", { name: "Confirm Restore" }));
    await waitFor(() => {
      expect(mockIpc.backupRestore).toHaveBeenCalledWith(
        "backup-100-abcd1234.zip",
        "/tmp/restored",
        true,
        1
      );
    });
    expect(await screen.findByText(/Restored 5 files to \/tmp\/restored/i)).toBeTruthy();
  });
});
