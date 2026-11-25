//! `kniff-pdf-cli`: the PDF tool without GUI.
//!
//! ```text
//! kniff-pdf-cli run --preset scan-8 scan.pdf
//! kniff-pdf-cli run --preset merge a.pdf b.pdf c.pdf      # sorted by name
//! kniff-pdf-cli merge --keep-order c.pdf a.pdf            # in this order
//! kniff-pdf-cli run --pages "1-3, 7" doc.pdf              # extract pages
//! kniff-pdf-cli servicemenu print --dir build/servicemenus
//! ```

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use kniff_core::i18n::Translator;
use kniff_core::job::{Done, FileOutcome, Progress, run_batch_sequential};
use kniff_core::output::OutputRule;
use kniff_core::paths;
use kniff_pdf_ops::{
    Action, PdfError, PdfParams, PdfPresetFile, TOOL, default_presets, merge, msgids, natural_sort, process, service_menu,
};

#[derive(Parser)]
#[command(name = "kniff-pdf-cli", version, about = "Merge, split, rotate, compress and export PDFs")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Process PDFs with a preset (or --pages to extract pages).
    Run {
        #[arg(long)]
        preset: Option<String>,
        /// Extract these pages ("1-3, 5", "odd", "even", "last").
        #[arg(long)]
        pages: Option<String>,
        #[arg(long)]
        suffix: Option<String>,
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
    /// Merge PDFs into one (sorted by name unless --keep-order).
    Merge {
        #[arg(long)]
        keep_order: bool,
        #[arg(long, default_value = "_merged")]
        suffix: String,
        #[arg(required = true, num_args = 2..)]
        files: Vec<PathBuf>,
    },
    /// List the presets.
    Presets {
        #[arg(long)]
        toml: bool,
    },
    /// Dolphin service menu.
    Servicemenu {
        #[command(subcommand)]
        action: MenuAction,
    },
    /// Print all msgids of the Rust side, one per line (for the translation template).
    Msgids,
}

#[derive(Subcommand)]
enum MenuAction {
    Print {
        #[arg(long)]
        dir: PathBuf,
        #[arg(long, default_value = "kniff-pdf")]
        exec: String,
    },
    Install {
        #[arg(long, default_value = "kniff-pdf")]
        exec: String,
    },
    Uninstall,
}

struct Printer;
impl Progress for Printer {
    fn file_done(&self, done: usize, total: usize, o: &FileOutcome) {
        let tr = Translator::from_env(TOOL);
        match &o.result {
            Ok(Done::Written(p)) => println!("[{done}/{total}] {} → {}", o.input.display(), p.display()),
            Ok(Done::WrittenMany(v)) => println!("[{done}/{total}] {} → {} files", o.input.display(), v.len()),
            Ok(Done::Skipped(why)) => println!("[{done}/{total}] {}: {}", o.input.display(), tr.tr(why)),
            Err(e) => eprintln!("[{done}/{total}] {}: {}", o.input.display(), tr.tr(e)),
        }
    }
}

fn message(e: PdfError) -> String {
    e.msgid().map_or_else(|| e.to_string(), str::to_owned)
}

fn load() -> Result<PdfPresetFile, String> {
    PdfPresetFile::load_or(TOOL, default_presets).map_err(|e| e.to_string())
}

fn main() -> ExitCode {
    let result: Result<bool, String> = (|| match Cli::parse().cmd {
        Cmd::Run { preset, pages, suffix, mut files } => {
            let presets = load()?;
            let (mut params, mut rule) = match (&preset, &pages) {
                (Some(id), _) => {
                    let p = presets.find(id).ok_or_else(|| format!("unknown preset: {id}"))?;
                    (p.params.clone(), p.output.clone())
                }
                (None, Some(_)) => (PdfParams::default(), OutputRule::suffix("_pages")),
                (None, None) => return Err("give --preset or --pages".into()),
            };
            if let Some(p) = pages {
                params.action = Action::ExtractPages { pages: p };
            }
            if let Some(s) = suffix {
                rule.suffix = s;
            }
            let report = if let Action::Merge { keep_order } = params.action {
                if !keep_order {
                    natural_sort(&mut files);
                }
                let first = vec![files[0].clone()];
                run_batch_sequential(&first, &Printer, |_, ctx| merge(&files, &rule, ctx).map_err(message))
            } else {
                run_batch_sequential(&files, &Printer, |input, ctx| process(input, &params, &rule, ctx).map_err(message))
            };
            Ok(report.failed() == 0)
        }
        Cmd::Merge { keep_order, suffix, mut files } => {
            if !keep_order {
                natural_sort(&mut files);
            }
            let rule = OutputRule::suffix(&suffix);
            let first = vec![files[0].clone()];
            let report = run_batch_sequential(&first, &Printer, |_, ctx| merge(&files, &rule, ctx).map_err(message));
            Ok(report.failed() == 0)
        }
        Cmd::Presets { toml } => {
            let file = load()?;
            if toml {
                print!("{}", file.to_toml().map_err(|e| e.to_string())?);
            } else {
                let tr = Translator::from_env(TOOL);
                for p in &file.presets {
                    println!("{:<16} {:<9} {}{}", p.id, p.group, p.display_name(&tr), if p.in_menu { "" } else { "  (hidden)" });
                }
            }
            Ok(true)
        }
        Cmd::Servicemenu { action } => {
            match action {
                MenuAction::Print { dir, exec } => {
                    for p in service_menu(&default_presets(), &exec).install(&dir).map_err(|e| e.to_string())? {
                        println!("{}", p.display());
                    }
                }
                MenuAction::Install { exec } => {
                    for p in service_menu(&load()?, &exec).install(&paths::user_servicemenu_dir()).map_err(|e| e.to_string())? {
                        println!("{}", p.display());
                    }
                }
                MenuAction::Uninstall => {
                    service_menu(&load()?, "kniff-pdf").uninstall(&paths::user_servicemenu_dir()).map_err(|e| e.to_string())?
                }
            }
            Ok(true)
        }
        Cmd::Msgids => {
            for id in msgids() {
                println!("{id}");
            }
            Ok(true)
        }
    })();
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(2),
        Err(e) => {
            eprintln!("kniff-pdf-cli: {e}");
            ExitCode::FAILURE
        }
    }
}
