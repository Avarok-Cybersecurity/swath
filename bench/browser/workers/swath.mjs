// swath (wasm/, built by wasm/build.sh): bytes in, JPEG thumbnail out, one call.
import { serve } from './shell.mjs';

serve(async () => {
  const swath = await import('/lib/swath/swath_wasm.js');
  await swath.default();
  return (bytes, size, quality) => swath.thumbnail(bytes, size, quality);
});
