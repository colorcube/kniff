//! Batch execution: all selected files are processed in parallel, progress is reported per file,
//! and cancellation is checked before each file starts.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use rayon::prelude::*;

/// Receives progress from worker threads.
pub trait Progress: Sync {
    /// A file finished (`done` of `total`).
    fn file_done(&self, done: usize, total: usize, outcome: &FileOutcome);
    fn is_cancelled(&self) -> bool {
        false
    }
}

/// No progress output.
pub struct Silent;
impl Progress for Silent {
    fn file_done(&self, _: usize, _: usize, _: &FileOutcome) {}
}

/// Successful result of one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Done {
    Written(PathBuf),
    /// Nothing written on purpose (e.g. the result would be larger than the original).
    Skipped(String),
}

impl Done {
    pub fn written(&self) -> Option<&Path> {
        match self {
            Done::Written(p) => Some(p),
            Done::Skipped(_) => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct FileOutcome {
    pub input: PathBuf,
    /// What happened, or the error message.
    pub result: Result<Done, String>,
    /// Size before/after in bytes (0 if unknown).
    pub bytes_before: u64,
    pub bytes_after: u64,
}

#[derive(Debug, Clone, Default)]
pub struct BatchReport {
    pub outcomes: Vec<FileOutcome>,
    pub cancelled: bool,
}

impl BatchReport {
    pub fn succeeded(&self) -> usize {
        self.outcomes.iter().filter(|o| matches!(o.result, Ok(Done::Written(_)))).count()
    }
    pub fn skipped(&self) -> usize {
        self.outcomes.iter().filter(|o| matches!(o.result, Ok(Done::Skipped(_)))).count()
    }
    pub fn failed(&self) -> usize {
        self.outcomes.iter().filter(|o| o.result.is_err()).count()
    }
    /// Size of the inputs that produced a file.
    pub fn bytes_before(&self) -> u64 {
        self.outcomes.iter().filter(|o| matches!(o.result, Ok(Done::Written(_)))).map(|o| o.bytes_before).sum()
    }
    pub fn bytes_after(&self) -> u64 {
        self.outcomes.iter().filter(|o| matches!(o.result, Ok(Done::Written(_)))).map(|o| o.bytes_after).sum()
    }
}

/// Runs `work` for every file in parallel.
pub fn run_batch<F>(files: &[PathBuf], progress: &dyn Progress, work: F) -> BatchReport
where
    F: Fn(&Path) -> Result<Done, String> + Sync,
{
    let total = files.len();
    let done = AtomicUsize::new(0);
    let outcomes: Vec<Option<FileOutcome>> = files
        .par_iter()
        .map(|input| {
            if progress.is_cancelled() {
                return None;
            }
            let bytes_before = std::fs::metadata(input).map(|m| m.len()).unwrap_or(0);
            let result =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(input))).unwrap_or_else(|_| Err("internal error".to_owned()));
            let bytes_after =
                result.as_ref().ok().and_then(Done::written).and_then(|p| std::fs::metadata(p).ok()).map(|m| m.len()).unwrap_or(0);
            let outcome = FileOutcome { input: input.clone(), result, bytes_before, bytes_after };
            let n = done.fetch_add(1, Ordering::SeqCst) + 1;
            progress.file_done(n, total, &outcome);
            Some(outcome)
        })
        .collect();
    let cancelled = outcomes.iter().any(Option::is_none);
    BatchReport { outcomes: outcomes.into_iter().flatten().collect(), cancelled }
}
