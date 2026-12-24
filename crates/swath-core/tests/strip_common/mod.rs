//! Shared helpers of the row-source tests: executors, images, a strict source, the check.
#![allow(dead_code)]

use std::sync::{Arc, Mutex};

use swath_core::strip::{materialise, Cursor, ImageRows, RowSource, Rows};
use swath_core::{Executor, Image, Interpretation, Job, Pixels, Sequential};

/// Jobs on `n` scoped threads, taken from a shared queue.
pub struct Threads(usize);

impl Executor for Threads {
    fn workers(&self) -> usize {
        self.0
    }
    fn run<'a>(&self, jobs: Vec<Job<'a>>) {
        let queue = Mutex::new(jobs.into_iter());
        let next = || queue.lock().ok().and_then(|mut q| q.next());
        std::thread::scope(|s| {
            for _ in 0..self.0 {
                s.spawn(|| {
                    while let Some(job) = next() {
                        job();
                    }
                });
            }
        });
    }
}

/// Claims `n` workers, runs the jobs last first on this thread.
pub struct Reversed(usize);

impl Executor for Reversed {
    fn workers(&self) -> usize {
        self.0
    }
    fn run<'a>(&self, jobs: Vec<Job<'a>>) {
        jobs.into_iter().rev().for_each(|j| j());
    }
}

pub fn image(w: u32, h: u32, b: u32, seed: u32) -> Image {
    let px = (0..w * h * b)
        .map(|i| {
            (((i.wrapping_mul(2_654_435_761) ^ seed) >> 7) as u8 / 2).wrapping_add((i % w) as u8)
        })
        .collect();
    Image::new(w, h, b, Interpretation::Multiband, Pixels::U8(px)).unwrap()
}

/// The image as a source that hands out exactly the rows asked for, from its own buffer: a
/// consumer that reads outside its request finds nothing there (unlike an image read in place).
pub fn rows(img: &Image) -> Arc<dyn RowSource> {
    Arc::new(Strict(Arc::new(
        ImageRows::new(Arc::new(img.clone())).unwrap(),
    )))
}

#[derive(Debug)]
pub struct Strict(Arc<dyn RowSource>);

pub struct StrictCursor<'a>(Box<dyn Cursor + 'a>, Vec<u8>, usize);

impl RowSource for Strict {
    fn width(&self) -> usize {
        self.0.width()
    }
    fn height(&self) -> usize {
        self.0.height()
    }
    fn bands(&self) -> usize {
        self.0.bands()
    }
    fn cursor(&self) -> Box<dyn Cursor + '_> {
        let row = self.0.width() * self.0.bands();
        Box::new(StrictCursor(self.0.cursor(), Vec::new(), row))
    }
}

impl Cursor for StrictCursor<'_> {
    fn rows(&mut self, y0: usize, y1: usize) -> Rows<'_> {
        self.1.clear();
        self.1.resize((y1 - y0) * self.2, 0);
        self.0.rows_into(y0, y1, &mut self.1);
        Rows::new(&self.1, y0, self.2, 0, self.2)
    }
}

pub fn u8s(img: &Image) -> &[u8] {
    match img.pixels() {
        Pixels::U8(v) => v,
        _ => unreachable!("uchar images only"),
    }
}

/// Every row of `src` read in bands of `sizes` (cycled), as the JPEG encoder and a halo
/// reader do; plus whole reads on three executors. All must equal `want`.
pub fn assert_rows(src: &dyn RowSource, want: &Image, what: &str) {
    assert_eq!(
        (src.width(), src.height(), src.bands()),
        (
            want.width() as usize,
            want.height() as usize,
            want.bands() as usize
        ),
        "{what}: size"
    );
    let want = u8s(want);
    let execs: [&dyn Executor; 3] = [&Sequential, &Threads(4), &Reversed(3)];
    for e in execs {
        assert!(materialise(src, e) == want, "{what}: whole");
    }
    for sizes in [&[1usize][..], &[16], &[3, 17, 8]] {
        let mut c = src.cursor();
        let (mut got, mut y, mut i) = (Vec::new(), 0, 0);
        while y < src.height() {
            let y1 = (y + sizes[i % sizes.len()]).min(src.height());
            let r = c.rows(y, y1);
            (y..y1).for_each(|k| got.extend_from_slice(r.row(k)));
            (y, i) = (y1, i + 1);
        }
        assert!(got == want, "{what}: bands {sizes:?}");
    }
}
