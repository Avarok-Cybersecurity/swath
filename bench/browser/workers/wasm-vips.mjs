// wasm-vips, called only through its published API (lib/vips.d.ts): Image.thumbnailBuffer, then
// writeToBuffer('.jpg', { Q }). `?concurrency=N` sets libvips' worker threads (vips.concurrency);
// without it, wasm-vips' own default. Only the main vips.wasm is loaded (dynamicLibraries: []):
// the HEIF/JXL/SVG side modules are not needed for JPEG and would only add download time.
import { serve } from './shell.mjs';

const concurrency = new URL(self.location.href).searchParams.get('concurrency');

serve(async () => {
  const { default: Vips } = await import('/lib/wasm-vips/vips-es6.js');
  const vips = await Vips({ dynamicLibraries: [] });
  if (concurrency !== null) vips.concurrency(Number(concurrency));
  return (bytes, size, quality) => {
    const image = vips.Image.thumbnailBuffer(bytes, size);
    try {
      return image.writeToBuffer('.jpg', { Q: quality });
    } finally {
      image.delete();
    }
  };
});
