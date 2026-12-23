// Derives the PNG benchmark inputs from the JPEG fixtures (run bench/fetch-fixtures.mjs first)
// and verifies each sha1 recorded in bench/fixtures.json ("png").
// Usage: node bench/make-png-fixtures.mjs   (idempotent; a hash mismatch exits non-zero)
//
// Encoder: the vips 8.19 command line, at libvips' pngsave defaults spelled out explicitly
// (`vips pngsave --help`): RGB, 8 bits per sample, zlib level 6, row filter none, not
// interlaced, metadata kept (the ICC profile of phone-4032 travels in iCCP). What a libvips user
// gets from `vips copy in.jpg out.png`, which is how most such PNGs come to exist. The decoded
// JPEG pixels are those of libvips' jpegload (the hash pins vips 8.19.0 + its zlib).
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, renameSync } from 'node:fs';

const BENCH = new URL('./', import.meta.url);
const DIR = new URL('fixtures/', BENCH);
const manifest = JSON.parse(readFileSync(new URL('fixtures.json', BENCH), 'utf8'));
const ARGS = ['--compression', '6', '--filter', 'none', '--bitdepth', '8'];

const sha1 = (bytes) => createHash('sha1').update(bytes).digest('hex');

let failed = 0;
for (const f of manifest.fixtures) {
  if (!f.png) throw new Error(`${f.id}: no "png" entry in bench/fixtures.json`);
  const source = new URL(f.file, DIR).pathname;
  const target = new URL(f.png.file, DIR).pathname;
  if (!existsSync(source)) throw new Error(`${f.file} missing: run node bench/fetch-fixtures.mjs`);
  if (existsSync(target) && sha1(readFileSync(target)) === f.png.sha1) continue;
  const tmp = `${target}.partial.png`;
  execFileSync('vips', ['pngsave', source, tmp, ...ARGS], { stdio: 'inherit' });
  const got = sha1(readFileSync(tmp));
  renameSync(tmp, target);
  if (got !== f.png.sha1) {
    console.error(`${f.png.file}: sha1 ${got}, expected ${f.png.sha1} (is this vips 8.19.0?)`);
    failed += 1;
  } else {
    console.log(`made ${f.png.file}`);
  }
}
if (failed > 0) process.exit(1);
