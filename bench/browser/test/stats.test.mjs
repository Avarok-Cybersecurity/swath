// The pure helpers the harness and the summary share.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { median, shuffled, psnrRgb, fitBox, formatMs } from '../lib/stats.mjs';

test('median of odd and even lists, input untouched', () => {
  const list = [5, 1, 3];
  assert.equal(median(list), 3);
  assert.deepEqual(list, [5, 1, 3]);
  assert.equal(median([4, 1, 3, 2]), 2.5);
  assert.throws(() => median([]));
});

test('shuffled is a permutation driven by the random source', () => {
  const items = ['a', 'b', 'c', 'd'];
  const seq = [0.9, 0.1, 0.5];
  const out = shuffled(items, () => seq.shift());
  assert.deepEqual([...out].sort(), items);
  assert.deepEqual(items, ['a', 'b', 'c', 'd']);
  assert.deepEqual(shuffled(items, () => 0.999), items);
});

test('psnrRgb: identical is Infinity, alpha ignored, one step error is 48.1 dB', () => {
  const a = new Uint8Array([10, 20, 30, 255, 40, 50, 60, 255]);
  assert.equal(psnrRgb(a, a.slice()), Infinity);
  const alpha = a.slice(); alpha[3] = 0;
  assert.equal(psnrRgb(a, alpha), Infinity);
  const b = a.map((v, i) => (i % 4 === 3 ? v : v + 1));
  assert.equal(psnrRgb(a, b).toFixed(1), '48.1');
  assert.throws(() => psnrRgb(a, a.subarray(0, 4)));
});

test('fitBox fits the long side and rounds the short one', () => {
  assert.deepEqual(fitBox(4032, 3024, 400), [400, 300]);
  assert.deepEqual(fitBox(5472, 3648, 400), [400, 267]);
  assert.deepEqual(fitBox(300, 900, 200), [67, 200]);
  assert.deepEqual(fitBox(10000, 1, 400), [400, 1]);
  assert.throws(() => fitBox(0, 10, 400));
});

test('formatMs keeps one decimal', () => {
  assert.equal(formatMs(39.25), '39.3');
});
