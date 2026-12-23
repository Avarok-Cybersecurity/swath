// bench/browser/results/*.jsonl (or the files given), summarised as a Markdown table per run.
// Usage: node bench/browser/summary.mjs [results.jsonl ...]
import { readFileSync, readdirSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { median, formatMs } from './lib/stats.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const given = process.argv.slice(2);
const files = given.length ? given
  : readdirSync(join(here, 'results')).filter((f) => f.endsWith('.jsonl')).map((f) => join(here, 'results', f));
const records = files.flatMap((f) => readFileSync(f, 'utf8').trim().split('\n').map((l) => JSON.parse(l)));
const kb = (n) => `${Math.round(n / 1024)} KB`;

/** One row per run, image and contender: medians of cold, start-up and warm, size, PSNR. */
export function summarise(all) {
  const rows = [];
  for (const runId of [...new Set(all.map((r) => r.runId))]) {
    const run = all.filter((r) => r.runId === runId);
    const size = Object.fromEntries(run.filter((r) => r.phase === 'size').map((r) => [r.contender, r]));
    for (const image of [...new Set(run.filter((r) => r.image).map((r) => r.image))]) {
      for (const contender of [...new Set(run.filter((r) => r.image === image).map((r) => r.contender))]) {
        const of = (phase) => run.filter((r) => r.image === image && r.contender === contender && r.phase === phase);
        const cold = of('cold');
        const warm = of('warm');
        const [check] = of('check');
        rows.push({ runId, browser: run[0].browser, image, contender, package: cold[0].package,
          version: cold[0].version, runs: warm.length,
          coldMs: median(cold.map((r) => r.coldMs)), startMs: median(cold.map((r) => r.startMs)),
          warmMs: median(warm.map((r) => r.runMs)), bytes: size[contender]?.bytes, gzipBytes: size[contender]?.gzipBytes,
          width: check.width, height: check.height, reference: check.reference,
          identical: check.identical, psnrDb: check.psnrDb });
      }
    }
  }
  return rows;
}

function table(rows) {
  const lines = ['| Image | Contender | Version | Cold (median) | of which start-up | Warm (median) | Payload (gzip) | Output | PSNR vs swath |',
    '|---|---|---|---|---|---|---|---|---|'];
  for (const r of rows) {
    const psnr = r.contender === r.reference ? '(reference)' : r.identical ? 'identical'
      : r.psnrDb === null ? 'size differs' : `${r.psnrDb.toFixed(1)} dB`;
    lines.push(`| ${r.image} | ${r.contender} | ${r.version} | ${formatMs(r.coldMs)} ms | ${formatMs(r.startMs)} ms `
      + `| ${formatMs(r.warmMs)} ms (n=${r.runs}) | ${kb(r.bytes)} (${kb(r.gzipBytes)}) | ${r.width}×${r.height} | ${psnr} |`);
  }
  return lines.join('\n');
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const rows = summarise(records);
  for (const runId of [...new Set(rows.map((r) => r.runId))]) {
    console.log(`\nRun ${runId} (${rows.find((r) => r.runId === runId).browser})\n`);
    console.log(table(rows.filter((r) => r.runId === runId)));
  }
}
