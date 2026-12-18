import assert from "node:assert/strict";
import { byteSpanToRange, positionAtUtf16 } from "../src/coordinates";

function byteOffset(text: string, utf16Index: number): number {
  return Buffer.byteLength(text.slice(0, utf16Index), "utf8");
}

describe("UTF-8 byte spans to UTF-16 ranges", () => {
  it("maps Chinese characters by UTF-8 bytes and UTF-16 units", () => {
    const text = "say 你好\n";
    const start = text.indexOf("你");
    const end = start + "你好".length;
    const range = byteSpanToRange(text, {
      start: byteOffset(text, start),
      end: byteOffset(text, end),
    });
    assert.deepEqual(range, {
      start: { line: 0, character: 4 },
      end: { line: 0, character: 6 },
    });
  });

  it("maps an emoji to two UTF-16 units and four UTF-8 bytes", () => {
    const text = "a😀b\n";
    const b = text.indexOf("b");
    const start = byteOffset(text, b);
    assert.equal(start, 5);
    assert.equal(text.length, 5);
    assert.deepEqual(byteSpanToRange(text, { start, end: start + 1 }), {
      start: { line: 0, character: 3 },
      end: { line: 0, character: 4 },
    });
  });

  it("handles CRLF as two bytes and two UTF-16 code units", () => {
    const text = "a\r\nb";
    assert.deepEqual(byteSpanToRange(text, { start: 1, end: 3 }), {
      start: { line: 0, character: 1 },
      end: { line: 1, character: 0 },
    });
    assert.deepEqual(byteSpanToRange(text, { start: 3, end: 4 }), {
      start: { line: 1, character: 0 },
      end: { line: 1, character: 1 },
    });
  });

  it("handles tabs, zero-width space, and EOF positions", () => {
    const text = "a\t\u200Bz";
    const z = text.indexOf("z");
    const start = byteOffset(text, z);
    assert.equal(start, 5);
    assert.deepEqual(byteSpanToRange(text, { start, end: start + 1 }), {
      start: { line: 0, character: 3 },
      end: { line: 0, character: 4 },
    });
    const end = byteOffset(text, text.length);
    assert.deepEqual(byteSpanToRange(text, { start: end, end }), {
      start: { line: 0, character: 4 },
      end: { line: 0, character: 4 },
    });
  });

  it("uses zero-based lines and UTF-16 characters after newlines", () => {
    const text = "第一行\nsecond 😀";
    const emoji = text.indexOf("😀");
    assert.deepEqual(positionAtUtf16(text, emoji), { line: 1, character: 7 });
    assert.deepEqual(positionAtUtf16(text, text.length), { line: 1, character: 9 });
  });

  it("rejects offsets inside a multibyte sequence or outside the snapshot", () => {
    const text = "你";
    assert.throws(() => byteSpanToRange(text, { start: 1, end: 3 }), RangeError);
    assert.throws(() => byteSpanToRange(text, { start: 0, end: 4 }), RangeError);
    assert.throws(() => byteSpanToRange(text, { start: 3, end: 1 }), RangeError);
    assert.throws(() => byteSpanToRange(text, { start: -1, end: 0 }), RangeError);
    assert.throws(() => positionAtUtf16(text, 2), RangeError);
  });
});
