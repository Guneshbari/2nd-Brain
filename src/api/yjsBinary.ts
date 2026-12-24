/**
 * Binary Yjs IPC Wire Protocol — exact port of original Agent Brain 0.1.127
 * helpers recovered from `index-DmslMJJJ.js`:
 *   - `G1`  -> `encodeG1Frame`
 *   - `Gpe` -> `decodeYjsStateFrame`
 *   - `Tme` -> `decodeLastUpdateId`
 *   - `Kpe` -> `decodeStateVectorsFrame`
 *
 * Includes explicit bounds checks before every `DataView` read so malformed
 * frames fail with deterministic `"binary ipc: ..."` errors instead of
 * native `RangeError`s.
 */

export const LAST_UPDATE_TRAILER_BYTES = 9;

export interface DecodedYjsState {
  snapshot: Uint8Array | null;
  updates: Uint8Array[];
  updateCount: number;
  lastUpdateId: number | undefined;
}

export interface StateVectorEntry {
  docId: string;
  stateVector: Uint8Array;
}

/** Exact port of `G1(meta, ...chunks)`. */
export function encodeG1Frame(meta: unknown, ...chunks: Uint8Array[]): Uint8Array {
  const metaBytes = new TextEncoder().encode(JSON.stringify(meta));
  const payloadLen = chunks.reduce((acc, c) => acc + c.byteLength, 0);
  const frame = new Uint8Array(4 + metaBytes.byteLength + payloadLen);
  new DataView(frame.buffer).setUint32(0, metaBytes.byteLength, true);
  frame.set(metaBytes, 4);
  let offset = 4 + metaBytes.byteLength;
  for (const chunk of chunks) {
    frame.set(chunk, offset);
    offset += chunk.byteLength;
  }
  return frame;
}

/** Bounds-checked port of `Gpe(buf)`. */
export function decodeYjsStateFrame(buf: ArrayBuffer): Omit<DecodedYjsState, "lastUpdateId"> {
  if (buf.byteLength < 5) {
    throw new Error("binary ipc: truncated frame");
  }
  const view = new DataView(buf);
  let offset = 0;
  const hasSnapshot = view.getUint8(offset) === 1;
  offset += 1;
  const snapLen = view.getUint32(offset, true);
  offset += 4;
  if (offset + snapLen > buf.byteLength) {
    throw new Error("binary ipc: snapshot length past end of frame");
  }
  const snapshot = hasSnapshot ? new Uint8Array(buf, offset, snapLen) : null;
  offset += snapLen;

  if (offset + 4 > buf.byteLength) {
    throw new Error("binary ipc: truncated frame");
  }
  const updateCount = view.getUint32(offset, true);
  offset += 4;
  const updates = new Array<Uint8Array>(updateCount);
  for (let i = 0; i < updateCount; i++) {
    if (offset + 4 > buf.byteLength) {
      throw new Error("binary ipc: truncated frame");
    }
    const len = view.getUint32(offset, true);
    offset += 4;
    if (offset + len > buf.byteLength) {
      throw new Error("binary ipc: truncated frame");
    }
    updates[i] = new Uint8Array(buf, offset, len);
    offset += len;
  }
  return { snapshot, updates, updateCount };
}

/** Exact port of `Tme(buf)` (9-byte trailer: `[u8 has_id][i64_le id]`). */
export function decodeLastUpdateId(buf: ArrayBuffer): number | undefined {
  if (buf.byteLength < LAST_UPDATE_TRAILER_BYTES) return undefined;
  const view = new DataView(buf, buf.byteLength - LAST_UPDATE_TRAILER_BYTES);
  if (view.getUint8(0) === 1) {
    return Number(view.getBigInt64(1, true));
  }
  return undefined;
}

/** Combined `load_yjs_state` decoder (`{ ...Gpe(n), lastUpdateId: Tme(n) }`). */
export function decodeLoadYjsState(buf: ArrayBuffer): DecodedYjsState {
  return {
    ...decodeYjsStateFrame(buf),
    lastUpdateId: decodeLastUpdateId(buf),
  };
}

/** Bounds-checked port of `Kpe(buf)`. */
export function decodeStateVectorsFrame(buf: ArrayBuffer): StateVectorEntry[] {
  if (buf.byteLength < 4) {
    throw new Error("binary ipc: truncated frame");
  }
  const view = new DataView(buf);
  const decoder = new TextDecoder();
  let offset = 0;
  const count = view.getUint32(offset, true);
  offset += 4;
  const out = new Array<StateVectorEntry>(count);
  for (let i = 0; i < count; i++) {
    if (offset + 4 > buf.byteLength) {
      throw new Error("binary ipc: truncated frame");
    }
    const idLen = view.getUint32(offset, true);
    offset += 4;
    if (offset + idLen > buf.byteLength) {
      throw new Error("binary ipc: truncated frame");
    }
    const docId = decoder.decode(new Uint8Array(buf, offset, idLen));
    offset += idLen;
    if (offset + 4 > buf.byteLength) {
      throw new Error("binary ipc: truncated frame");
    }
    const svLen = view.getUint32(offset, true);
    offset += 4;
    if (offset + svLen > buf.byteLength) {
      throw new Error("binary ipc: state vector past end of frame");
    }
    out[i] = { docId, stateVector: new Uint8Array(buf, offset, svLen) };
    offset += svLen;
  }
  return out;
}
