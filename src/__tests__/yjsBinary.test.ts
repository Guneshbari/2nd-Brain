import { describe, expect, it } from "vitest";
import {
  decodeLastUpdateId,
  decodeLoadYjsState,
  decodeStateVectorsFrame,
  encodeG1Frame,
} from "../api/yjsBinary";

function buildGpeTmeFrame(
  snapshot: Uint8Array | null,
  updates: Uint8Array[],
  lastUpdateId: number | null
): ArrayBuffer {
  const snapBytes = snapshot ?? new Uint8Array(0);
  const updatesSize = updates.reduce((acc, u) => acc + 4 + u.byteLength, 0);
  const total = 1 + 4 + snapBytes.byteLength + 4 + updatesSize + 9;
  const buf = new ArrayBuffer(total);
  const view = new DataView(buf);
  const out = new Uint8Array(buf);
  let off = 0;

  view.setUint8(off++, snapshot ? 1 : 0);
  view.setUint32(off, snapBytes.byteLength, true);
  off += 4;
  out.set(snapBytes, off);
  off += snapBytes.byteLength;

  view.setUint32(off, updates.length, true);
  off += 4;
  for (const u of updates) {
    view.setUint32(off, u.byteLength, true);
    off += 4;
    out.set(u, off);
    off += u.byteLength;
  }

  view.setUint8(off++, lastUpdateId !== null ? 1 : 0);
  view.setBigInt64(off, BigInt(lastUpdateId ?? 0), true);
  return buf;
}

function buildKpeFrame(entries: Array<[string, Uint8Array]>): ArrayBuffer {
  const enc = new TextEncoder();
  const encoded = entries.map(([id, sv]) => [enc.encode(id), sv] as const);
  const total =
    4 + encoded.reduce((acc, [id, sv]) => acc + 4 + id.byteLength + 4 + sv.byteLength, 0);
  const buf = new ArrayBuffer(total);
  const view = new DataView(buf);
  const out = new Uint8Array(buf);
  let off = 0;

  view.setUint32(off, encoded.length, true);
  off += 4;
  for (const [id, sv] of encoded) {
    view.setUint32(off, id.byteLength, true);
    off += 4;
    out.set(id, off);
    off += id.byteLength;
    view.setUint32(off, sv.byteLength, true);
    off += 4;
    out.set(sv, off);
    off += sv.byteLength;
  }
  return buf;
}

describe("Binary Yjs IPC wire protocol (G1 / Gpe / Kpe / Tme)", () => {
  it("encodes G1 frames with u32_le meta length, JSON metadata, and concatenated raw chunks", () => {
    const meta = { docId: "doc-1", expectedEpoch: 3, snapshotLen: 2, upTo: 7 };
    const snap = new Uint8Array([0xaa, 0xbb]);
    const sv = new Uint8Array([0xcc, 0xdd, 0xee]);
    const frame = encodeG1Frame(meta, snap, sv);

    const view = new DataView(frame.buffer);
    const metaLen = view.getUint32(0, true);
    const decodedMeta = JSON.parse(new TextDecoder().decode(frame.slice(4, 4 + metaLen)));
    expect(decodedMeta).toEqual(meta);
    expect(Array.from(frame.slice(4 + metaLen))).toEqual([0xaa, 0xbb, 0xcc, 0xdd, 0xee]);

    // Empty chunks round-trip
    const emptyChunkFrame = encodeG1Frame({ docId: "empty" });
    const emLen = new DataView(emptyChunkFrame.buffer).getUint32(0, true);
    expect(emptyChunkFrame.byteLength).toBe(4 + emLen);
  });

  it("decodes Gpe + Tme frames with and without snapshot / lastUpdateId", () => {
    const full = buildGpeTmeFrame(
      new Uint8Array([9, 9]),
      [new Uint8Array([1, 2, 3]), new Uint8Array([4, 5])],
      42
    );
    const decoded = decodeLoadYjsState(full);
    expect(Array.from(decoded.snapshot ?? [])).toEqual([9, 9]);
    expect(decoded.updateCount).toBe(2);
    expect(Array.from(decoded.updates[0])).toEqual([1, 2, 3]);
    expect(Array.from(decoded.updates[1])).toEqual([4, 5]);
    expect(decoded.lastUpdateId).toBe(42);

    const empty = buildGpeTmeFrame(null, [], null);
    const decodedEmpty = decodeLoadYjsState(empty);
    expect(decodedEmpty.snapshot).toBeNull();
    expect(decodedEmpty.updateCount).toBe(0);
    expect(decodedEmpty.lastUpdateId).toBeUndefined();
    expect(decodeLastUpdateId(new ArrayBuffer(3))).toBeUndefined();
  });

  it("decodes empty and multi-entry Kpe state-vector frames with UTF-8 doc IDs", () => {
    expect(decodeStateVectorsFrame(buildKpeFrame([]))).toEqual([]);

    const frame = buildKpeFrame([
      ["doc-a", new Uint8Array([1, 2])],
      ["note-✓", new Uint8Array([3, 4, 5])],
    ]);
    const entries = decodeStateVectorsFrame(frame);
    expect(entries.length).toBe(2);
    expect(entries[0].docId).toBe("doc-a");
    expect(Array.from(entries[0].stateVector)).toEqual([1, 2]);
    expect(entries[1].docId).toBe("note-✓");
    expect(Array.from(entries[1].stateVector)).toEqual([3, 4, 5]);
  });

  it("rejects every truncated Gpe and Kpe boundary without throwing RangeError", () => {
    // Gpe boundaries
    expect(() => decodeLoadYjsState(new ArrayBuffer(0))).toThrow("binary ipc: truncated frame");
    expect(() => decodeLoadYjsState(new ArrayBuffer(4))).toThrow("binary ipc: truncated frame");
    expect(() => decodeLoadYjsState(new Uint8Array([1, 99, 0, 0, 0, 1, 2]).buffer)).toThrow(
      "snapshot length past end of frame"
    );
    // Truncated before updateCount
    expect(() => decodeLoadYjsState(new Uint8Array([0, 0, 0, 0, 0, 1, 2]).buffer)).toThrow(
      "binary ipc: truncated frame"
    );
    // Truncated inside update length field
    expect(() =>
      decodeLoadYjsState(new Uint8Array([0, 0, 0, 0, 0, 1, 0, 0, 0, 2, 0]).buffer)
    ).toThrow("binary ipc: truncated frame");
    // Truncated inside update payload
    expect(() =>
      decodeLoadYjsState(new Uint8Array([0, 0, 0, 0, 0, 1, 0, 0, 0, 5, 0, 0, 0, 1]).buffer)
    ).toThrow("binary ipc: truncated frame");

    // Kpe boundaries
    expect(() => decodeStateVectorsFrame(new ArrayBuffer(0))).toThrow("binary ipc: truncated frame");
    expect(() => decodeStateVectorsFrame(new ArrayBuffer(3))).toThrow("binary ipc: truncated frame");
    // Truncated before docIdLen
    expect(() => decodeStateVectorsFrame(new Uint8Array([1, 0, 0, 0, 2]).buffer)).toThrow(
      "binary ipc: truncated frame"
    );
    // Truncated inside docId bytes
    expect(() =>
      decodeStateVectorsFrame(new Uint8Array([1, 0, 0, 0, 5, 0, 0, 0, 65, 66]).buffer)
    ).toThrow("binary ipc: truncated frame");
    // Truncated before svLen
    expect(() =>
      decodeStateVectorsFrame(new Uint8Array([1, 0, 0, 0, 2, 0, 0, 0, 65, 66, 1]).buffer)
    ).toThrow("binary ipc: truncated frame");
    // Truncated inside state vector payload
    expect(() =>
      decodeStateVectorsFrame(
        new Uint8Array([1, 0, 0, 0, 2, 0, 0, 0, 65, 66, 99, 0, 0, 0, 1]).buffer
      )
    ).toThrow("state vector past end of frame");
  });
});
