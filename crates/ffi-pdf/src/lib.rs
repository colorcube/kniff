//! C ABI of kniff-pdf (static library linked into the `kniff-pdf` Qt shell).
//! Shared functions (strings, i18n, jobs) come from `kniff-ffi-core`.

#![allow(clippy::missing_safety_doc)]

use std::ffi::{c_char, c_void};
use std::ptr;

use kniff_core::preset::PresetFile;
use kniff_core::servicemenu::ServiceMenu;
use kniff_ffi_core::{Callbacks, KniffFinishedFn, KniffFractionFn, KniffJob, KniffProgressFn, Tool, Work, cstr, guard};
use kniff_pdf_ops::{Action, GROUPS, PdfError, PdfParams, TOOL, default_presets, merge, natural_sort, process, service_menu};

pub use kniff_ffi_core::{kniff_job_cancel, kniff_job_finish, kniff_language, kniff_string_free, kniff_tr};

struct Pdf;

impl Tool for Pdf {
    type Params = PdfParams;
    const ID: &'static str = TOOL;
    const EXECUTABLE: &'static str = "kniff-pdf";
    fn defaults() -> PresetFile<PdfParams> {
        default_presets()
    }
    fn menu(file: &PresetFile<PdfParams>) -> ServiceMenu {
        service_menu(file, Self::EXECUTABLE)
    }
    fn groups() -> Vec<(&'static str, &'static str, &'static str)> {
        GROUPS.iter().map(|g| (g.id, g.title, g.icon)).collect()
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kniff_pdf_presets_json() -> *mut c_char {
    kniff_ffi_core::presets_json::<Pdf>()
}

#[unsafe(no_mangle)]
pub extern "C" fn kniff_pdf_default_presets_json() -> *mut c_char {
    kniff_ffi_core::default_presets_json::<Pdf>()
}

#[unsafe(no_mangle)]
pub extern "C" fn kniff_pdf_groups_json() -> *mut c_char {
    kniff_ffi_core::groups_json::<Pdf>()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn kniff_pdf_save_presets_json(json: *const c_char, error: *mut *mut c_char) -> i32 {
    unsafe { kniff_ffi_core::save_presets_json::<Pdf>(json, error) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn kniff_pdf_reset_presets(error: *mut *mut c_char) -> i32 {
    unsafe { kniff_ffi_core::reset_presets::<Pdf>(error) }
}

#[unsafe(no_mangle)]
pub extern "C" fn kniff_pdf_refresh_servicemenu() {
    kniff_ffi_core::refresh_servicemenu::<Pdf>();
}

fn message(e: PdfError) -> String {
    e.msgid().map_or_else(|| e.to_string(), str::to_owned)
}

/// Starts a job with one preset (JSON of a single preset object). Merging combines all files
/// into one; everything else handles one PDF after another. `fraction` may be NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kniff_pdf_job_start(
    preset_json: *const c_char,
    files: *const *const c_char,
    count: usize,
    progress: KniffProgressFn,
    fraction: Option<KniffFractionFn>,
    finished: KniffFinishedFn,
    ctx: *mut c_void,
) -> *mut KniffJob {
    let preset_json = unsafe { cstr(preset_json) };
    let mut files = unsafe { kniff_ffi_core::read_files(files, count) };
    guard(ptr::null_mut(), move || {
        let Some(preset) = kniff_ffi_core::parse_preset::<Pdf>(preset_json) else {
            return ptr::null_mut();
        };
        let work = match preset.params.action {
            Action::Merge { keep_order } => {
                if !keep_order {
                    natural_sort(&mut files);
                }
                let rule = preset.output.clone();
                Work::Combined(Box::new(move |all, ctx| merge(all, &rule, ctx).map_err(message)))
            }
            _ => Work::Sequential(Box::new(move |input, ctx| process(input, &preset.params, &preset.output, ctx).map_err(message))),
        };
        kniff_ffi_core::start_job(TOOL, files, Callbacks { progress, fraction, finished, ctx }, work)
    })
}
