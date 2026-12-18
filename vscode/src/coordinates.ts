import type { ByteSpan } from "./protocol";

export interface Position {
  line: number;
  character: number;
}

export interface Range {
  start: Position;
  end: Position;
}

/**
 * Maps every UTF-8 byte boundary of `text` to its UTF-16 code-unit offset.
 * Entries inside a multi-byte sequence are -1 and are rejected by lookup.
 */
export function buildByteToUtf16(text: string): Int32Array {
  const byteLength = Buffer.byteLength(text, "utf8");
  const map = new Int32Array(byteLength + 1);
  map.fill(-1);
  map[0] = 0;
  let byteOffset = 0;
  let utf16Offset = 0;
  for (let index = 0; index < text.length; ) {
    const codePoint = text.codePointAt(index);
    if (codePoint === undefined) {
      break;
    }
    const units = codePoint > 0xffff ? 2 : 1;
    const bytes = codePoint <= 0x7f ? 1 : codePoint <= 0x7ff ? 2 : codePoint <= 0xffff ? 3 : 4;
    byteOffset += bytes;
    utf16Offset += units;
    map[byteOffset] = utf16Offset;
    index += units;
  }
  if (byteOffset !== byteLength) {
    throw new RangeError("UTF-8 length mapping mismatch");
  }
  return map;
}

export function positionAtUtf16(text: string, offset: number): Position {
  if (!Number.isInteger(offset) || offset < 0 || offset > text.length) {
    throw new RangeError(`UTF-16 offset ${offset} is outside the snapshot`);
  }
  let line = 0;
  let character = 0;
  for (let index = 0; index < offset; index += 1) {
    if (text.charCodeAt(index) === 10) {
      line += 1;
      character = 0;
    } else {
      character += 1;
    }
  }
  return { line, character };
}

export function byteSpanToRange(text: string, span: ByteSpan): Range {
  if (!Number.isInteger(span.start) || !Number.isInteger(span.end) || span.start < 0 || span.start > span.end) {
    throw new RangeError("byte span must be an ordered non-negative range");
  }
  const map = buildByteToUtf16(text);
  const utf16At = (byteOffset: number): number => {
    if (byteOffset >= map.length) {
      throw new RangeError(`byte offset ${byteOffset} is outside the snapshot (${map.length - 1} bytes)`);
    }
    const value = map[byteOffset];
    if (value < 0) {
      throw new RangeError(`byte offset ${byteOffset} is not on a UTF-8 code point boundary`);
    }
    return value;
  };
  return {
    start: positionAtUtf16(text, utf16At(span.start)),
    end: positionAtUtf16(text, utf16At(span.end)),
  };
}
