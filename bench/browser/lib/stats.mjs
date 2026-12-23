// Pure helpers shared by the browser harness, the summary and their tests. No I/O.

/** Median of a non-empty list of numbers. */
export function median(values) {
  if (values.length === 0) throw new Error('median of nothing');
  const s = [...values].sort((a, b) => a - b);
  const mid = s.length >> 1;
  return s.length % 2 ? s[mid] : (s[mid - 1] + s[mid]) / 2;
}

/** A Fisher-Yates shuffle of a copy of `items`, drawing from `random` (a () => [0, 1) source). */
export function shuffled(items, random) {
  const out = [...items];
  for (let i = out.length - 1; i > 0; i--) {
    const j = Math.floor(random() * (i + 1));
    [out[i], out[j]] = [out[j], out[i]];
  }
  return out;
}

/** PSNR in dB over the RGB channels of two RGBA8 buffers of the same size; Infinity if equal. */
export function psnrRgb(a, b) {
  if (a.length !== b.length || a.length % 4 !== 0) throw new Error('RGBA buffers differ in size');
  let sum = 0;
  for (let i = 0; i < a.length; i += 4) {
    for (let c = 0; c < 3; c++) {
      const d = a[i + c] - b[i + c];
      sum += d * d;
    }
  }
  if (sum === 0) return Infinity;
  const mse = sum / ((a.length / 4) * 3);
  return 10 * Math.log10((255 * 255) / mse);
}

/** The size of a `width × height` image fitted into a `box × box` square, as thumbnails round. */
export function fitBox(width, height, box) {
  if (!(width > 0 && height > 0 && box > 0)) throw new Error('fitBox needs positive sizes');
  return width >= height
    ? [box, Math.max(1, Math.round((height * box) / width))]
    : [Math.max(1, Math.round((width * box) / height)), box];
}

/** Milliseconds to one decimal place, as text. */
export function formatMs(ms) {
  return ms.toFixed(1);
}
