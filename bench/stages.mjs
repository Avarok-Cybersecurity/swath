// The single-thread stage breakdown (docs/design/07-single-thread.md): swath and libvips, every
// workload on JPEG and PNG input, each stage timed on its own, then split into sub-stages by
// sampling profiles. Writes bench/results/<run>.jsonl, one line per
// fixture × input × workload × contender × stage (sub-stages as "<stage>/<part>").
// Usage: node bench/stages.mjs <run> [--fixtures=car-5472,phone-4032] [--processes=5]
//        [--reps=5] [--skip=timing,profile,codec] [--append]
// --append keeps the existing file (and takes the stage ms the splits scale from it), so a
// failed profiling step can be rerun alone: --append --skip=timing,profile.
// Needs the PNG fixtures (bench/make-png-fixtures.mjs), samply, tjbench (libjpeg-turbo) and the
// mozjpeg tools libvips links (/opt/homebrew/opt/mozjpeg), and the bench binary built with line
// tables for the profiles:
//   CARGO_TARGET_DIR=target/profile CARGO_PROFILE_RELEASE_DEBUG=line-tables-only
//   RUSTFLAGS="-L /opt/homebrew/lib" cargo build --release --manifest-path bench/Cargo.toml
import { execFileSync } from 'node:child_process';
import { appendFileSync, existsSync, mkdirSync, readFileSync, rmSync } from 'node:fs';
import os from 'node:os';

const ROOT = new URL('../', import.meta.url);
const path = (rel) => new URL(rel, ROOT).pathname;
const BIN = path('target/profile/release/swath-bench');
const SCRATCH = path('target/profile/stages/');
const MOZJPEG = '/opt/homebrew/opt/mozjpeg/bin';
const WORKLOADS = ['thumbnail-400', 'vips-bench', 'transcode'];
const INPUTS = { jpeg: (f) => f.file, png: (f) => f.png.file };

const [run, ...flags] = process.argv.slice(2);
if (!run) throw new Error('usage: node bench/stages.mjs <run> [--fixtures=a,b] [--processes=5] [--reps=5] [--skip=timing,profile,codec] [--append]');
const flag = (name, dflt) => flags.find((f) => f.startsWith(`--${name}=`))?.split('=')[1] ?? dflt;
const fixtureIds = flag('fixtures', 'car-5472,phone-4032').split(',');
const PROCESSES = Number(flag('processes', '5'));
const REPS = Number(flag('reps', '5'));
const skip = new Set(flag('skip', '').split(',').filter(Boolean));

const env = { ...process.env, SWATH_CONCURRENCY: '1', VIPS_CONCURRENCY: '1', RAYON_NUM_THREADS: '1' };
const fixtures = JSON.parse(readFileSync(path('bench/fixtures.json'), 'utf8')).fixtures
  .filter((f) => fixtureIds.includes(f.id));
const machine = {
  cpu: os.cpus()[0].model, cores: os.cpus().length, ramGB: Math.round(os.totalmem() / 2 ** 30),
  os: `${os.type()} ${os.release()}`, rustc: execFileSync('rustc', ['--version'], { encoding: 'utf8' }).trim(),
};
const median = (xs) => {
  const s = [...xs].sort((a, b) => a - b);
  return s.length % 2 ? s[(s.length - 1) / 2] : (s[s.length / 2 - 1] + s[s.length / 2]) / 2;
};
const round = (v) => Number(v.toFixed(3));
const shuffle = (xs) => xs.map((x) => [Math.random(), x]).sort((a, b) => a[0] - b[0]).map((p) => p[1]);
const load1 = () => round(os.loadavg()[0]);

mkdirSync(SCRATCH, { recursive: true });
const outFile = path(`bench/results/${run}.jsonl`);
const append = flags.includes('--append');
if (existsSync(outFile) && !append) rmSync(outFile);
const kept = append && existsSync(outFile)
  ? readFileSync(outFile, 'utf8').trim().split('\n').filter(Boolean).map((l) => JSON.parse(l)) : [];
const emit = (line) => appendFileSync(outFile, `${JSON.stringify({ run, threads: 1, ...line, ...machine })}\n`);

// 1. Stage timings: PROCESSES cold processes per cell, each the median of REPS timed calls.
const stageMs = new Map(); // `${fixture}|${input}|${workload}|${contender}|${stage}` -> ms
for (const r of kept) stageMs.set(`${r.fixture}|${r.input}|${r.workload}|${r.contender}|${r.stage}`, r.ms);
const cells = skip.has('timing') ? [] : fixtures.flatMap((f) => Object.keys(INPUTS).flatMap((input) =>
  WORKLOADS.flatMap((w) => ['swath', 'libvips'].map((c) => ({ f, input, w, c })))));
for (const { f, input, w, c } of shuffle(cells)) {
  const load = load1();
  const perStage = new Map();
  for (let p = 0; p < PROCESSES; p += 1) {
    const out = execFileSync(BIN, ['stages', c, w, path(`bench/fixtures/${INPUTS[input](f)}`), String(REPS)], { encoding: 'utf8', env });
    for (const r of out.trim().split('\n').map((l) => JSON.parse(l))) {
      const e = perStage.get(r.stage) ?? { medians: [], outBytes: r.outBytes };
      e.medians.push(median(r.samplesMs));
      perStage.set(r.stage, e);
    }
  }
  for (const [stage, e] of perStage) {
    const ms = round(median(e.medians));
    stageMs.set(`${f.id}|${input}|${w}|${c}|${stage}`, ms);
    emit({ fixture: f.id, input, workload: w, contender: c, stage, ms, processMediansMs: e.medians.map(round), outBytes: e.outBytes, load1: load, method: 'stage timed alone, in-memory to in-memory' });
  }
  console.log(`${f.id} ${input} ${w} ${c}: ${[...perStage].map(([s, e]) => `${s} ${round(median(e.medians))}`).join(', ')} (load ${load})`);
}

// 2. swath sub-stages: sample one stage at a time, split the samples by source file.
const PROFILED = [
  ['transcode', 'jpeg', 'decode'], ['transcode', 'jpeg', 'encode'],
  ['transcode', 'png', 'decode'], ['transcode', 'png', 'encode'],
  ['thumbnail-400', 'jpeg', 'shrink-on-load'], ['thumbnail-400', 'png', 'resample'],
  ['vips-bench', 'jpeg', 'resample'], ['vips-bench', 'jpeg', 'sharpen'], ['vips-bench', 'jpeg', 'encode'],
];
const split = (args) => JSON.parse(execFileSync('node', [path('bench/split-profile.mjs'), ...args, '--top=8'], { encoding: 'utf8' }));
function emitSplit(f, input, w, c, stage, s, method) {
  const total = stageMs.get(`${f.id}|${input}|${w}|${c}|${stage}`);
  for (const [part, share] of Object.entries(s.split)) {
    emit({ fixture: f.id, input, workload: w, contender: c, stage: `${stage}/${part}`, share, ms: total === undefined ? null : round(share * total), samples: s.samples, load1: load1(), method });
  }
}
if (!skip.has('profile')) {
  for (const f of fixtures) {
    for (const [w, input, stage] of PROFILED) {
      const prof = `${SCRATCH}${f.id}-${input}-${w}-${stage}.json`;
      const stderr = `${SCRATCH}window.txt`;
      execFileSync('sh', ['-c', `samply record --save-only --unstable-presymbolicate -r 4000 -o "$0" -- "$1" stages swath "$2" "$3" 10 "$4" >/dev/null 2>"$5"`,
        prof, BIN, w, path(`bench/fixtures/${INPUTS[input](f)}`), stage, stderr], { env });
      const win = readFileSync(stderr, 'utf8').match(/"window":\[([^\]]+)\]/)[1];
      emitSplit(f, input, w, 'swath', stage, split([prof, `--window=${win}`]), 'share of samply samples (4 kHz) in the timed window × stage ms');
      rmSync(prof); rmSync(prof.replace(/\.json$/, '.syms.json'));
    }
  }
}

// 3. libjpeg codec-only references: libjpeg-turbo's tjbench (in memory, one thread), and the
//    sub-stage shares of the mozjpeg libjpeg that libvips links, applied to libvips' stage ms.
if (!skip.has('codec')) {
  const tj = (args) => {
    const out = execFileSync('tjbench', [...args, '-benchtime', '3', '-warmup', '1', '-nowrite', '-pixelformat', 'rgb', '-quiet'], { encoding: 'utf8' });
    const row = out.trim().split('\n').filter((l) => /^RGB/.test(l)).at(-1).trim().split(/\s+/);
    return row;
  };
  const tjVersion = execFileSync('sh', ['-c', 'djpeg -version 2>&1'], { encoding: 'utf8' }).trim();
  for (const f of fixtures) {
    const jpg = path(`bench/fixtures/${f.file}`);
    const ppm = `${SCRATCH}${f.id}.ppm`;
    execFileSync('vips', ['copy', jpg, ppm]);
    const mpix = (f.width * f.height) / 1e6;
    const dec = tj([jpg]);
    const dec8 = tj([jpg, '-scale', '1/8']);
    const enc = tj([ppm, '75', '-subsamp', '420', '-componly']);
    const ref = (stage, perf, note) => emit({ fixture: f.id, input: 'jpeg', workload: 'codec', contender: 'libjpeg-turbo', version: tjVersion, stage, ms: round((mpix / Number(perf)) * 1e3), load1: load1(), method: `tjbench ${note}` });
    ref('decode', dec.at(-1), 'decompression, RGB, full size');
    ref('shrink-on-load-8', dec8.at(-1), 'decompression at scale 1/8 (Mpixels/s of the source)');
    ref('encode', enc.at(-3), 'compression Q75 4:2:0 from RGB');
    // mozjpeg (libvips' libjpeg) shares, profiled through its own command-line tools.
    for (const [tool, args, stage, workloads] of [
      ['djpeg', ['-outfile', '/dev/null', jpg], 'decode', WORKLOADS],
      ['djpeg', ['-scale', '1/8', '-outfile', '/dev/null', jpg], 'shrink-on-load', ['thumbnail-400']],
      ['cjpeg', ['-revert', '-quality', '75', '-sample', '2x2', '-outfile', '/dev/null', ppm], 'encode', ['transcode', 'vips-bench']],
    ]) {
      const prof = `${SCRATCH}moz-${tool}.json`;
      const loop = `for i in 1 2 3 4 5 6 7 8 9 10; do "${MOZJPEG}/${tool}" ${args.map((a) => `"${a}"`).join(' ')}; done`;
      const record = () => execFileSync('samply', ['record', '--save-only', '--unstable-presymbolicate', '-r', '4000', '-o', prof, '--', 'sh', '-c', loop], { stdio: 'ignore' });
      try { record(); } catch { record(); } // samply occasionally exits 101 on short processes
      const s = split([prof, `--process=${tool}`]);
      // The tool's own file reading/writing is not part of libvips' work: renormalise without it.
      const io = s.split['tool-file-io'] ?? 0;
      delete s.split['tool-file-io'];
      for (const k of Object.keys(s.split)) s.split[k] = round(s.split[k] / (1 - io));
      for (const w of workloads) emitSplit(f, 'jpeg', w, 'libvips', stage, s, `share of samply samples of mozjpeg ${tool} ${args.slice(0, -1).join(' ')} × libvips stage ms`);
      rmSync(prof); rmSync(prof.replace(/\.json$/, '.syms.json'));
    }
    rmSync(ppm);
  }
}
console.log(`wrote ${outFile}`);
