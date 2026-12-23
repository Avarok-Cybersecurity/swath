//! The exact small tables of docs/spec/03b-resize-tables.md (libvips 8.19.0, recorded there).
mod resample_common;
use resample_common::tables::{close, first_row, input_a};
use resample_common::{image_of, samples};
use swath_core::resample::{reduceh, Kernel};
use swath_core::{BandFormat, Sequential};

const KERNELS: [Kernel; 8] = [
    Kernel::Nearest,
    Kernel::Linear,
    Kernel::Cubic,
    Kernel::Mitchell,
    Kernel::Lanczos2,
    Kernel::Lanczos3,
    Kernel::Mks2013,
    Kernel::Mks2021,
];

#[test]
fn uchar_table_section_1() {
    let cubic2 = [0., 12., 47., 79., 108., 158., 231., 255.];
    let cubic15 = [0., 28., 74., 113., 196., 255.];
    let rows: [(f64, [&[f64]; 8]); 4] = [
        (
            2.0,
            [
                &[0., 0., 64., 64., 128., 128., 255., 255.],
                &[0., 16., 48., 80., 112., 160., 223., 255.],
                &cubic2,
                &cubic2,
                &cubic2,
                &cubic2,
                &cubic2,
                &cubic2,
            ],
        ),
        (
            1.5,
            [
                &[0., 0., 64., 64., 128., 255.],
                &[0., 32., 75., 117., 191., 255.],
                &cubic15,
                &cubic15,
                &cubic15,
                &cubic15,
                &cubic15,
                &cubic15,
            ],
        ),
        (
            0.75,
            [
                &[0., 128., 255.],
                &[18., 96., 220.],
                &[12., 94., 228.],
                &[16., 96., 222.],
                &[11., 93., 229.],
                &[11., 91., 230.],
                &[4., 90., 238.],
                &[10., 92., 232.],
            ],
        ),
        (
            0.5,
            [
                &[64., 255.],
                &[40., 184.],
                &[30., 190.],
                &[37., 186.],
                &[30., 191.],
                &[25., 193.],
                &[21., 197.],
                &[27., 192.],
            ],
        ),
    ];
    let img = input_a(BandFormat::Uchar);
    let (mut exact, mut total) = (0, 0);
    for (scale, wants) in rows {
        for (k, want) in KERNELS.iter().zip(wants) {
            if *k == Kernel::Nearest && scale > 1.0 {
                continue; // nearest enlarging: see nearest_upscale_tables_section_7
            }
            let got = first_row(&img, scale, *k);
            assert!(close(&got, want, 1.0), "{k:?} {scale}: {got:?} vs {want:?}");
            exact += got.iter().zip(want.iter()).filter(|(g, w)| g == w).count();
            total += want.len();
        }
    }
    eprintln!("03b §1 uchar: {exact}/{total} samples exact, all within ±1");
}

fn float_rows() -> Vec<(f64, Kernel, Vec<f64>, Vec<f64>)> {
    // (scale, kernel, float row, double row) from 03b §2 and §3.
    let bic2 = vec![
        -4.5, 11.5, 46.5, 78.5234, 107.5703, 158.2969, 230.7031, 263.9297,
    ];
    let lin2 = vec![0., 16., 48., 80., 112., 159.75, 223.25, 255.];
    let lin15 = vec![0., 32., 74.6667, 117.3333, 191.5, 255.];
    let mut v = vec![
        (2.0, Kernel::Linear, lin2.clone(), lin2),
        (2.0, Kernel::Cubic, bic2.clone(), bic2),
        (1.5, Kernel::Linear, lin15.clone(), lin15),
        (
            1.5,
            Kernel::Cubic,
            vec![-3.7719, 28., 74.2294, 113.2871, 195.5, 262.4848],
            vec![-3.7037, 28., 73.9375, 113.6875, 195.5, 262.3495],
        ),
        (
            0.75,
            Kernel::Linear,
            vec![17.6866, 96., 219.9031],
            vec![17.4545, 96., 220.3636],
        ),
        (0.5, Kernel::Linear, vec![40., 183.5], vec![40., 183.5]),
    ];
    let k075: [(Kernel, [f64; 3], [f64; 3]); 6] = [
        (
            Kernel::Cubic,
            [11.9696, 93.4398, 227.7641],
            [11.7263, 93.4398, 228.2539],
        ),
        (
            Kernel::Mitchell,
            [15.7209, 96.0408, 222.1409],
            [15.4922, 96.0408, 222.5872],
        ),
        (
            Kernel::Lanczos2,
            [11.3513, 92.9958, 228.5988],
            [11.1319, 92.9958, 229.0518],
        ),
        (
            Kernel::Lanczos3,
            [11.3502, 91.2638, 229.6380],
            [11.1592, 91.2638, 230.0835],
        ),
        (
            Kernel::Mks2013,
            [3.6614, 90.1997, 237.5445],
            [3.4471, 90.1997, 238.0328],
        ),
        (
            Kernel::Mks2021,
            [10.0608, 92.2989, 231.5625],
            [9.8533, 92.2989, 232.0211],
        ),
    ];
    for (k, f, d) in k075 {
        v.push((0.75, k, f.to_vec(), d.to_vec()));
    }
    let k05: [(Kernel, [f64; 2]); 6] = [
        (Kernel::Cubic, [30.2969, 190.25]),
        (Kernel::Mitchell, [36.5469, 185.75]),
        (Kernel::Lanczos2, [29.7526, 190.5468]),
        (Kernel::Lanczos3, [25.0312, 193.3097]),
        (Kernel::Mks2013, [20.6016, 196.5]),
        (Kernel::Mks2021, [26.9681, 192.4167]),
    ];
    for (k, f) in k05 {
        v.push((0.5, k, f.to_vec(), f.to_vec()));
    }
    v
}

#[test]
fn float_and_double_tables_sections_2_and_3() {
    let (f, d) = (input_a(BandFormat::Float), input_a(BandFormat::Double));
    for (scale, k, want_f, want_d) in float_rows() {
        let gf = first_row(&f, scale, k);
        let gd = first_row(&d, scale, k);
        // the tables are printed to 4 decimals
        assert!(
            close(&gf, &want_f, 6e-5),
            "float {k:?} {scale}: {gf:?} vs {want_f:?}"
        );
        assert!(
            close(&gd, &want_d, 6e-5),
            "double {k:?} {scale}: {gd:?} vs {want_d:?}"
        );
    }
    let nearest = first_row(&f, 0.75, Kernel::Nearest);
    assert_eq!(nearest, [0.0, 128.0, 255.0]);
}

#[test]
fn reduceh_ramp_section_4() {
    let ramp: Vec<f64> = (0..3)
        .flat_map(|_| (1..=9).map(|i| i as f64 * 10.0))
        .collect();
    let img = image_of(9, 3, 1, BandFormat::Uchar, &ramp);
    let cases: [(f64, Kernel, &[f64]); 9] = [
        (2.0, Kernel::Linear, &[13., 30., 50., 70., 88.]),
        (2.0, Kernel::Cubic, &[12., 30., 50., 70., 88.]),
        (2.0, Kernel::Lanczos3, &[12., 30., 50., 70., 88.]),
        (3.0, Kernel::Linear, &[21., 50., 79.]),
        (3.0, Kernel::Cubic, &[20., 50., 80.]),
        (3.0, Kernel::Lanczos3, &[19., 50., 81.]),
        (1.5, Kernel::Linear, &[13., 28., 42., 58., 72., 87.]),
        (1.5, Kernel::Cubic, &[13., 27., 43., 57., 73., 87.]),
        (1.5, Kernel::Lanczos3, &[12., 27., 43., 57., 73., 88.]),
    ];
    for (s, k, want) in cases {
        let out = reduceh(&img, s, k, 0.0, &Sequential).unwrap();
        let got = samples(&out)[..out.width() as usize].to_vec();
        assert_eq!(got, want, "reduceh {s} {k:?}");
    }
}

#[test]
fn reduce_weights_section_5() {
    // Impulse responses: a one-hot row through reduceh gives the weights of each output.
    let n = 24usize;
    let weights = |format: BandFormat, s: f64, k: Kernel, p: usize, j: usize| -> f64 {
        let mut v = vec![0.0; n];
        v[p] = 1.0;
        let img = image_of(n as u32, 1, 1, format, &v);
        samples(&reduceh(&img, s, k, 0.0, &Sequential).unwrap())[j]
    };
    let f = BandFormat::Float;
    assert!((weights(f, 4.0 / 3.0, Kernel::Linear, 0, 0) - 0.72365).abs() < 1e-5);
    assert!((weights(f, 4.0 / 3.0, Kernel::Linear, 1, 0) - 0.27635).abs() < 1e-5);
    assert!((weights(f, 4.0 / 3.0, Kernel::Linear, 3, 2) - 0.63533).abs() < 1e-5);
    assert!((weights(BandFormat::Double, 4.0 / 3.0, Kernel::Linear, 0, 0) - 0.72727).abs() < 1e-5);
    assert!((weights(BandFormat::Double, 4.0 / 3.0, Kernel::Linear, 4, 2) - 0.09091).abs() < 1e-5);
    assert!((weights(f, 2.0, Kernel::Linear, 0, 0) - 0.5).abs() < 1e-6);
    let lz: [f64; 7] = [0.5, 0.44639, 0.13551, -0.06664, -0.03400, 0.01506, 0.00369];
    for (p, w) in lz.iter().enumerate().skip(1) {
        assert!(
            (weights(f, 2.0, Kernel::Lanczos3, p, 0) - w).abs() < 1e-5,
            "lanczos3 tap {p}"
        );
    }
}
