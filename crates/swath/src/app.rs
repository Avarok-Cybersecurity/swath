//! `VipsApp`: the library handle of the reference crate. swath needs no global initialisation,
//! but keeps the handle (decision D6): its methods reach the worker count and the error buffer.
//! Images do not borrow it.
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering};

use crate::{errbuf, pool, Result};

/// The libvips version whose behaviour swath reproduces.
pub const MATCHED_LIBVIPS_VERSION: &str = "8.19.0";

static CACHE_MAX: AtomicI32 = AtomicI32::new(0);
static CACHE_MAX_FILES: AtomicI32 = AtomicI32::new(0);
static CACHE_MAX_MEM: AtomicU64 = AtomicU64::new(0);

/// The library handle. Create one at start-up, as with the reference crate.
#[derive(Debug)]
pub struct VipsApp;

impl VipsApp {
    /// Initialises the library. `name` is accepted for compatibility; `detect_leak` has no
    /// effect (swath frees everything through ownership).
    pub fn new(name: &str, detect_leak: bool) -> Result<VipsApp> {
        let _ = (name, detect_leak);
        Ok(VipsApp)
    }

    /// [`VipsApp::new`] with leak detection off (an inherent fn, as in the reference).
    #[allow(clippy::should_implement_trait)]
    pub fn default(name: &str) -> Result<VipsApp> {
        Self::new(name, false)
    }

    /// Accepted; swath reports no progress.
    pub fn progress_set(&self, flag: bool) {
        let _ = flag;
    }

    /// Always 0: swath decodes into memory and never to a temporary disc file.
    pub fn get_disc_threshold(&self) -> u64 {
        0
    }

    /// The libvips version matched: `"8.19.0"`.
    pub fn version_string(&self) -> Result<&str> {
        Ok(MATCHED_LIBVIPS_VERSION)
    }

    /// Nothing to do: workers are scoped to each operation.
    pub fn thread_shutdown(&self) {}

    /// The accumulated error text, each message ending `\n`.
    pub fn error_buffer(&self) -> Result<&str> {
        Ok(errbuf::snapshot())
    }

    /// Appends `"<domain>: <error>\n"`.
    pub fn error(&self, domain: &str, error: &str) -> Result<()> {
        errbuf::push(domain, error);
        Ok(())
    }

    /// Appends `"<domain>: <error>\n"` and the system error line for `code`.
    pub fn error_system(&self, code: i32, domain: &str, error: &str) -> Result<()> {
        errbuf::push(domain, error);
        let system = std::io::Error::from_raw_os_error(code).to_string();
        let text = system.split(" (os error").next().unwrap_or(&system);
        errbuf::push("system error", text);
        Ok(())
    }

    /// Stops recording messages.
    pub fn freeze_error_buffer(&self) {
        errbuf::set_frozen(true);
    }

    /// Resumes recording messages.
    pub fn error_thaw(&self) {
        errbuf::set_frozen(false);
    }

    /// Empties the error buffer.
    pub fn error_clear(&self) {
        errbuf::clear();
    }

    /// Records `error` and returns; unlike the reference it does not exit the process
    /// (a library must not), the caller decides.
    pub fn error_exit(&self, error: &str) -> Result<()> {
        errbuf::push("error_exit", error);
        Ok(())
    }

    /// Prints nothing: swath has no operation cache.
    pub fn cache_print(&self) {}

    /// Accepted and reported back by [`VipsApp::cache_get_max`]; swath caches nothing.
    pub fn cache_set_max(&self, max: i32) {
        CACHE_MAX.store(max, Ordering::Relaxed);
    }

    /// The value last given to [`VipsApp::cache_set_max`], 0 before.
    pub fn cache_get_max(&self) -> i32 {
        CACHE_MAX.load(Ordering::Relaxed)
    }

    /// Accepted and reported back; swath caches nothing.
    pub fn cache_set_max_mem(&self, max: u64) {
        CACHE_MAX_MEM.store(max, Ordering::Relaxed);
    }

    /// The value last given to [`VipsApp::cache_set_max_mem`], 0 before.
    pub fn cache_get_max_mem(&self) -> u64 {
        CACHE_MAX_MEM.load(Ordering::Relaxed)
    }

    /// Always 0: nothing is cached.
    pub fn cache_get_size(&self) -> i32 {
        0
    }

    /// Accepted and reported back; swath keeps no files open.
    pub fn cache_set_max_files(&self, max: i32) {
        CACHE_MAX_FILES.store(max, Ordering::Relaxed);
    }

    /// The value last given to [`VipsApp::cache_set_max_files`], 0 before.
    pub fn cache_get_max_files(&self) -> i32 {
        CACHE_MAX_FILES.load(Ordering::Relaxed)
    }

    /// Accepted; there is no cache to dump.
    pub fn vips_cache_set_dump(&self, flag: bool) {
        let _ = flag;
    }

    /// Accepted; there is no cache to trace.
    pub fn vips_cache_set_trace(&self, flag: bool) {
        let _ = flag;
    }

    /// Sets the number of worker threads; `max < 1` restores the default
    /// (`SWATH_CONCURRENCY`, else `VIPS_CONCURRENCY`, else one per hardware thread).
    pub fn concurrency_set(&self, max: i32) {
        pool::set_workers(max);
    }

    /// The number of worker threads operations use.
    pub fn concurrency_get(&self) -> i32 {
        pool::workers() as i32
    }

    /// Always 0: swath does not track allocations.
    pub fn tracked_get_mem(&self) -> u64 {
        0
    }

    /// Always 0: swath does not track allocations.
    pub fn tracked_get_mem_highwater(&self) -> u64 {
        0
    }

    /// Always 0: swath does not track allocations.
    pub fn tracked_get_allocs(&self) -> i32 {
        0
    }

    /// Accepted; swath reads no pipes.
    pub fn pipe_read_limit_set(&self, limit: i64) {
        let _ = limit;
    }
}
