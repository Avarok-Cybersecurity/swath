// photon (@silvia-odwyer/photon), through its published API (photon_rs.d.ts): decode the JPEG,
// resize into the same box with its Lanczos3 filter, encode as JPEG.
import { serve } from './shell.mjs';
import { fitBox } from '../lib/stats.mjs';

serve(async () => {
  const photon = await import('/lib/photon/photon_rs.js');
  await photon.default();
  return (bytes, size, quality) => {
    const image = photon.PhotonImage.new_from_byteslice(bytes);
    const [w, h] = fitBox(image.get_width(), image.get_height(), size);
    const small = photon.resize(image, w, h, photon.SamplingFilter.Lanczos3);
    image.free();
    try {
      return small.get_bytes_jpeg(quality);
    } finally {
      small.free();
    }
  };
});
