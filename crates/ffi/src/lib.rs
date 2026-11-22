//! C ABI for the Qt shells. Rules (as in kmark):
//! * every entry point catches panics; nothing unwinds into C++,
//! * strings returned to C++ are owned and released with [`kniff_string_free`],
//! * structured data crosses the boundary as JSON (presets, groups, job summaries),
//! * long work runs on a Rust thread and reports through C callbacks (from worker threads;
//!   the C++ side must forward them to the GUI thread).

#![allow(clippy::missing_safety_doc)]

use std::ffi::{CStr, CString, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use kniff_core::i18n::Translator;
use kniff_core::job::{BatchReport, Done, FileOutcome, Progress, run_batch};
use kniff_core::paths;
use kniff_core::preset::PresetFile;
use kniff_image_ops::{GROUPS, ImagePreset, ImagePresetFile, TOOL, default_presets, image_info, process, service_menu};
use serde_json::json;

// ---------------------------------------------------------------------------------------------
// helpers

unsafe fn cstr<'a>(p: *const c_char) -> &'a str {
    if p.is_null() {
        return "";
    }
    // SAFETY: the caller passes a NUL-terminated string valid for the duration of the call.
    unsafe { CStr::from_ptr(p) }.to_str().unwrap_or("")
}

fn owned(s: &str) -> *mut c_char {
    CString::new(s.replace('\0', "")).map_or(ptr::null_mut(), CString::into_raw)
}

fn guard<R>(default: R, f: impl FnOnce() -> R) -> R {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(default)
}

unsafe fn set_error(out: *mut *mut c_char, msg: &str) {
    if !out.is_null() {
        // SAFETY: `out` points to a writable `char*` provided by the caller.
        unsafe { *out = owned(msg) };
    }
}

/// Name of the GUI executable written into `Exec=` of the service menu.
const IMAGE_EXECUTABLE: &str = "kniff-image";

fn load_image_presets() -> ImagePresetFile {
    ImagePresetFile::load_or(TOOL, default_presets).unwrap_or_else(|_| default_presets())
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

/// Translation of `msgid` in the user's UI language (`domain`: `image`, `common`, …).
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
// image: presets & service menu

/// `{"menu_layout": "...", "top_level": bool, "presets": [...], "customised": bool}`
#[unsafe(no_mangle)]
pub extern "C" fn kniff_image_presets_json() -> *mut c_char {
    guard(ptr::null_mut(), || {
        let file = load_image_presets();
        let mut v = serde_json::to_value(&file).unwrap_or_default();
        v["customised"] = json!(ImagePresetFile::is_customised(TOOL));
        owned(&v.to_string())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn kniff_image_default_presets_json() -> *mut c_char {
    guard(ptr::null_mut(), || owned(&serde_json::to_string(&default_presets()).unwrap_or_default()))
}

/// `[{"id", "title" (translated), "icon"}]`
#[unsafe(no_mangle)]
pub extern "C" fn kniff_image_groups_json() -> *mut c_char {
    guard(ptr::null_mut(), || {
        let tr = Translator::from_env(TOOL);
        let groups: Vec<_> = GROUPS.iter().map(|g| json!({"id": g.id, "title": tr.tr(g.title), "icon": g.icon})).collect();
        owned(&serde_json::Value::Array(groups).to_string())
    })
}

/// Saves presets (JSON as returned by [`kniff_image_presets_json`]) and regenerates the user's
/// service menu. Returns 0 on success, otherwise sets `*error` (free with `kniff_string_free`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kniff_image_save_presets_json(json: *const c_char, error: *mut *mut c_char) -> i32 {
    let json = unsafe { cstr(json) };
    let result = guard(Err("internal error".to_owned()), || {
        let file: ImagePresetFile = serde_json::from_str(json).map_err(|e| e.to_string())?;
        file.save(TOOL).map_err(|e| e.to_string())?;
        service_menu(&file, IMAGE_EXECUTABLE).install(&paths::user_servicemenu_dir()).map_err(|e| e.to_string())?;
        Ok(())
    });
    match result {
        Ok(()) => 0,
        Err(e) => {
            unsafe { set_error(error, &e) };
            1
        }
    }
}

/// Back to the built-in presets: deletes the user's preset file and generated service menu,
/// so the packaged menu applies again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kniff_image_reset_presets(error: *mut *mut c_char) -> i32 {
    let result = guard(Err("internal error".to_owned()), || {
        let current = load_image_presets();
        ImagePresetFile::reset(TOOL).map_err(|e| e.to_string())?;
        service_menu(&current, IMAGE_EXECUTABLE).uninstall(&paths::user_servicemenu_dir()).map_err(|e| e.to_string())
    });
    match result {
        Ok(()) => 0,
        Err(e) => {
            unsafe { set_error(error, &e) };
            1
        }
    }
}

/// Called at start-up: regenerates the user's service menu if it was written by an older
/// version (after a package update).
#[unsafe(no_mangle)]
pub extern "C" fn kniff_image_refresh_servicemenu() {
    guard((), || {
        if !PresetFile::<kniff_image_ops::ImageParams>::is_customised(TOOL) {
            return;
        }
        let file = load_image_presets();
        let menu = service_menu(&file, IMAGE_EXECUTABLE);
        let dir = paths::user_servicemenu_dir();
        if menu.user_files_outdated(&dir) {
            let _ = menu.install(&dir);
        }
    });
}

/// Metadata of one image for display: `{"sections": [{"title", "rows": [[label, value]]}],
/// "gps": {"latitude", "longitude"} | null, "has_metadata": bool}` or `{"error": "…"}`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kniff_image_metadata_json(path: *const c_char) -> *mut c_char {
    let path = unsafe { cstr(path) };
    guard(ptr::null_mut(), || {
        let tr = Translator::from_env(TOOL);
        let v = match image_info(std::path::Path::new(path), &tr) {
            Ok(info) => serde_json::to_value(&info).unwrap_or_default(),
            Err(e) => json!({"error": e.to_string()}),
        };
        owned(&v.to_string())
    })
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
/// Called once when the job has ended (also after cancel), from the job thread.
pub type KniffFinishedFn = extern "C" fn(ctx: *mut c_void);

pub struct KniffJob {
    cancel: Arc<AtomicBool>,
    handle: Option<JoinHandle<BatchReport>>,
}

struct Ctx(*mut c_void);
// SAFETY: the context pointer is only handed back to the C++ callbacks, which are documented to
// be called from worker threads.
unsafe impl Send for Ctx {}
unsafe impl Sync for Ctx {}

struct CallbackProgress {
    tr: Translator,
    cancel: Arc<AtomicBool>,
    cb: KniffProgressFn,
    ctx: Arc<Ctx>,
}

impl Progress for CallbackProgress {
    fn file_done(&self, done: usize, total: usize, o: &FileOutcome) {
        let input = CString::new(o.input.to_string_lossy().replace('\0', "")).unwrap_or_default();
        let c = |s: &str| CString::new(s.replace('\0', "")).ok();
        let (status, out, msg) = match &o.result {
            Ok(Done::Written(p)) => (KNIFF_WRITTEN, c(&p.to_string_lossy()), None),
            Ok(Done::Skipped(why)) => (KNIFF_SKIPPED, None, c(&self.tr.tr(why))),
            Err(e) => (KNIFF_FAILED, None, c(e)),
        };
        let err = msg;
        (self.cb)(
            self.ctx.0,
            done,
            total,
            status,
            input.as_ptr(),
            out.as_ref().map_or(ptr::null(), |c| c.as_ptr()),
            err.as_ref().map_or(ptr::null(), |c| c.as_ptr()),
        );
    }
    fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
}

/// Starts processing `files` with one preset (JSON of a single preset object). Returns NULL if
/// the preset is invalid. Release with [`kniff_job_finish`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kniff_image_job_start(
    preset_json: *const c_char,
    files: *const *const c_char,
    count: usize,
    progress: KniffProgressFn,
    finished: KniffFinishedFn,
    ctx: *mut c_void,
) -> *mut KniffJob {
    let preset_json = unsafe { cstr(preset_json) };
    let mut paths_in = Vec::with_capacity(count);
    if !files.is_null() {
        for i in 0..count {
            // SAFETY: `files` points to `count` C strings.
            let p = unsafe { cstr(*files.add(i)) };
            if !p.is_empty() {
                paths_in.push(PathBuf::from(p));
            }
        }
    }
    guard(ptr::null_mut(), move || {
        let Ok(preset) = serde_json::from_str::<ImagePreset>(preset_json) else {
            return ptr::null_mut();
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let ctx = Arc::new(Ctx(ctx));
        let reporter = CallbackProgress { tr: Translator::from_env(TOOL), cancel: cancel.clone(), cb: progress, ctx: ctx.clone() };
        let handle = std::thread::spawn(move || {
            let report = run_batch(&paths_in, &reporter, |input| process(input, &preset.params, &preset.output).map_err(|e| e.to_string()));
            finished(ctx.0);
            report
        });
        Box::into_raw(Box::new(KniffJob { cancel, handle: Some(handle) }))
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn kniff_job_cancel(job: *mut KniffJob) {
    // SAFETY: `job` is NULL or a live pointer from `kniff_image_job_start`.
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
            .filter_map(|o| o.result.as_ref().ok().and_then(Done::written))
            .map(|p| p.display().to_string())
            .collect();
        let errors: Vec<_> = report
            .outcomes
            .iter()
            .filter_map(|o| o.result.as_ref().err().map(|e| json!({"file": o.input.display().to_string(), "message": e})))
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
