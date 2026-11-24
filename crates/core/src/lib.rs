//! Shared core of the kniff tools.
//!
//! * [`i18n`]: gettext `.po` catalogs embedded at build time, language detection
//! * [`preset`]: user-editable presets stored as TOML in `~/.config/kniff/`
//! * [`output`]: where a result goes (suffix, subfolder, never overwrite by default)
//! * [`job`]: parallel batch execution with progress and cancellation
//! * [`servicemenu`]: generates the Dolphin service menu `.desktop` file from the presets

pub mod i18n;
pub mod job;
pub mod output;
pub mod paths;
pub mod preset;
pub mod servicemenu;

pub use job::{BatchReport, Done, FileCtx, FileOutcome, Progress, run_batch, run_batch_sequential};
pub use output::{OutputRule, target_path};
