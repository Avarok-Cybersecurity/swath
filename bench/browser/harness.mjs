// Page side of the browser benchmark. Each contender runs in its own module Web Worker; one
// worker works at a time, in a fresh random order every round.
import { shuffled, psnrRgb } from '/lib/stats.mjs';

const call = (worker, bytes, size, quality, keep) => new Promise((resolve, reject) => {
  worker.onmessage = ({ data }) => (data.error ? reject(new Error(data.error)) : resolve(data));
  worker.onerror = (e) => reject(new Error(e.message || 'worker failed to start'));
  const copy = bytes.slice().buffer;
  worker.postMessage({ bytes: copy, size, quality, keep }, [copy]);
});
const spawn = (url) => new Worker(url, { type: 'module' });

// Cold: from `new Worker()` to the first JPEG back: worker start, library download (served
// no-store), compile, start-up, one thumbnail.
async function cold(url, bytes, size, quality) {
  const t0 = performance.now();
  const worker = spawn(url);
  const r = await call(worker, bytes, size, quality, false);
  const coldMs = performance.now() - t0;
  worker.terminate();
  return { coldMs, startMs: r.startMs, runMs: r.runMs, outBytes: r.outBytes };
}

async function rgbaOf(jpeg) {
  const bitmap = await createImageBitmap(new Blob([jpeg], { type: 'image/jpeg' }),
    { colorSpaceConversion: 'none', premultiplyAlpha: 'none' });
  const canvas = new OffscreenCanvas(bitmap.width, bitmap.height);
  const ctx = canvas.getContext('2d');
  ctx.drawImage(bitmap, 0, 0);
  return { width: bitmap.width, height: bitmap.height,
    rgba: ctx.getImageData(0, 0, bitmap.width, bitmap.height).data };
}

// contenders: { name: workerUrl }. The first name is the PSNR reference.
window.bench = async ({ imageUrl, contenders, rounds, size, quality }) => {
  const bytes = new Uint8Array(await (await fetch(imageUrl)).arrayBuffer());
  const names = Object.keys(contenders);
  const records = [];
  for (let round = 1; round <= rounds; round++) {
    for (const name of shuffled(names, Math.random)) {
      records.push({ phase: 'cold', round, contender: name, ...await cold(contenders[name], bytes, size, quality) });
    }
  }
  const workers = Object.fromEntries(names.map((n) => [n, spawn(contenders[n])]));
  for (const name of shuffled(names, Math.random)) await call(workers[name], bytes, size, quality, false); // warm-up
  for (let round = 1; round <= rounds; round++) {
    for (const name of shuffled(names, Math.random)) {
      const r = await call(workers[name], bytes, size, quality, false);
      records.push({ phase: 'warm', round, contender: name, runMs: r.runMs, outBytes: r.outBytes });
    }
  }
  const decoded = {};
  for (const name of names) decoded[name] = await rgbaOf((await call(workers[name], bytes, size, quality, true)).jpeg);
  Object.values(workers).forEach((w) => w.terminate());
  const ref = decoded[names[0]];
  for (const name of names) {
    const d = decoded[name];
    const sameSize = d.width === ref.width && d.height === ref.height;
    const db = sameSize ? psnrRgb(ref.rgba, d.rgba) : null;
    records.push({ phase: 'check', contender: name, reference: names[0], width: d.width, height: d.height,
      sameSize, identical: db === Infinity, psnrDb: Number.isFinite(db) ? db : null });
  }
  return { records, crossOriginIsolated: self.crossOriginIsolated, hardwareConcurrency: navigator.hardwareConcurrency };
};

window.ready = true;
