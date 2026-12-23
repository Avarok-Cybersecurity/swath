// Generates the swath mark: a 4x4 grid of image tiles, one row (the swath being processed)
// in the accent colour and slid forward along the pipeline. Colours come from
// assets/palette.json (SSOT).
// Usage: node scripts/brand-mark.mjs   (writes assets/mark.svg and assets/mark-ondark.svg)
import { readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const ASSETS = new URL('../assets/', import.meta.url);
const GRID = 4;
const TILE = 11;
const GAP = 3;
const ORIGIN = (64 - (GRID * TILE + (GRID - 1) * GAP)) / 2;
const BAND_ROW = 1;
const BAND_SHIFT = 5;
const RADIUS = 2.5;

export function markBody(colors) {
  const tiles = [];
  for (let row = 0; row < GRID; row += 1) {
    const band = row === BAND_ROW;
    for (let col = 0; col < GRID; col += 1) {
      const x = ORIGIN + col * (TILE + GAP) + (band ? BAND_SHIFT : 0);
      const y = ORIGIN + row * (TILE + GAP);
      const w = band && col === GRID - 1 ? TILE - BAND_SHIFT : TILE;
      const fill = band ? colors.band : colors.tile;
      const opacity = band ? 1 : 0.35 + 0.65 * ((row + col) % 2 === 0 ? 1 : 0.7);
      tiles.push(
        `<rect x="${x}" y="${y}" width="${w}" height="${TILE}" rx="${RADIUS}" fill="${fill}" fill-opacity="${opacity.toFixed(2)}"/>`,
      );
    }
  }
  return tiles.join('\n  ');
}

export function loadPalette() {
  return JSON.parse(readFileSync(new URL('palette.json', ASSETS), 'utf8'));
}

function markSvg(colors, name) {
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" width="64" height="64" role="img" aria-label="${name}">
  <title>${name}</title>
  ${markBody(colors)}
</svg>
`;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const p = loadPalette();
  writeFileSync(new URL('mark.svg', ASSETS), markSvg(p.mark.light, p.name));
  writeFileSync(new URL('mark-ondark.svg', ASSETS), markSvg(p.mark.dark, p.name));
  console.log('wrote assets/mark.svg, assets/mark-ondark.svg');
}
