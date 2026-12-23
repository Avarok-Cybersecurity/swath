// Runs every benchmark cell as five cold processes in random order and writes one JSON line per
// cell to bench/results/<run>.jsonl. Usage:
//   node bench/drive.mjs <run-name> [--threads=1] [--inputs=jpeg,png] [--contenders=swath,libvips]
// Every fixture is run from its JPEG and from the PNG derived from it; a PNG cell's fixture is
// "<id>-png" (so JPEG-only charts never see it) and every line says its "input".
// Needs bench/fixtures (node bench/fetch-fixtures.mjs, then node bench/make-png-fixtures.mjs)
// and the release build:
//   CARGO_TARGET_DIR=target/bench RUSTFLAGS="-L /opt/homebrew/lib" cargo build --release
//     --manifest-path bench/Cargo.toml
import { execFileSync } from 'node:child_process';
import { appendFileSync, mkdirSync, readFileSync, existsSync, rmSync } from 'node:fs';
import os from 'node:os';

const ROOT = new URL('../', import.meta.url);
const BIN = new URL('target/bench/release/swath-bench', ROOT).pathname;
const PROCESSES = 5;
const ITERATIONS = 5;
const ALL_CONTENDERS = ['swath', 'libvips', 'fast_image_resize', 'image'];
const WORKLOADS = ['thumbnail-400', 'vips-bench', 'transcode'];

const [run, ...flags] = process.argv.slice(2);
if (!run) throw new Error('usage: node bench/drive.mjs <run-name> [--threads=1]');
const threadsFlag = flags.find((f) => f.startsWith('--threads='));
const threads = threadsFlag ? Number(threadsFlag.split('=')[1]) : null;
const inputs = (flags.find((f) => f.startsWith('--inputs='))?.split('=')[1] ?? 'jpeg,png').split(',');
const CONTENDERS = (flags.find((f) => f.startsWith('--contenders='))?.split('=')[1] ?? ALL_CONTENDERS.join(',')).split(',');
for (const c of CONTENDERS) if (!ALL_CONTENDERS.includes(c)) throw new Error(`unknown contender ${c}`);
const INPUTS = {
  jpeg: (f) => ({ fixture: f.id, file: f.file }),
  png: (f) => ({ fixture: `${f.id}-png`, file: f.png.file }),
};
for (const i of inputs) if (!INPUTS[i]) throw new Error(`unknown input ${i} (jpeg, png)`);

const fixtures = JSON.parse(readFileSync(new URL('bench/fixtures.json', ROOT), 'utf8')).fixtures;
const lockVersion = (name) => {
  const lock = readFileSync(new URL('bench/Cargo.lock', ROOT), 'utf8');
  const m = lock.match(new RegExp(`name = "${name}"\\nversion = "([^"]+)"`));
  if (!m) throw new Error(`${name} not in bench/Cargo.lock`);
  return m[1];
};
const vipsVersion = execFileSync('vips', ['--version'], { encoding: 'utf8' }).trim();
const versions = {
  swath: lockVersion('swath'),
  libvips: `${vipsVersion} (libvips crate ${lockVersion('libvips')})`,
  fast_image_resize: `${lockVersion('fast_image_resize')} + image ${lockVersion('image')}`,
  image: lockVersion('image'),
};
const machine = {
  cpu: os.cpus()[0].model,
  cores: os.cpus().length,
  ramGB: Math.round(os.totalmem() / 2 ** 30),
  os: `${os.type()} ${os.release()}`,
  rustc: execFileSync('rustc', ['--version'], { encoding: 'utf8' }).trim(),
};
const env = { ...process.env };
if (threads !== null) {
  env.SWATH_CONCURRENCY = String(threads);
  env.VIPS_CONCURRENCY = String(threads);
  env.RAYON_NUM_THREADS = String(threads);
}

const median = (xs) => {
  const s = [...xs].sort((a, b) => a - b);
  return s.length % 2 ? s[(s.length - 1) / 2] : (s[s.length / 2 - 1] + s[s.length / 2]) / 2;
};
const shuffle = (xs) => xs.map((x) => [Math.random(), x]).sort((a, b) => a[0] - b[0]).map((p) => p[1]);

const outDir = new URL('bench/results/', ROOT);
mkdirSync(outDir, { recursive: true });
const outFile = new URL(`${run}.jsonl`, outDir);
if (existsSync(outFile)) rmSync(outFile);

const cells = fixtures.flatMap((f) => inputs.flatMap((input) =>
  WORKLOADS.flatMap((w) => CONTENDERS.map((c) => ({ f, input, w, c })))));
for (const { f, input: format, w, c } of shuffle(cells)) {
  const load = os.loadavg()[0];
  const { fixture, file } = INPUTS[format](f);
  const input = new URL(`bench/fixtures/${file}`, ROOT).pathname;
  const perProcess = [];
  let outBytes = 0;
  for (let p = 0; p < PROCESSES; p += 1) {
    const out = execFileSync(BIN, [c, w, input, String(ITERATIONS)], { encoding: 'utf8', env });
    const r = JSON.parse(out);
    perProcess.push(median(r.samplesMs));
    outBytes = r.outBytes;
  }
  const line = {
    run, date: new Date().toISOString().slice(0, 10), workload: w, fixture, input: format,
    contender: c, version: versions[c], threads: threads ?? 'default',
    ms: Number(median(perProcess).toFixed(3)), processMediansMs: perProcess,
    outBytes, load1: Number(load.toFixed(2)), ...machine,
  };
  appendFileSync(outFile, `${JSON.stringify(line)}\n`);
  console.log(`${w} ${fixture} ${c}: ${line.ms} ms (load ${line.load1})`);
}
