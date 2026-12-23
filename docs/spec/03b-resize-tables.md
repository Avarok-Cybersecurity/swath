# 03b — Exact small resize tables (self-generated, libvips 8.19.0)

Input A: 4 x 4, every row `[0, 64, 128, 255]`, 1 band, format as stated, interpretation
multiband. Command: `vips resize in.v out.v <scale> --kernel <k>` (scale applies to both axes;
rows stay identical, first output row shown). Upscale kernels other than nearest/linear are all
bicubic, so their columns repeat. These are the "4x1 [0,64,128,255]" cases of the brief (a 4x1
image works too for 2.0/0.5; 4 rows avoid the nearest-kernel sub-pixel error, 03 §7).

## 1. uchar

| scale | nearest | linear | cubic | mitchell | lanczos2 | lanczos3 | mks2013 | mks2021 |
|---|---|---|---|---|---|---|---|---|
| 2.0 | 0 0 64 64 128 128 255 255 | 0 16 48 80 112 160 223 255 | 0 12 47 79 108 158 231 255 | = cubic | = cubic | = cubic | = cubic | = cubic |
| 1.5 | 0 0 64 64 128 255 | 0 32 75 117 191 255 | 0 28 74 113 196 255 | = cubic | = cubic | = cubic | = cubic | = cubic |
| 0.75 | 0 128 255 | 18 96 220 | 12 94 228 | 16 96 222 | 11 93 229 | 11 91 230 | 4 90 238 | 10 92 232 |
| 0.5 | 64 255 | 40 184 | 30 190 | 37 186 | 30 191 | 25 193 | 21 197 | 27 192 |

## 2. float (phase rounded to 1/64 — compare with double)

| scale | linear | cubic(=all bicubic) / per kernel |
|---|---|---|
| 2.0 | 0 16 48 80 112 159.75 223.25 255 | −4.5 11.5 46.5 78.5234 107.5703 158.2969 230.7031 263.9297 |
| 1.5 | 0 32 74.6667 117.3333 191.5 255 | −3.7719 28 74.2294 113.2871 195.5 262.4848 |
| 0.75 | 17.6866 96 219.9031 | cubic 11.9696 93.4398 227.7641; mitchell 15.7209 96.0408 222.1409; lanczos2 11.3513 92.9958 228.5988; lanczos3 11.3502 91.2638 229.6380; mks2013 3.6614 90.1997 237.5445; mks2021 10.0608 92.2989 231.5625 |
| 0.5 | 40 183.5 | cubic 30.2969 190.25; mitchell 36.5469 185.75; lanczos2 29.7526 190.5468; lanczos3 25.0312 193.3097; mks2013 20.6016 196.5; mks2021 26.9681 192.4167 |

nearest (float) equals the uchar nearest row.

## 3. double (exact phase)

| scale | linear | bicubic / per kernel |
|---|---|---|
| 2.0 | same as float | same as float (phases are exactly 1/4, 3/4) |
| 1.5 | 0 32 74.6667 117.3333 191.5 255 | −3.7037 28 73.9375 113.6875 195.5 262.3495 |
| 0.75 | 17.4545 96 220.3636 | cubic 11.7263 93.4398 228.2539; mitchell 15.4922 96.0408 222.5872; lanczos2 11.1319 92.9958 229.0518; lanczos3 11.1592 91.2638 230.0835; mks2013 3.4471 90.1997 238.0328; mks2021 9.8533 92.2989 232.0211 |
| 0.5 | 40 183.5 | identical to float (phase 0.5 exact) |

Worked check (linear 2.0, j = 1): x_in = 1.5/2 − 0.5 = 0.25 → 0.75·0 + 0.25·64 = 16. Bicubic j = 0:
x_in = −0.25, taps p = −2..1 clamped to [0,0,0,64], Catmull-Rom weight of p = 1 at t = 0.75 is
−0.0703125 → −4.5. Downscale linear 0.5, j = 0: centre 0.5, triangle half-width 2, taps
p = −1..2 at distances 1.5, 0.5, 0.5, 1.5 → weights 1/8, 3/8, 3/8, 1/8; clamped → (0+0+24+16) = 40.

## 4. Input B: 9-pixel ramp `[10,20,30,40,50,60,70,80,90]` (3 rows), uchar, `vips reduceh in out <s> --kernel k`

| shrink | linear | cubic | lanczos3 |
|---|---|---|---|
| 2.0 (→5) | 13 30 50 70 88 | 12 30 50 70 88 | 12 30 50 70 88 |
| 3.0 (→3) | 21 50 79 | 20 50 80 | 19 50 81 |
| 1.5 (→6) | 13 28 42 58 72 87 | 13 27 43 57 73 87 | 12 27 43 57 73 88 |

(9 / 2 = 4.5 → 5 outputs, re-centring shift (9 − 10)/2 = −0.5 → centres 0, 2, 4, 6, 8.)

## 5. Reduce weight examples (impulse responses, float)

- `reduceh 2 --kernel linear`, interior output: taps [0.125, 0.375, 0.375, 0.125]; first output
  (clamped): [0.5, 0.375, 0.125].
- `reduceh 2 --kernel lanczos3`, interior (12 taps): 0.00369 0.01506 −0.03400 −0.06664 0.13551
  0.44639 0.44639 0.13551 −0.06664 −0.03400 0.01506 0.00369; first output: 0.5 0.44639 0.13551
  −0.06664 −0.03400 0.01506 0.00369.
- `reduceh 4/3 --kernel linear`, N=24: j=0 [0.72365, 0.27635] (phase-rounded c = 11/64),
  j=1 [0.5, 0.5], j=2 [0.27635, 0.63533, 0.08832]; double image: j=0 [0.72727, 0.27273],
  j=2 [0.27273, 0.63636, 0.09091].
- Integer weights (`int` image, impulse 2^30) for the same j=2: 1131, 2602, 361 (= trunc of
  float·4096); lanczos3 s=1.5: 9 67 −369 459 2602 1664 −287 −116 66; cubic s=1.7: −8 −178 589 2289
  1546 −33 −108.

## 6. resize box+reduce example (double, 101 px, scale 0.1, gap 2)

k = 5, box output 21 px (last box = pixel 100 repeated), r = 2, centres in box pixels
`c_j = 2j + 0.6`. Output 0's weights on input pixels 0..34 are constant within each 5-block:
0.0896, 0.0931, 0.0337, −0.0118, −0.0083, 0.0028, 0.0010 (per input pixel); output 9's last
entry, on pixel 100 alone, is 0.0865.

## 7. nearest index tables (input = identity ramp 0..N−1, `--vscale 1`)

| N, scale | selected input indices |
|---|---|
| 4, 1.5 | 0 0 1 1 2 3 |
| 10, 1.5 | 0 0 1 1 2 3 4 4 5 6 6 7 8 8 9 |
| 7, 2.5 | 0 0 0 1 1 1 2 2 3 3 4 4 4 5 5 6 6 6 |
| 9, 1.37 | 0 0 1 2 2 3 4 5 5 6 7 8 |
| 23, 1.7 | 0 0 1 1 2 2 3 4 4 5 5 6 7 7 8 8 9 9 10 11 11 12 12 13 14 14 15 15 16 17 17 18 18 19 20 20 21 21 22 |
| 17, 1.1 | 0 0 1 2 3 4 5 6 7 8 9 9 10 11 12 13 14 15 16 |
| 10, 0.5 | 1 3 5 7 9 |
| 10, 0.3 | 1 5 8 |
| 13, 0.75 | 0 1 3 4 5 7 8 9 11 12 |
| 11, 0.37 | 1 4 6 9 |
| 100 or 101, 0.1 | 5 15 25 35 45 55 65 75 85 95 |
| 99, 0.1 | 0 12 20 32 40 52 60 72 80 92 |
