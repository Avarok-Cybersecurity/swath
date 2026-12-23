// Draws one horizontal grouped-bar chart (log scale, lower is better) as SVG text.
import { fmtMs } from './data.mjs';

export const THEMES = {
  light: { surface: '#fcfcfb', text: '#17151f', muted: '#55516a', grid: '#e4e2ea',
    colors: ['#0e7490', '#6e59a5', '#7a7590', '#b8b4c8'] },
  dark: { surface: '#16131f', text: '#f1eefb', muted: '#b9b2cf', grid: '#2e2a3b',
    colors: ['#22d3ee', '#9b87f5', '#8d88a3', '#5c5872'] },
};

const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

/**
 * groups: [{ label, bars: [{ series, value }] }], series: [{ id, label }].
 * Returns { svg, alt } where alt states every value, for the img alt text.
 */
export function barChart({ title, subtitle, groups, series, theme }) {
  const t = THEMES[theme];
  const W = 900, left = 150, right = 110, top = 70, barH = 14, gap = 3, groupGap = 18;
  const values = groups.flatMap((g) => g.bars.map((b) => b.value)).filter((v) => v !== null);
  const lo = Math.pow(10, Math.floor(Math.log10(Math.min(...values))));
  const hi = Math.pow(10, Math.ceil(Math.log10(Math.max(...values))));
  const x = (v) => left + ((Math.log10(v) - Math.log10(lo)) / (Math.log10(hi) - Math.log10(lo))) * (W - left - right);
  const groupH = series.length * (barH + gap) + groupGap;
  const H = top + groups.length * groupH + 50;
  const out = [];
  out.push(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${W} ${H}" width="${W}" height="${H}" role="img" aria-label="${esc(title)}">`);
  out.push(`<rect width="${W}" height="${H}" fill="${t.surface}"/>`);
  out.push(`<g font-family="ui-sans-serif, -apple-system, 'Segoe UI', Helvetica, Arial, sans-serif">`);
  out.push(`<text x="20" y="30" font-size="18" font-weight="600" fill="${t.text}">${esc(title)}</text>`);
  out.push(`<text x="20" y="52" font-size="13" fill="${t.muted}">${esc(subtitle)}</text>`);
  for (let p = Math.log10(lo); p <= Math.log10(hi); p++) {
    const gx = x(Math.pow(10, p));
    out.push(`<line x1="${gx.toFixed(1)}" y1="${top - 6}" x2="${gx.toFixed(1)}" y2="${H - 40}" stroke="${t.grid}"/>`);
    out.push(`<text x="${gx.toFixed(1)}" y="${H - 24}" font-size="11" text-anchor="middle" fill="${t.muted}">${esc(fmtMs(Math.pow(10, p)))}</text>`);
  }
  const alt = [];
  groups.forEach((g, gi) => {
    const y0 = top + gi * groupH;
    out.push(`<text x="${left - 10}" y="${y0 + (series.length * (barH + gap)) / 2 + 4}" font-size="13" text-anchor="end" fill="${t.text}">${esc(g.label)}</text>`);
    series.forEach((s, si) => {
      const bar = g.bars.find((b) => b.series === s.id);
      const y = y0 + si * (barH + gap);
      if (!bar || bar.value === null) return;
      const w = Math.max(1, x(bar.value) - left);
      out.push(`<rect x="${left}" y="${y}" width="${w.toFixed(1)}" height="${barH}" rx="2" fill="${t.colors[si]}"/>`);
      out.push(`<text x="${(left + w + 6).toFixed(1)}" y="${y + barH - 3}" font-size="11" fill="${t.muted}">${esc(fmtMs(bar.value))}</text>`);
      alt.push(`${g.label} ${s.label} ${fmtMs(bar.value)}`);
    });
  });
  const lx0 = left;
  series.forEach((s, si) => {
    const lx = lx0 + si * 175;
    out.push(`<rect x="${lx}" y="${H - 14}" width="10" height="10" rx="2" fill="${t.colors[si]}"/>`);
    out.push(`<text x="${lx + 14}" y="${H - 5}" font-size="11" fill="${t.text}">${esc(s.label)}</text>`);
  });
  out.push('</g></svg>');
  return { svg: out.join('\n') + '\n', alt: alt.join('; ') };
}
