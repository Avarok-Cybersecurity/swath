// Downloads the benchmark inputs listed in bench/fixtures.json and verifies each sha1.
// Usage: node bench/fetch-fixtures.mjs   (idempotent; a hash mismatch exits non-zero)
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';

const BENCH = new URL('./', import.meta.url);
const OUT = new URL('fixtures/', BENCH);
const manifest = JSON.parse(readFileSync(new URL('fixtures.json', BENCH), 'utf8'));
mkdirSync(OUT, { recursive: true });

const sha1 = (bytes) => createHash('sha1').update(bytes).digest('hex');

for (const f of manifest.fixtures) {
  const target = new URL(f.file, OUT);
  if (existsSync(target) && sha1(readFileSync(target)) === f.sha1) continue;
  const res = await fetch(f.url, { headers: { 'user-agent': 'swath-bench-fixtures' } });
  if (!res.ok) throw new Error(`${f.id}: HTTP ${res.status}`);
  const bytes = Buffer.from(await res.arrayBuffer());
  const got = sha1(bytes);
  if (got !== f.sha1) throw new Error(`${f.id}: sha1 ${got}, expected ${f.sha1}`);
  writeFileSync(target, bytes);
  console.log(`fetched ${f.file} (${bytes.length} bytes)`);
}
