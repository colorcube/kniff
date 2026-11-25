//! Shared parts of the C ABI used by every tool's static library (`kniff-ffi-image`, …).
//!
//! Rules (as in kmark):
//! * every entry point catches panics; nothing unwinds into C++,
//! * strings returned to C++ are owned and released with [`kniff_string_free`],
//! * structured data crosses the boundary as JSON (presets, groups, job summaries),
//! * long work runs on a Rust thread and reports through C callbacks (from worker threads;
//!   the C++ side must forward them to the GUI thread).
//!
//! The `#[no_mangle]` functions here end up in each tool's static library. Tool-specific entry
//! points are thin wrappers around the generic helpers ([`Tool`], [`start_job`]).

#![allow(clippy::missing_safety_doc)]

use std::ffi::{CStr, CString, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use kniff_core::i18n::Translator;
use kniff_core::job::{BatchReport, Done, FileCtx, FileOutcome, Progress, run_batch, run_batch_sequential};
use kniff_core::paths;
use kniff_core::preset::PresetFile;
use kniff_core::servicemenu::ServiceMenu;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::json;

// ---------------------------------------------------------------------------------------------
// helpers

/// Borrowed `&str` from a C string (empty for NULL or invalid UTF-8).
pub unsafe fn cstr<'a>(p: *const c_char) -> &'a str {
    if p.is_null() {
        return "";
    }
    // SAFETY: the caller passes a NUL-terminated string valid for the duration of the call.
    unsafe { CStr::from_ptr(p) }.to_str().unwrap_or("")
}

/// Owned C string for C++ (free with `kniff_string_free`).
pub fn owned(s: &str) -> *mut c_char {
    CString::new(s.replace('\0', "")).map_or(ptr::null_mut(), CString::into_raw)
}

/// Runs `f`, returning `default` if it panics.
pub fn guard<R>(default: R, f: impl FnOnce() -> R) -> R {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(default)
}

unsafe fn set_error(out: *mut *mut c_char, msg: &str) {
    if !out.is_null() {
        // SAFETY: `out` points to a writable `char*` provided by the caller.
        unsafe { *out = owned(msg) };
    }
}

/// 0 on success, otherwise 1 with `*error` set.
pub unsafe fn status(result: Result<(), String>, error: *mut *mut c_char) -> i32 {
    match result {
        Ok(()) => 0,
        Err(e) => {
            unsafe { set_error(error, &e) };
            1
        }
    }
}

/// The `count` paths of a C string array.
pub unsafe fn read_files(files: *const *const c_char, count: usize) -> Vec<PathBuf> {
    let mut out = Vec::with_capacity(count);
    if !files.is_null() {
        for i in 0..count {
            // SAFETY: `files` points to `count` C strings.
            let p = unsafe { cstr(*files.add(i)) };
            if !p.is_empty() {
                out.push(PathBuf::from(p));
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// strings & i18n

#[unsafe(no_mangle)]
pub unsafe extern "C" fn kniff_string_free(s: *mut c_char) {
    if !s.is_null() {
        // SAFETY: `s` was created by `CString::into_raw` in this library.
        drop(unsafe { CString::from_raw(s) });
    }
}

/// Translation of `msgid` in the user's UI language (`domain`: `image`, `video`, `common`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kniff_tr(domain: *const c_char, msgid: *const c_char) -> *mut c_char {
    let (domain, msgid) = unsafe { (cstr(domain), cstr(msgid)) };
    guard(ptr::null_mut(), || owned(&Translator::from_env(domain).tr(msgid)))
}

/// The catalog language in use (`de`, `pt_BR`, … or `en`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kniff_language(domain: *const c_char) -> *mut c_char {
    let domain = unsafe { cstr(domain) };
    guard(ptr::null_mut(), || owned(Translator::from_env(domain).language()))
}

// ---------------------------------------------------------------------------------------------
// presets & service menu, generic over the tool

/// What the shared preset/menu functions need to know about a tool.
pub trait Tool {
    type Params: Serialize + DeserializeOwned + Clone + Send + Sync + 'static;
    /// Tool id (`image`, `video`): config file name and translation domain.
    const ID: &'static str;
    /// GUI executable written into `Exec=`.
    const EXECUTABLE: &'static str;
    fn defaults() -> PresetFile<Self::Params>;
    fn menu(file: &PresetFile<Self::Params>) -> ServiceMenu;
    /// `(id, title msgid, icon)` of the groups, in menu order.
    fn groups() -> Vec<(&'static str, &'static str, &'static str)>;
}

fn load<T: Tool>() -> PresetFile<T::Params> {
    PresetFile::load_or(T::ID, T::defaults).unwrap_or_else(|_| T::defaults())
}

/// `{"menu_layout", "top_level", "presets": [...], "customised": bool}`
pub fn presets_json<T: Tool>() -> *mut c_char {
    guard(ptr::null_mut(), || {
        let mut v = serde_json::to_value(load::<T>()).unwrap_or_default();
        v["customised"] = json!(PresetFile::<T::Params>::is_customised(T::ID));
        owned(&v.to_string())
    })
}

pub fn default_presets_json<T: Tool>() -> *mut c_char {
    guard(ptr::null_mut(), || owned(&serde_json::to_string(&T::defaults()).unwrap_or_default()))
}

/// `[{"id", "title" (translated), "icon"}]`
pub fn groups_json<T: Tool>() -> *mut c_char {
    guard(ptr::null_mut(), || {
        let tr = Translator::from_env(T::ID);
        let groups: Vec<_> =
            T::groups().into_iter().map(|(id, title, icon)| json!({"id": id, "title": tr.tr(title), "icon": icon})).collect();
        owned(&serde_json::Value::Array(groups).to_string())
    })
}

/// Saves presets and regenerates the user's service menu.
pub unsafe fn save_presets_json<T: Tool>(json: *const c_char, error: *mut *mut c_char) -> i32 {
    let json = unsafe { cstr(json) };
    let result = guard(Err("internal error".to_owned()), || {
        let file: PresetFile<T::Params> = serde_json::from_str(json).map_err(|e| e.to_string())?;
        file.save(T::ID).map_err(|e| e.to_string())?;
        T::menu(&file).install(&paths::user_servicemenu_dir()).map_err(|e| e.to_string())?;
        Ok(())
    });
    unsafe { status(result, error) }
}

/// Back to the built-in presets: deletes the preset file and the user's service menu.
pub unsafe fn reset_presets<T: Tool>(error: *mut *mut c_char) -> i32 {
    let result = guard(Err("internal error".to_owned()), || {
        let current = load::<T>();
        PresetFile::<T::Params>::reset(T::ID).map_err(|e| e.to_string())?;
        T::menu(&current).uninstall(&paths::user_servicemenu_dir()).map_err(|e| e.to_string())
    });
    unsafe { status(result, error) }
}

/// At start-up: regenerate the user's service menu if an older version wrote it.
pub fn refresh_servicemenu<T: Tool>() {
    guard((), || {
        if !PresetFile::<T::Params>::is_customised(T::ID) {
            return;
        }
        let menu = T::menu(&load::<T>());
        let dir = paths::user_servicemenu_dir();
        if menu.user_files_outdated(&dir) {
            let _ = menu.install(&dir);
        }
    });
}

/// The preset (JSON of one preset object) as the tool's type.
pub fn parse_preset<T: Tool>(json: &str) -> Option<kniff_core::preset::Preset<T::Params>> {
    serde_json::from_str(json).ok()
}

// ---------------------------------------------------------------------------------------------
// jobs

/// Status of one file in [`KniffProgressFn`].
pub const KNIFF_WRITTEN: i32 = 0;
pub const KNIFF_SKIPPED: i32 = 1;
pub const KNIFF_FAILED: i32 = 2;

/// Called once per finished file, from a worker thread. `output` is the written file (or NULL),
/// `message` the (translated) reason for skipped/failed files (or NULL).
pub type KniffProgressFn = extern "C" fn(
    ctx: *mut c_void,
    done: usize,
    total: usize,
    status: i32,
    input: *const c_char,
    output: *const c_char,
    message: *const c_char,
);
/// Overall progress `0.0..=1.0` including progress within a file (sequential jobs only).
pub type KniffFractionFn = extern "C" fn(ctx: *mut c_void, fraction: f64);
/// Called once when the job has ended (also after cancel), from the job thread.
pub type KniffFinishedFn = extern "C" fn(ctx: *mut c_void);

/// C callbacks of one job.
#[derive(Clone, Copy)]
pub struct Callbacks {
    pub progress: KniffProgressFn,
    pub fraction: Option<KniffFractionFn>,
    pub finished: KniffFinishedFn,
    pub ctx: *mut c_void,
}

pub struct KniffJob {
    cancel: Arc<AtomicBool>,
    handle: Option<JoinHandle<BatchReport>>,
    tr: Translator,
}

struct Ctx(*mut c_void);
// SAFETY: the context pointer is only handed back to the C++ callbacks, which are documented to
// be called from worker threads.
unsafe impl Send for Ctx {}
unsafe impl Sync for Ctx {}

struct CallbackProgress {
    tr: Translator,
    cancel: Arc<AtomicBool>,
    progress: KniffProgressFn,
    fraction: Option<KniffFractionFn>,
    ctx: Arc<Ctx>,
}

impl Progress for CallbackProgress {
    fn file_done(&self, done: usize, total: usize, o: &FileOutcome) {
        let c = |s: &str| CString::new(s.replace('\0', "")).ok();
        let input = c(&o.input.to_string_lossy()).unwrap_or_default();
        let (status, out, msg) = match &o.result {
            Ok(d @ (Done::Written(_) | Done::WrittenMany(_))) => (KNIFF_WRITTEN, d.written().and_then(|p| c(&p.to_string_lossy())), None),
            Ok(Done::Skipped(why)) => (KNIFF_SKIPPED, None, c(&self.tr.tr(why))),
            Err(e) => (KNIFF_FAILED, None, c(&self.tr.tr(e))),
        };
        (self.progress)(
            self.ctx.0,
            done,
            total,
            status,
            input.as_ptr(),
            out.as_ref().map_or(ptr::null(), |c| c.as_ptr()),
            msg.as_ref().map_or(ptr::null(), |c| c.as_ptr()),
        );
    }
    fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
    fn fraction(&self, overall: f64) {
        if let Some(f) = self.fraction {
            f(self.ctx.0, overall);
        }
    }
}

/// Work on one file, run in parallel.
pub type ParallelFn = Box<dyn Fn(&Path) -> Result<Done, String> + Send + Sync>;
/// Work on one file, run sequentially with progress and cancellation inside the file.
pub type SequentialFn = Box<dyn Fn(&Path, &FileCtx<'_>) -> Result<Done, String> + Send + Sync>;

/// Work on all files at once, producing one result (merging).
pub type CombinedFn = Box<dyn Fn(&[PathBuf], &FileCtx<'_>) -> Result<Done, String> + Send + Sync>;

/// How a tool processes its files.
pub enum Work {
    /// All files together into one result (e.g. merging PDFs, in the given order).
    Combined(CombinedFn),
    /// All files at once (short, single-threaded work: images).
    Parallel(ParallelFn),
    /// One after another with progress inside a file (long work using all cores: video).
    Sequential(SequentialFn),
}

/// Starts a job on its own thread. Error and skip messages that are msgids get translated in
/// the `domain` catalog. Release the job with [`kniff_job_finish`].
pub fn start_job(domain: &str, files: Vec<PathBuf>, cb: Callbacks, work: Work) -> *mut KniffJob {
    let cancel = Arc::new(AtomicBool::new(false));
    let ctx = Arc::new(Ctx(cb.ctx));
    let reporter = CallbackProgress {
        tr: Translator::from_env(domain),
        cancel: cancel.clone(),
        progress: cb.progress,
        fraction: cb.fraction,
        ctx: ctx.clone(),
    };
    let finished = cb.finished;
    let handle = std::thread::spawn(move || {
        let report = match work {
            Work::Parallel(f) => run_batch(&files, &reporter, f),
            Work::Sequential(f) => run_batch_sequential(&files, &reporter, f),
            Work::Combined(f) => {
                // One outcome, reported for the first file.
                let first: Vec<PathBuf> = files.first().cloned().into_iter().collect();
                run_batch_sequential(&first, &reporter, |_, ctx| f(&files, ctx))
            }
        };
        finished(ctx.0);
        report
    });
    Box::into_raw(Box::new(KniffJob { cancel, handle: Some(handle), tr: Translator::from_env(domain) }))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn kniff_job_cancel(job: *mut KniffJob) {
    // SAFETY: `job` is NULL or a live pointer from a `kniff_*_job_start`.
    if let Some(j) = unsafe { job.as_ref() } {
        j.cancel.store(true, Ordering::SeqCst);
    }
}

/// Waits for the job, frees it and returns a summary:
/// `{"succeeded", "skipped", "failed", "cancelled", "bytes_before", "bytes_after", "outputs": [..], "errors": [{"file", "message"}]}`
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kniff_job_finish(job: *mut KniffJob) -> *mut c_char {
    if job.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: `job` came from `Box::into_raw` and is released exactly once here.
    let mut job = unsafe { Box::from_raw(job) };
    guard(ptr::null_mut(), move || {
        let report = job.handle.take().and_then(|h| h.join().ok()).unwrap_or_default();
        let outputs: Vec<String> = report
            .outcomes
            .iter()
            .filter_map(|o| o.result.as_ref().ok())
            .flat_map(|d| d.paths().iter().map(|p| p.display().to_string()))
            .collect();
        let errors: Vec<_> = report
            .outcomes
            .iter()
            .filter_map(|o| o.result.as_ref().err().map(|e| json!({"file": o.input.display().to_string(), "message": job.tr.tr(e)})))
            .collect();
        let v = json!({
            "succeeded": report.succeeded(),
            "skipped": report.skipped(),
            "failed": report.failed(),
            "cancelled": report.cancelled,
            "bytes_before": report.bytes_before(),
            "bytes_after": report.bytes_after(),
            "outputs": outputs,
            "errors": errors,
        });
        owned(&v.to_string())
    })
}
