//! C ABI of kniff-image (static library linked into the `kniff-image` Qt shell).
//! Shared functions (strings, i18n, jobs) come from `kniff-ffi-core`.

#![allow(clippy::missing_safety_doc)]

use std::ffi::{c_char, c_void};
use std::ptr;

use kniff_core::i18n::Translator;
use kniff_core::preset::PresetFile;
use kniff_core::servicemenu::ServiceMenu;
use kniff_ffi_core::{Callbacks, KniffFinishedFn, KniffFractionFn, KniffJob, KniffProgressFn, Tool, Work, cstr, guard, owned};
use kniff_image_ops::{GROUPS, ImageParams, TOOL, default_presets, image_info, process, service_menu};
use serde_json::json;

pub use kniff_ffi_core::{kniff_job_cancel, kniff_job_finish, kniff_language, kniff_string_free, kniff_tr};

struct Image;

impl Tool for Image {
    type Params = ImageParams;
    const ID: &'static str = TOOL;
    const EXECUTABLE: &'static str = "kniff-image";
    fn defaults() -> PresetFile<ImageParams> {
        default_presets()
    }
    fn menu(file: &PresetFile<ImageParams>) -> ServiceMenu {
        service_menu(file, Self::EXECUTABLE)
    }
    fn groups() -> Vec<(&'static str, &'static str, &'static str)> {
        GROUPS.iter().map(|g| (g.id, g.title, g.icon)).collect()
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kniff_image_presets_json() -> *mut c_char {
    kniff_ffi_core::presets_json::<Image>()
}

#[unsafe(no_mangle)]
pub extern "C" fn kniff_image_default_presets_json() -> *mut c_char {
    kniff_ffi_core::default_presets_json::<Image>()
}

#[unsafe(no_mangle)]
pub extern "C" fn kniff_image_groups_json() -> *mut c_char {
    kniff_ffi_core::groups_json::<Image>()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn kniff_image_save_presets_json(json: *const c_char, error: *mut *mut c_char) -> i32 {
    unsafe { kniff_ffi_core::save_presets_json::<Image>(json, error) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn kniff_image_reset_presets(error: *mut *mut c_char) -> i32 {
    unsafe { kniff_ffi_core::reset_presets::<Image>(error) }
}

#[unsafe(no_mangle)]
pub extern "C" fn kniff_image_refresh_servicemenu() {
    kniff_ffi_core::refresh_servicemenu::<Image>();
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

/// Starts processing `files` with one preset (JSON of a single preset object). Returns NULL if
/// the preset is invalid. Release with `kniff_job_finish`. `fraction` may be NULL (unused here:
/// images are processed in parallel and report per file).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kniff_image_job_start(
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
        let Some(preset) = kniff_ffi_core::parse_preset::<Image>(preset_json) else {
            return ptr::null_mut();
        };
        let work = Work::Parallel(Box::new(move |input| process(input, &preset.params, &preset.output).map_err(|e| e.to_string())));
        kniff_ffi_core::start_job(TOOL, files, Callbacks { progress, fraction, finished, ctx }, work)
    })
}
