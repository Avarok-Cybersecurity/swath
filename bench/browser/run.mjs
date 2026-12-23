// Browser benchmark: swath (wasm) against wasm-vips and photon in Chromium, through Playwright.
// Usage (from the repository root, after wasm/build.sh simd, node bench/fetch-fixtures.mjs and
// npm ci --prefix bench/browser):  node bench/browser/run.mjs [rounds]
// Appends one JSON object per measurement to bench/browser/results/<date>-<machine>.jsonl.
import { createServer } from 'node:http';
import { readFileSync, appendFileSync, statSync, existsSync } from 'node:fs';
import { gzipSync } from 'node:zlib';
import { join, dirname, extname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';
import os from 'node:os';
import { chromium } from 'playwright';

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, '../..');
const rounds = Number(process.argv[2] ?? 9);
if (!(rounds >= 7)) throw new Error('at least 7 rounds');
const SIZE = 400;
const QUALITY = 75;
const IMAGES = ['phone-4032.jpg', 'car-5472.jpg'];

const pkgVersion = (dir) => JSON.parse(readFileSync(join(here, 'node_modules', dir, 'package.json'), 'utf8')).version;
const swathVersion = readFileSync(join(root, 'Cargo.toml'), 'utf8').match(/^version = "(.+)"$/m)[1];
const swathBuild = JSON.parse(readFileSync(join(root, 'wasm/pkg/build.json'), 'utf8'));

const mounts = {
  '/lib/swath/': join(root, 'wasm/pkg/'),
  '/lib/wasm-vips/': join(here, 'node_modules/wasm-vips/lib/'),
  '/lib/photon/': join(here, 'node_modules/@silvia-odwyer/photon/'),
  '/workers/': join(here, 'workers/'),
  '/images/': join(root, 'bench/fixtures/'),
};
const singles = { '/harness.html': 'harness.html', '/harness.mjs': 'harness.mjs', '/lib/stats.mjs': 'lib/stats.mjs' };
function fileFor(path) {
  if (singles[path]) return join(here, singles[path]);
  for (const [prefix, dir] of Object.entries(mounts)) {
    const rest = path.startsWith(prefix) ? path.slice(prefix.length) : null;
    if (rest !== null && /^[\w.-]+$/.test(rest) && !rest.startsWith('.')) return join(dir, rest);
  }
  return null;
}
const types = { '.html': 'text/html', '.mjs': 'text/javascript', '.js': 'text/javascript',
  '.wasm': 'application/wasm', '.jpg': 'image/jpeg' };
const server = createServer((req, res) => {
  const file = fileFor(new URL(req.url, 'http://x').pathname);
  if (!file || !existsSync(file)) { res.writeHead(404).end(); return; }
  res.writeHead(200, {
    'content-type': types[extname(file)] ?? 'application/octet-stream',
    // no-store: every cold run downloads and compiles the library again.
    'cache-control': 'no-store',
    // Cross-origin isolation, which wasm-vips' threads (SharedArrayBuffer) need. Served to every
    // contender alike.
    'cross-origin-opener-policy': 'same-origin',
    'cross-origin-embedder-policy': 'require-corp',
    'cross-origin-resource-policy': 'same-origin',
  });
  res.end(readFileSync(file));
}).listen(0, '127.0.0.1');
await new Promise((r) => server.once('listening', r));
const origin = `http://127.0.0.1:${server.address().port}`;

const contenders = {
  swath: '/workers/swath.mjs',
  'wasm-vips': '/workers/wasm-vips.mjs',
  'wasm-vips-1thread': '/workers/wasm-vips.mjs?concurrency=1',
  photon: '/workers/photon.mjs',
};
const packages = {
  swath: { package: 'swath', version: swathVersion, build: swathBuild.build },
  'wasm-vips': { package: 'wasm-vips', version: pkgVersion('wasm-vips'), concurrency: 'default' },
  'wasm-vips-1thread': { package: 'wasm-vips', version: pkgVersion('wasm-vips'), concurrency: 1 },
  photon: { package: '@silvia-odwyer/photon', version: pkgVersion('@silvia-odwyer/photon'), filter: 'Lanczos3' },
};
const payloadFiles = {
  swath: ['/lib/swath/swath_wasm.js', '/lib/swath/swath_wasm_bg.wasm', '/workers/swath.mjs', '/workers/shell.mjs'],
  'wasm-vips': ['/lib/wasm-vips/vips-es6.js', '/lib/wasm-vips/vips.wasm', '/workers/wasm-vips.mjs', '/workers/shell.mjs'],
  photon: ['/lib/photon/photon_rs.js', '/lib/photon/photon_rs_bg.wasm', '/workers/photon.mjs', '/workers/shell.mjs', '/lib/stats.mjs'],
};
payloadFiles['wasm-vips-1thread'] = payloadFiles['wasm-vips'];

const tool = (cmd, args) => { try { return execFileSync(cmd, args, { encoding: 'utf8' }).trim(); } catch { return null; } };
const browser = await chromium.launch();
const runId = new Date().toISOString();
const cpu = os.cpus()[0].model;
const machine = cpu.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '');
const env = {
  runId, browser: `Chromium ${browser.version()}`, playwright: pkgVersion('playwright'), cpu,
  cores: os.cpus().length, memGb: Math.round(os.totalmem() / 2 ** 30), os: `${os.platform()} ${os.release()}`,
  loadAvg1: Number(os.loadavg()[0].toFixed(1)), rustc: tool('rustc', ['-V']), wasmBindgen: tool('wasm-bindgen', ['--version']),
  swathWasm: swathBuild, size: SIZE, quality: QUALITY, rounds,
};
const out = join(here, 'results', `${runId.slice(0, 10)}-${machine}.jsonl`);
const write = (o) => appendFileSync(out, JSON.stringify({ ...env, ...o }) + '\n');

for (const image of IMAGES) {
  const page = await browser.newPage();
  page.on('pageerror', (e) => console.error('page error', e));
  await page.goto(`${origin}/harness.html`);
  await page.waitForFunction(() => window.ready === true);
  const result = await page.evaluate((args) => window.bench(args),
    { imageUrl: `/images/${image}`, contenders, rounds, size: SIZE, quality: QUALITY });
  await page.close();
  if (!result.crossOriginIsolated) throw new Error('page was not cross-origin isolated');
  for (const r of result.records) {
    write({ image, hardwareConcurrency: result.hardwareConcurrency, ...packages[r.contender], ...r });
  }
  console.log(image, 'done');
}
for (const [contender, paths] of Object.entries(payloadFiles)) {
  const files = paths.map(fileFor);
  write({ phase: 'size', contender, ...packages[contender], files: paths,
    bytes: files.reduce((s, f) => s + statSync(f).size, 0),
    gzipBytes: files.reduce((s, f) => s + gzipSync(readFileSync(f), { level: 9 }).length, 0) });
}
await browser.close();
server.close();
console.log('wrote', out);
