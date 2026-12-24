// Splits a samply profile (recorded with --save-only --unstable-presymbolicate) of one
// `swath-bench stages swath <workload> <input> <n> <stage>` process into sub-stages, by the
// innermost (inlined) function each sample is in, and prints JSON: the share of the main
// thread's samples per sub-stage and the top functions by self samples.
// Usage: node bench/split-profile.mjs <profile.json> --window=<startMs>,<endMs> [--top=N]
//    or: node bench/split-profile.mjs <profile.json> --process=djpeg   (every thread of every
//        process of that name: the libjpeg command-line tools, profiled whole)
// Only samples inside the timed window count: the `{"window":[..]}` line the stages subcommand
// prints on stderr when given one stage (epoch milliseconds), so setup work is left out.
import { readFileSync } from 'node:fs';

const [file, ...flags] = process.argv.slice(2);
const flag = (name) => flags.find((f) => f.startsWith(`--${name}=`))?.split('=')[1];
const windowFlag = flag('window');
const processName = flag('process');
if (!file || (!windowFlag && !processName)) {
  throw new Error('usage: split-profile.mjs <profile.json> (--window=a,b | --process=name) [--top=N]');
}
const [from, to] = windowFlag ? windowFlag.split(',').map(Number) : [-Infinity, Infinity];
const top = Number((flags.find((f) => f.startsWith('--top=')) ?? '--top=25').split('=')[1]);
const profile = JSON.parse(readFileSync(file, 'utf8'));
const syms = JSON.parse(readFileSync(file.replace(/\.json$/, '.syms.json'), 'utf8'));

// Sub-stages by each inlined frame's "<source file> <function>", first match from the leaf
// outwards wins. Crate paths are matched, not `a::b` names: generic arguments such as
// `alloc::alloc::Global` would match anything. Copy/alloc is decided by the leaf alone.
const C = 'crates/';
const RULES = [
  ['jpeg-entropy-decode', new RegExp(`${C}swath-jpeg/src/dec/(huffman|bits|block|parallel|speculate|progressive|segment)\\.rs`)],
  ['jpeg-idct', new RegExp(`${C}swath-jpeg/src/dec/(idct|idct_reduced|geom)\\.rs|dec/render\\.rs idct_planes`)],
  ['jpeg-upsample-colour', new RegExp(`${C}swath-jpeg/src/dec/(upsample|colour|scatter)\\.rs|dec/render\\.rs assemble`)],
  ['jpeg-parse', new RegExp(`${C}swath-jpeg/src/(dec/(parse|tables_in|mod)|meta/.*)\\.rs`)],
  ['jpeg-enc-colour-subsample', / fill$|enc\/blocks\.rs fill/],
  ['jpeg-fdct-quant', new RegExp(`${C}swath-jpeg/src/enc/(fdct|quant)\\.rs| (transform_row|gather)$`)],
  ['jpeg-enc-blocks-other', new RegExp(`${C}swath-jpeg/src/enc/blocks\\.rs`)],
  ['jpeg-huffman-encode', new RegExp(`${C}swath-jpeg/src/enc/(huff|entropy|scan|bits)\\.rs`)],
  ['jpeg-encode-other', new RegExp(`${C}swath-jpeg/src/enc/`)],
  ['png-inflate', /\/(fdeflate-[^/]+|miniz_oxide-[^/]+\/src\/inflate|zlib-rs-[^/]+\/src\/inflate)/],
  ['png-unfilter', /\/png-[^/]+\/src\/(filter|decoder\/unfiltering)/],
  ['png-deflate', /\/(zlib-rs-[^/]+|flate2-[^/]+|miniz_oxide-[^/]+)\/|crates\/swath-codecs\/src\/codec_png\/deflate\.rs/],
  ['png-filter', new RegExp(`${C}swath-codecs/src/codec_png/filter\\.rs`)],
  ['png-other', /\/(png-[^/]+|simd-adler32-[^/]+|crc32fast-[^/]+)\/|crates\/swath-codecs\//],
  ['resample', new RegExp(`${C}swath-core/src/resample/`)],
  ['convolution', new RegExp(`${C}swath-core/src/ops/filter/`)],
  ['colour-cast', new RegExp(`${C}swath-core/src/(colour|ops/pixel)/|${C}swath/src/(backend/pixels|convert)\\.rs`)],
  ['crop-geometry', new RegExp(`${C}swath-core/src/ops/geometry/`)],
  ['facade-copy', new RegExp(`${C}swath/src/vimage/`)],
  // libjpeg(-turbo) / mozjpeg symbols (permissive; read for technique, see consulted.md).
  ['jpeg-entropy-decode', /^libjpeg\S* .*(decode_mcu|fill_bit_buffer|huff_decode|process_restart|jpeg_huff)/],
  ['jpeg-idct', /^libjpeg\S* .*idct/],
  ['jpeg-upsample-colour', /^libjpeg\S* .*(upsample|ycc_rgb|color_convert|merged|null_convert)/],
  ['jpeg-enc-colour-subsample', /^libjpeg\S* .*(rgb_ycc|downsample|convsamp|pre_process|expand_right_edge)/],
  ['jpeg-fdct-quant', /^libjpeg\S* .*(fdct|forward_DCT|quantize)/],
  ['jpeg-huffman-encode', /^libjpeg\S* .*(encode_mcu|encode_one_block|emit_|flush_bits|huff)/],
  ['tool-file-io', /^(djpeg|cjpeg) |^libsystem_kernel\S* (write|read)|fwrite|fread/],
];
// Time in the system's copy / zeroing / allocator routines, by the leaf frame alone.
const LEAF_COPY = /^(libsystem_platform|libsystem_malloc)|_platform_mem|__bzero|library\/alloc\/src\/(alloc|raw_vec)|^libsystem_kernel\S* (madvise|mach_|vm_)/;

const libs = profile.libs;
const byLib = new Map(syms.data.map((d) => [d.debug_name, d]));
const lookups = new Map();
function inlineNames(libName, address) {
  const key = `${libName}:${address}`;
  if (lookups.has(key)) return lookups.get(key);
  const d = byLib.get(libName);
  let names = [`${libName}@0x${address.toString(16)}`];
  const hit = d?.known_addresses.find(([a]) => a === address);
  if (hit) {
    const entry = d.symbol_table[hit[1]];
    const str = (i) => (i === undefined ? '' : syms.string_table[i]);
    const frames = entry.frames?.map((f) => `${str(f.file)} ${str(f.function)}`);
    names = frames?.length ? frames : [`${libName} ${str(entry.symbol)}`];
  }
  lookups.set(key, names);
  return names;
}

const threads = processName
  ? profile.threads.filter((t) => t.processName === processName)
  : [profile.threads.find((t) => t.isMainThread) ?? profile.threads[0]];
const counts = new Map();
const selfCounts = new Map();
let total = 0;
const bare = (n) => n.replace(/<.*$/, '');
for (const thread of threads) {
  const { frameTable, funcTable, stackTable, resourceTable, samples } = thread;
  const frameNames = (frame) => {
    const res = funcTable.resource[frameTable.func[frame]];
    const lib = res === null || res < 0 ? undefined : libs[resourceTable.lib[res]];
    return lib ? inlineNames(lib.debugName, frameTable.address[frame]) : ['unknown'];
  };
  const stackNames = (stack) => {
    const out = [];
    for (let s = stack; s !== null && s !== undefined; s = stackTable.prefix[s]) {
      out.push(...frameNames(stackTable.frame[s]));
    }
    return out; // leaf first
  };
  for (let i = 0; i < samples.length; i += 1) {
    const stack = samples.stack[i];
    const at = profile.meta.startTime + samples.time[i];
    if (stack === null || at < from || at > to) continue;
    const names = stackNames(stack);
    total += 1;
    const rule = names.map((n) => RULES.find(([, re]) => re.test(bare(n)))).find(Boolean);
    const cat = LEAF_COPY.test(names[0]) ? 'copy-alloc' : rule ? rule[0] : 'other';
    counts.set(cat, (counts.get(cat) ?? 0) + 1);
    selfCounts.set(names[0], (selfCounts.get(names[0]) ?? 0) + 1);
  }
}
const share = (n) => Number((n / total).toFixed(4));
const result = {
  file,
  samples: total,
  split: Object.fromEntries([...counts].sort((a, b) => b[1] - a[1]).map(([k, n]) => [k, share(n)])),
  topSelf: [...selfCounts].sort((a, b) => b[1] - a[1]).slice(0, top).map(([k, n]) => [share(n), k.slice(0, 140)]),
};
console.log(JSON.stringify(result, null, 1));
