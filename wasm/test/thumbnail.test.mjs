// The browser build, run in Node: a valid JPEG of the right size comes out, bad input throws.
// Needs wasm/pkg/ (wasm/build.sh simd). Run from the repository root: node --test wasm/test/*.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { deflateSync, crc32 } from 'node:zlib';
import { initSync, thumbnail } from '../pkg/swath_wasm.js';

initSync({ module: readFileSync(new URL('../pkg/swath_wasm_bg.wasm', import.meta.url)) });

// An 8-bit RGB PNG of a smooth gradient, built here so the test needs no image file.
function png(width, height) {
  const raw = Buffer.alloc((width * 3 + 1) * height);
  for (let y = 0; y < height; y++) {
    const row = y * (width * 3 + 1);
    for (let x = 0; x < width; x++) {
      raw.set([(x * 255) / width, (y * 255) / height, 128], row + 1 + x * 3);
    }
  }
  const chunk = (type, data) => {
    const body = Buffer.concat([Buffer.from(type, 'latin1'), data]);
    const len = Buffer.alloc(4); len.writeUInt32BE(data.length);
    const crc = Buffer.alloc(4); crc.writeUInt32BE(crc32(body));
    return Buffer.concat([len, body, crc]);
  };
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0); ihdr.writeUInt32BE(height, 4); ihdr.set([8, 2, 0, 0, 0], 8);
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ihdr),
    chunk('IDAT', deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}

// Width, height and component count from the first SOFn marker; markers walked by length.
function jpegFrame(bytes) {
  assert.deepEqual([...bytes.subarray(0, 2)], [0xff, 0xd8], 'starts with SOI');
  assert.deepEqual([...bytes.subarray(-2)], [0xff, 0xd9], 'ends with EOI');
  for (let i = 2; i + 4 <= bytes.length;) {
    assert.equal(bytes[i], 0xff, `marker at ${i}`);
    const marker = bytes[i + 1];
    const length = (bytes[i + 2] << 8) | bytes[i + 3];
    if (marker >= 0xc0 && marker <= 0xcf && ![0xc4, 0xc8, 0xcc].includes(marker)) {
      return { marker, height: (bytes[i + 5] << 8) | bytes[i + 6],
        width: (bytes[i + 7] << 8) | bytes[i + 8], components: bytes[i + 9] };
    }
    i += 2 + length;
  }
  throw new Error('no SOF marker');
}

test('a landscape PNG thumbnails into a 400 px box as a baseline JPEG', () => {
  const out = thumbnail(png(800, 600), 400, 75);
  assert.ok(out instanceof Uint8Array);
  assert.deepEqual(jpegFrame(out), { marker: 0xc0, width: 400, height: 300, components: 3 });
});

test('a portrait PNG is bounded by its height', () => {
  assert.deepEqual(jpegFrame(thumbnail(png(300, 900), 200, 90)),
    { marker: 0xc0, width: 67, height: 200, components: 3 });
});

test('its own JPEG output thumbnails again (the decoder accepts the encoder)', () => {
  const once = thumbnail(png(1000, 500), 500, 75);
  assert.deepEqual(jpegFrame(thumbnail(once, 100, 75)), { marker: 0xc0, width: 100, height: 50, components: 3 });
});

test('bytes that are no image throw instead of returning', () => {
  assert.throws(() => thumbnail(new Uint8Array([1, 2, 3, 4, 5, 6, 7, 8]), 400, 75));
  assert.throws(() => thumbnail(Uint8Array.of(0xff, 0xd8, 0xff, 0xc0, 0, 2), 400, 75));
});

test('a zero size is refused', () => {
  assert.throws(() => thumbnail(png(64, 64), 0, 75));
});
