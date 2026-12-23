// The worker side of every contender: `serve(start)` loads the library on the first message
// (dynamic import inside `start`, so nothing is fetched before the worker is asked to work),
// then answers each { bytes, size, quality, keep } with { startMs, runMs, jpeg? }.
// `start` resolves to `(bytes, size, quality) => Uint8Array` (a JPEG).
export function serve(start) {
  let thumbnail = null;
  self.onmessage = async ({ data }) => {
    try {
      let startMs = null;
      if (!thumbnail) {
        const t0 = performance.now();
        thumbnail = await start();
        startMs = performance.now() - t0;
      }
      const input = new Uint8Array(data.bytes);
      const t0 = performance.now();
      const jpeg = thumbnail(input, data.size, data.quality);
      const runMs = performance.now() - t0;
      const reply = { startMs, runMs, outBytes: jpeg.length, jpeg: data.keep ? jpeg.slice() : null };
      self.postMessage(reply, reply.jpeg ? [reply.jpeg.buffer] : []);
    } catch (e) {
      self.postMessage({ error: String(e && e.message ? e.message : e) });
    }
  };
}
