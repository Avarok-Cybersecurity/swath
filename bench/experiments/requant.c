// Build: cc -O2 -I/opt/homebrew/opt/jpeg-turbo/include requant.c -L/opt/homebrew/opt/jpeg-turbo/lib -ljpeg -o requant
// Run:   ./requant in.jpg out.jpg 15   (NOREQUANT=1: coefficient copy only, the source tables)
/* DCT-domain requantisation experiment (not shipped): read coefficients, rescale to the Q75
 * tables, write baseline Huffman (no optimisation). Times N in-memory runs. libjpeg-turbo API. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include "jpeglib.h"

static double now_ms(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec * 1e3 + t.tv_nsec / 1e6; }

static unsigned long run(unsigned char *in, unsigned long in_len, unsigned char **out) {
  struct jpeg_decompress_struct src; struct jpeg_compress_struct dst; struct jpeg_error_mgr e1, e2;
  src.err = jpeg_std_error(&e1); jpeg_create_decompress(&src);
  dst.err = jpeg_std_error(&e2); jpeg_create_compress(&dst);
  jpeg_mem_src(&src, in, in_len);
  jpeg_read_header(&src, TRUE);
  jvirt_barray_ptr *coefs = jpeg_read_coefficients(&src);
  jpeg_copy_critical_parameters(&src, &dst);
  unsigned short qin[4][64];
  for (int c = 0; c < src.num_components; c++)
    memcpy(qin[c], src.comp_info[c].quant_table->quantval, sizeof qin[c]);
  if (!getenv("NOREQUANT")) jpeg_set_quality(&dst, 75, TRUE);
  dst.optimize_coding = FALSE;
  for (int c = 0; c < src.num_components && !getenv("NOREQUANT"); c++) {
    jpeg_component_info *ci = &src.comp_info[c];
    JQUANT_TBL *qt = dst.quant_tbl_ptrs[dst.comp_info[c].quant_tbl_no];
    for (JDIMENSION row = 0; row < ci->height_in_blocks; row++) {
      JBLOCKARRAY b = (*src.mem->access_virt_barray)((j_common_ptr)&src, coefs[c], row, 1, TRUE);
      for (JDIMENSION col = 0; col < ci->width_in_blocks; col++) {
        JCOEF *blk = b[0][col];
        for (int k = 0; k < 64; k++) {
          int v = blk[k] * qin[c][k], q = qt->quantval[k];
          blk[k] = (JCOEF)(v >= 0 ? (v + q / 2) / q : -((-v + q / 2) / q));
        }
      }
    }
  }
  unsigned long len = 0; *out = NULL;
  jpeg_mem_dest(&dst, out, &len);
  jpeg_write_coefficients(&dst, coefs);
  jpeg_finish_compress(&dst); jpeg_destroy_compress(&dst);
  jpeg_finish_decompress(&src); jpeg_destroy_decompress(&src);
  return len;
}

int main(int argc, char **argv) {
  if (argc != 4) { fprintf(stderr, "usage: requant in.jpg out.jpg reps\n"); return 2; }
  FILE *f = fopen(argv[1], "rb"); fseek(f, 0, SEEK_END); long n = ftell(f); fseek(f, 0, SEEK_SET);
  unsigned char *in = malloc(n); fread(in, 1, n, f); fclose(f);
  int reps = atoi(argv[3]); double ms[64]; unsigned char *out = NULL; unsigned long len = 0;
  for (int i = 0; i <= reps && i < 64; i++) {
    if (out) free(out);
    double t = now_ms(); len = run(in, n, &out); ms[i] = now_ms() - t;
  }
  FILE *o = fopen(argv[2], "wb"); fwrite(out, 1, len, o); fclose(o);
  printf("{\"bytes\":%lu,\"samplesMs\":[", len);
  for (int i = 1; i <= reps; i++) printf("%s%.3f", i > 1 ? "," : "", ms[i]);
  printf("]}\n");
  return 0;
}
