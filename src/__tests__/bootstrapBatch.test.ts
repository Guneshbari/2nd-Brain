import { beforeEach, describe, expect, it, vi } from "vitest";

const invokeMock = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
  Channel: class MockChannel {},
}));

import { ipc } from "../api/ipc";

describe("Stage 7.3 applyBootstrapBatch G1 binary wire contract", () => {
  beforeEach(() => {
    invokeMock.mockReset();
  });

  it("encodes header JSON and concatenated [content, snapshot, stateVector] bytes", async () => {
    invokeMock.mockResolvedValueOnce({ applied: 1 });
    const snapshot = new Uint8Array([0x01, 0x02, 0x03]);
    const stateVector = new Uint8Array([0x04, 0x05]);

    await ipc.applyBootstrapBatch(
      [
        {
          docId: "boot-1",
          relPath: "boot.md",
          content: "# Hi",
          snapshot,
          stateVector,
        },
      ],
      7,
    );

    expect(invokeMock).toHaveBeenCalledTimes(1);
    const [cmd, frame] = invokeMock.mock.calls[0] as [string, Uint8Array];
    expect(cmd).toBe("apply_bootstrap_batch");
    expect(frame).toBeInstanceOf(Uint8Array);

    const view = new DataView(frame.buffer, frame.byteOffset, frame.byteLength);
    const headerLen = view.getUint32(0, true);
    const header = JSON.parse(
      new TextDecoder().decode(frame.subarray(4, 4 + headerLen)),
    );
    expect(header).toEqual({
      expectedEpoch: 7,
      entries: [
        {
          docId: "boot-1",
          relPath: "boot.md",
          contentLen: 4,
          snapshotLen: 3,
          stateVectorLen: 2,
        },
      ],
    });
    const payload = frame.subarray(4 + headerLen);
    expect(Array.from(payload)).toEqual([
      0x23, 0x20, 0x48, 0x69, // "# Hi"
      0x01, 0x02, 0x03, // snapshot
      0x04, 0x05, // stateVector
    ]);
  });
});
