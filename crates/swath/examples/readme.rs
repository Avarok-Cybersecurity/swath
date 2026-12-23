//! The README quick start with the input path as an argument; `cargo test` compiles it. Run it:
//! `cargo run --example readme -- photo.jpg`.
use swath::{ops, VipsApp, VipsImage};

fn main() -> swath::Result<()> {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "photo.jpg".to_string());
    let _app = VipsApp::new("example", false)?;
    let thumb = ops::thumbnail(&path, 400)?;
    ops::jpegsave(&thumb, "photo-400.jpg")?;

    let img = VipsImage::new_from_file(&path)?;
    let blurred = ops::gaussblur(&img, 2.0)?;
    let small = ops::resize(&blurred, 0.25)?;
    let png: Vec<u8> = small.image_write_to_buffer(".png")?;
    println!(
        "{}×{}, {} bytes",
        small.get_width(),
        small.get_height(),
        png.len()
    );
    Ok(())
}
