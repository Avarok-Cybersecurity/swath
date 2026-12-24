// Loads benchmark JSON lines and reduces them to cells. The single source for the README tables,
// the charts and every number quoted elsewhere.
import { readFileSync } from 'node:fs';

export function loadRecords(file) {
  const records = readFileSync(file, 'utf8')
    .split('\n')
    .filter((line) => line.trim() !== '')
    .map((line) => JSON.parse(line));
  if (records.length === 0) throw new Error(`${file} has no records`);
  const machines = new Set(records.map((r) => `${r.cpu}, ${r.cores} cores, ${r.ramGB} GB, ${r.os}, ${r.rustc}`));
  if (machines.size !== 1) throw new Error(`${file} mixes machines: ${[...machines].join(' | ')}`);
  const loads = records.map((r) => r.load1);
  return { records, machine: [...machines][0], load: [Math.min(...loads), Math.max(...loads)] };
}

/** The median ms of one cell (already a median of process medians), or null if unmeasured. */
export function cell(records, workload, fixture, contender) {
  const hits = records.filter((r) => r.workload === workload && r.fixture === fixture && r.contender === contender);
  if (hits.length > 1) throw new Error(`duplicate cell ${workload}/${fixture}/${contender}`);
  return hits.length === 1 ? hits[0].ms : null;
}

/** The version string recorded for a contender (one per file). */
export function version(records, contender) {
  const v = new Set(records.filter((r) => r.contender === contender).map((r) => r.version));
  if (v.size !== 1) throw new Error(`${contender}: ${v.size} versions recorded`);
  return [...v][0];
}

export const fmtMs = (v) => (v === null ? '–' : `${v.toFixed(v >= 100 ? 0 : v >= 10 ? 1 : 2)} ms`);
export const fmtRatio = (ours, theirs, digits) => (ours === null || theirs === null ? "–" : `${(theirs / ours).toFixed(digits)}×`);
