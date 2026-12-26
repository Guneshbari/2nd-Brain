import { beforeEach, describe, expect, it, vi } from "vitest";

const invokeMock = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
  Channel: class MockChannel {},
}));

import { ExternalFileTooLarge, ipc } from "../api/ipc";

describe("Stage 7.1 external file binary IPC contract", () => {
  beforeEach(() => {
    invokeMock.mockReset();
  });

  it("converts raw ArrayBuffer response to Uint8Array", async () => {
    const raw = new Uint8Array([0x00, 0x01, 0xfe, 0xff, 0x42]);
    invokeMock.mockResolvedValueOnce(raw.buffer);

    const out = await ipc.readExternalFile("/tmp/sample.bin", 1024);

    expect(invokeMock).toHaveBeenCalledWith("read_external_file", {
      path: "/tmp/sample.bin",
      maxBytes: 1024,
    });
    expect(out).toBeInstanceOf(Uint8Array);
    expect(Array.from(out)).toEqual([0x00, 0x01, 0xfe, 0xff, 0x42]);
  });

  it("maps 'file too large: <bytes>' error to ExternalFileTooLarge", async () => {
    invokeMock.mockRejectedValueOnce("file too large: 987654");

    await expect(ipc.readExternalFile("/tmp/big.bin", 100)).rejects.toSatisfy(
      (err: unknown) =>
        err instanceof ExternalFileTooLarge &&
        err.bytes === 987654 &&
        err.message === "file too large: 987654",
    );
  });

  it("rethrows unrelated backend errors unchanged", async () => {
    invokeMock.mockRejectedValueOnce("path is not a plain file");

    await expect(ipc.readExternalFile("/tmp/link", null)).rejects.toBe(
      "path is not a plain file",
    );
  });
});
