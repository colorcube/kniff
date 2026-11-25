//! Batch execution with progress and cancellation.
//!
//! * [`run_batch`]: files in parallel (images: each file is quick and single-threaded),
//! * [`run_batch_sequential`]: one file after another (videos: ffmpeg uses all cores itself),
//!   with progress *within* a file and cancellation that the work function can poll.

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
    /// Overall progress `0.0..=1.0`, including progress within the current file (sequential
    /// batches only).
    fn fraction(&self, _overall: f64) {}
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
    /// Several files from one input (split, page images, extracted images).
    WrittenMany(Vec<PathBuf>),
    /// Nothing written on purpose (e.g. the result would be larger than the original).
    Skipped(String),
}

impl Done {
    /// The first written file.
    pub fn written(&self) -> Option<&Path> {
        self.paths().first().map(PathBuf::as_path)
    }
    /// All written files.
    pub fn paths(&self) -> &[PathBuf] {
        match self {
            Done::Written(p) => std::slice::from_ref(p),
            Done::WrittenMany(v) => v,
            Done::Skipped(_) => &[],
        }
    }
    /// Total size of the written files.
    pub fn bytes(&self) -> u64 {
        self.paths().iter().filter_map(|p| std::fs::metadata(p).ok()).map(|m| m.len()).sum()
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
        self.outcomes.iter().filter(|o| matches!(o.result, Ok(Done::Written(_) | Done::WrittenMany(_)))).count()
    }
    pub fn skipped(&self) -> usize {
        self.outcomes.iter().filter(|o| matches!(o.result, Ok(Done::Skipped(_)))).count()
    }
    pub fn failed(&self) -> usize {
        self.outcomes.iter().filter(|o| o.result.is_err()).count()
    }
    /// Size of the inputs that produced a file.
    pub fn bytes_before(&self) -> u64 {
        self.outcomes.iter().filter(|o| matches!(o.result, Ok(Done::Written(_) | Done::WrittenMany(_)))).map(|o| o.bytes_before).sum()
    }
    pub fn bytes_after(&self) -> u64 {
        self.outcomes.iter().filter(|o| matches!(o.result, Ok(Done::Written(_) | Done::WrittenMany(_)))).map(|o| o.bytes_after).sum()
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
            let bytes_after = result.as_ref().map_or(0, Done::bytes);
            let outcome = FileOutcome { input: input.clone(), result, bytes_before, bytes_after };
            let n = done.fetch_add(1, Ordering::SeqCst) + 1;
            progress.file_done(n, total, &outcome);
            Some(outcome)
        })
        .collect();
    let cancelled = outcomes.iter().any(Option::is_none);
    BatchReport { outcomes: outcomes.into_iter().flatten().collect(), cancelled }
}

/// What the work function of [`run_batch_sequential`] sees of the batch.
pub struct FileCtx<'a> {
    progress: &'a dyn Progress,
    index: usize,
    total: usize,
}

impl FileCtx<'_> {
    /// Progress within the current file, `0.0..=1.0`.
    pub fn set_fraction(&self, f: f64) {
        let f = if f.is_finite() { f.clamp(0.0, 1.0) } else { 0.0 };
        self.progress.fraction((self.index as f64 + f) / self.total.max(1) as f64);
    }
    /// The user cancelled: stop the current file and clean up.
    pub fn is_cancelled(&self) -> bool {
        self.progress.is_cancelled()
    }
}

/// Runs `work` for every file, one after another. A file interrupted by cancellation is not
/// reported (it counts as not processed); `work` should remove partial output itself.
pub fn run_batch_sequential<F>(files: &[PathBuf], progress: &dyn Progress, work: F) -> BatchReport
where
    F: Fn(&Path, &FileCtx<'_>) -> Result<Done, String>,
{
    let total = files.len();
    let mut report = BatchReport::default();
    for (index, input) in files.iter().enumerate() {
        if progress.is_cancelled() {
            report.cancelled = true;
            break;
        }
        let ctx = FileCtx { progress, index, total };
        ctx.set_fraction(0.0);
        let bytes_before = std::fs::metadata(input).map(|m| m.len()).unwrap_or(0);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(input, &ctx)))
            .unwrap_or_else(|_| Err("internal error".to_owned()));
        if result.is_err() && progress.is_cancelled() {
            report.cancelled = true;
            break;
        }
        let bytes_after = result.as_ref().map_or(0, Done::bytes);
        let outcome = FileOutcome { input: input.clone(), result, bytes_before, bytes_after };
        progress.file_done(index + 1, total, &outcome);
        report.outcomes.push(outcome);
    }
    progress.fraction(1.0);
    report
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::AtomicBool;

    use super::*;

    #[derive(Default)]
    struct Rec {
        fractions: Mutex<Vec<f64>>,
        done: Mutex<Vec<usize>>,
        cancel: AtomicBool,
    }
    impl Progress for Rec {
        fn file_done(&self, done: usize, _: usize, _: &FileOutcome) {
            self.done.lock().unwrap().push(done);
        }
        fn is_cancelled(&self) -> bool {
            self.cancel.load(Ordering::SeqCst)
        }
        fn fraction(&self, f: f64) {
            self.fractions.lock().unwrap().push(f);
        }
    }

    #[test]
    fn sequential_reports_overall_fraction() {
        let rec = Rec::default();
        let files = vec![PathBuf::from("a"), PathBuf::from("b")];
        let report = run_batch_sequential(&files, &rec, |p, ctx| {
            ctx.set_fraction(0.5);
            Ok(Done::Written(p.to_path_buf()))
        });
        assert_eq!(report.outcomes.len(), 2);
        assert_eq!(*rec.fractions.lock().unwrap(), vec![0.0, 0.25, 0.5, 0.75, 1.0]);
        assert_eq!(*rec.done.lock().unwrap(), vec![1, 2]);
    }

    #[test]
    fn cancel_inside_a_file_drops_it() {
        let rec = Rec::default();
        let files = vec![PathBuf::from("a"), PathBuf::from("b")];
        let report = run_batch_sequential(&files, &rec, |_, ctx| {
            rec.cancel.store(true, Ordering::SeqCst);
            assert!(ctx.is_cancelled());
            Err("cancelled".into())
        });
        assert!(report.cancelled);
        assert!(report.outcomes.is_empty());
    }
}
