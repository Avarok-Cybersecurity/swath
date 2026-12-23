//! Options of the thumbnail and resampling families.
use crate::ops::{FailOn, Intent, Interesting, Kernel, Size};

options!(
    /// `thumbnail_with_opts`. **`height` defaults to 1** (D1): set it, e.g. to `width`.
    ThumbnailOptions {
        /// Box height; the default 1 makes a one-pixel-high box.
        height: i32 = 1,
        /// Only upsize, only downsize, both, or force the exact size.
        size: Size = Size::Both,
        /// Ignore the EXIF orientation.
        no_rotate: bool = false,
        /// Fill the box and crop instead of fitting inside it.
        crop: Interesting = Interesting::None,
        /// Reduce in linear light.
        linear: bool = false,
        /// Fallback input ICC profile.
        input_profile: Option<String> = None,
        /// Output ICC profile.
        output_profile: Option<String> = None,
        /// Rendering intent.
        intent: Intent = Intent::Relative,
        /// Loader error level to fail on.
        fail_on: FailOn = FailOn::None,
    }
);

options!(
    /// `thumbnail_buffer_with_opts`: [`ThumbnailOptions`] plus the loader option string.
    ThumbnailBufferOptions {
        /// Options for the loader, e.g. `"shrink=2"`.
        option_string: Option<String> = None,
        /// Box height; the default 1 makes a one-pixel-high box.
        height: i32 = 1,
        /// Only upsize, only downsize, both, or force the exact size.
        size: Size = Size::Both,
        /// Ignore the EXIF orientation.
        no_rotate: bool = false,
        /// Fill the box and crop instead of fitting inside it.
        crop: Interesting = Interesting::None,
        /// Reduce in linear light.
        linear: bool = false,
        /// Fallback input ICC profile.
        input_profile: Option<String> = None,
        /// Output ICC profile.
        output_profile: Option<String> = None,
        /// Rendering intent.
        intent: Intent = Intent::Relative,
        /// Loader error level to fail on.
        fail_on: FailOn = FailOn::None,
    }
);

options!(
    /// `thumbnail_image_with_opts`; same fields as [`ThumbnailOptions`].
    ThumbnailImageOptions {
        /// Box height; the default 1 makes a one-pixel-high box.
        height: i32 = 1,
        /// Only upsize, only downsize, both, or force the exact size.
        size: Size = Size::Both,
        /// Ignore the EXIF orientation.
        no_rotate: bool = false,
        /// Fill the box and crop instead of fitting inside it.
        crop: Interesting = Interesting::None,
        /// Reduce in linear light.
        linear: bool = false,
        /// Fallback input ICC profile.
        input_profile: Option<String> = None,
        /// Output ICC profile.
        output_profile: Option<String> = None,
        /// Rendering intent.
        intent: Intent = Intent::Relative,
        /// Loader error level to fail on.
        fail_on: FailOn = FailOn::None,
    }
);

options!(
    /// `resize_with_opts`. **`vscale` defaults to 0.0** (D2): the output is one pixel high
    /// unless you set it.
    ResizeOptions {
        /// Resampling kernel.
        kernel: Kernel = Kernel::Lanczos3,
        /// Reducing gap: box-shrink first while the remaining reduce stays at least this.
        gap: f64 = 2.0,
        /// Vertical scale, passed through literally.
        vscale: f64 = 0.0,
    }
);

options!(
    /// `reduce_with_opts`.
    ReduceOptions {
        /** Kernel. */
        kernel: Kernel = Kernel::Lanczos3,
        /** Reducing gap. */
        gap: f64 = 0.0
    }
);
options!(
    /// `reduceh_with_opts`.
    ReducehOptions {
        /** Kernel. */
        kernel: Kernel = Kernel::Lanczos3,
        /** Reducing gap. */
        gap: f64 = 0.0
    }
);
options!(
    /// `reducev_with_opts`.
    ReducevOptions {
        /** Kernel. */
        kernel: Kernel = Kernel::Lanczos3,
        /** Reducing gap. */
        gap: f64 = 0.0
    }
);
options!(
    /// `shrink_with_opts`.
    ShrinkOptions {
        /** Round the output size up. */
        ceil: bool = false
    }
);
options!(
    /// `shrinkh_with_opts`.
    ShrinkhOptions {
        /** Round the output size up. */
        ceil: bool = false
    }
);
options!(
    /// `shrinkv_with_opts`.
    ShrinkvOptions {
        /** Round the output size up. */
        ceil: bool = false
    }
);
