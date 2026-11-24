//! C ABI of kniff-video (static library linked into the `kniff-video` Qt shell).
//! Shared functions (strings, i18n, jobs) come from `kniff-ffi-core`.

#![allow(clippy::missing_safety_doc)]

use std::ffi::{c_char, c_void};
use std::ptr;

use kniff_core::preset::PresetFile;
use kniff_core::servicemenu::ServiceMenu;
use kniff_ffi_core::{Callbacks, KniffFinishedFn, KniffFractionFn, KniffJob, KniffProgressFn, Tool, Work, cstr, guard};
use kniff_video_ops::{GROUPS, TOOL, VideoError, VideoParams, default_presets, ffmpeg_available, process, service_menu};

pub use kniff_ffi_core::{kniff_job_cancel, kniff_job_finish, kniff_language, kniff_string_free, kniff_tr};

struct Video;

impl Tool for Video {
    type Params = VideoParams;
    const ID: &'static str = TOOL;
    const EXECUTABLE: &'static str = "kniff-video";
    fn defaults() -> PresetFile<VideoParams> {
        default_presets()
    }
    fn menu(file: &PresetFile<VideoParams>) -> ServiceMenu {
        service_menu(file, Self::EXECUTABLE)
    }
    fn groups() -> Vec<(&'static str, &'static str, &'static str)> {
        GROUPS.iter().map(|g| (g.id, g.title, g.icon)).collect()
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kniff_video_presets_json() -> *mut c_char {
    kniff_ffi_core::presets_json::<Video>()
}

#[unsafe(no_mangle)]
pub extern "C" fn kniff_video_default_presets_json() -> *mut c_char {
    kniff_ffi_core::default_presets_json::<Video>()
}

#[unsafe(no_mangle)]
pub extern "C" fn kniff_video_groups_json() -> *mut c_char {
    kniff_ffi_core::groups_json::<Video>()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn kniff_video_save_presets_json(json: *const c_char, error: *mut *mut c_char) -> i32 {
    unsafe { kniff_ffi_core::save_presets_json::<Video>(json, error) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn kniff_video_reset_presets(error: *mut *mut c_char) -> i32 {
    unsafe { kniff_ffi_core::reset_presets::<Video>(error) }
}

#[unsafe(no_mangle)]
pub extern "C" fn kniff_video_refresh_servicemenu() {
    kniff_ffi_core::refresh_servicemenu::<Video>();
}

/// 1 if ffmpeg is installed (the GUI warns otherwise).
#[unsafe(no_mangle)]
pub extern "C" fn kniff_video_ffmpeg_available() -> i32 {
    guard(0, || i32::from(ffmpeg_available()))
}

/// Starts processing `files` one after another with one preset (JSON of a single preset
/// object). `fraction` reports progress within the current video and may be NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kniff_video_job_start(
    preset_json: *const c_char,
    files: *const *const c_char,
    count: usize,
    progress: KniffProgressFn,
    fraction: Option<KniffFractionFn>,
    finished: KniffFinishedFn,
    ctx: *mut c_void,
) -> *mut KniffJob {
    let preset_json = unsafe { cstr(preset_json) };
    let files = unsafe { kniff_ffi_core::read_files(files, count) };
    guard(ptr::null_mut(), move || {
        let Some(preset) = kniff_ffi_core::parse_preset::<Video>(preset_json) else {
            return ptr::null_mut();
        };
        let work = Work::Sequential(Box::new(move |input, ctx| {
            // Our own messages are msgids; the job translates them.
            process(input, &preset.params, &preset.output, ctx)
                .map_err(|e: VideoError| e.msgid().map_or_else(|| e.to_string(), str::to_owned))
        }));
        kniff_ffi_core::start_job(TOOL, files, Callbacks { progress, fraction, finished, ctx }, work)
    })
}
