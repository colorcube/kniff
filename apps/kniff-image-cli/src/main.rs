//! `kniff-image-cli`: the image tool without GUI.
//!
//! ```text
//! kniff-image-cli run --preset resize-1280 a.jpg b.png
//! kniff-image-cli run --resize 1600 --quality 80 --strip --suffix _klein *.jpg
//! kniff-image-cli presets
//! kniff-image-cli servicemenu print --dir build/servicemenus
//! kniff-image-cli servicemenu install | uninstall
//! ```

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use kniff_core::i18n::Translator;
use kniff_core::job::{Done, FileOutcome, Progress, run_batch};
use kniff_core::output::OutputRule;
use kniff_core::paths;
use kniff_image_ops::{
    ImageParams, ImagePresetFile, OutFormat, ResizeMode, TOOL, Transform, default_presets, image_info, msgids, process, service_menu,
};

#[derive(Parser)]
#[command(name = "kniff-image-cli", version, about = "Resize, compress, convert, rotate images and strip metadata")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Process files with a preset or ad-hoc options.
    Run(RunArgs),
    /// List the presets (user presets if saved, otherwise the built-in ones).
    Presets {
        /// Print the full preset file as TOML.
        #[arg(long)]
        toml: bool,
    },
    /// Dolphin service menu.
    Servicemenu {
        #[command(subcommand)]
        action: MenuAction,
    },
    /// Show the metadata of images (camera, date, location, …).
    Info {
        /// Print JSON instead of text.
        #[arg(long)]
        json: bool,
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
    /// Print all msgids of the Rust side, one per line (for the translation template).
    Msgids,
}

#[derive(Subcommand)]
enum MenuAction {
    /// Write the menu files to a directory (default presets; used by the build for packaging).
    Print {
        #[arg(long)]
        dir: PathBuf,
        /// Executable written into Exec=.
        #[arg(long, default_value = "kniff-image")]
        exec: String,
    },
    /// Install the menu for the current presets into ~/.local/share/kio/servicemenus.
    Install {
        #[arg(long, default_value = "kniff-image")]
        exec: String,
    },
    /// Remove the user's generated menu files.
    Uninstall,
}

#[derive(clap::Args)]
struct RunArgs {
    /// Preset id (see `presets`). Other options are applied on top of it.
    #[arg(long)]
    preset: Option<String>,
    /// `1280` (longer side), `50%`, `800x600` (fit inside) or `1200x630!` (fill & crop).
    #[arg(long)]
    resize: Option<String>,
    #[arg(long)]
    quality: Option<u8>,
    #[arg(long, value_enum)]
    format: Option<FormatArg>,
    #[arg(long, value_enum)]
    rotate: Option<RotateArg>,
    #[arg(long)]
    strip: bool,
    #[arg(long)]
    progressive: bool,
    #[arg(long)]
    suffix: Option<String>,
    #[arg(long)]
    subdir: Option<String>,
    #[arg(long)]
    overwrite: bool,
    #[arg(required = true)]
    files: Vec<PathBuf>,
}

#[derive(Clone, Copy, ValueEnum)]
enum FormatArg {
    Keep,
    Jpeg,
    Png,
    Webp,
    Avif,
}

#[derive(Clone, Copy, ValueEnum)]
enum RotateArg {
    #[value(name = "90")]
    R90,
    #[value(name = "180")]
    R180,
    #[value(name = "270")]
    R270,
    FlipH,
    FlipV,
    Auto,
}

fn parse_resize(s: &str) -> Result<ResizeMode, String> {
    let bad = || format!("invalid --resize value: {s}");
    if let Some(p) = s.strip_suffix('%') {
        return Ok(ResizeMode::Percent { percent: p.trim().parse().map_err(|_| bad())? });
    }
    let (cover, s2) = match s.strip_suffix('!') {
        Some(r) => (true, r),
        None => (false, s),
    };
    if let Some((w, h)) = s2.split_once(['x', 'X', '×']) {
        let (width, height) = (w.trim().parse().map_err(|_| bad())?, h.trim().parse().map_err(|_| bad())?);
        return Ok(if cover { ResizeMode::Cover { width, height } } else { ResizeMode::Fit { width, height } });
    }
    Ok(ResizeMode::LongEdge { px: s.trim().parse().map_err(|_| bad())? })
}

struct Printer;
impl Progress for Printer {
    fn file_done(&self, done: usize, total: usize, o: &FileOutcome) {
        match &o.result {
            Ok(Done::Written(p)) => println!("[{done}/{total}] {} → {}", o.input.display(), p.display()),
            Ok(Done::WrittenMany(v)) => println!("[{done}/{total}] {} → {} files", o.input.display(), v.len()),
            Ok(Done::Skipped(why)) => println!("[{done}/{total}] {}: {}", o.input.display(), Translator::from_env(TOOL).tr(why)),
            Err(e) => eprintln!("[{done}/{total}] {}: {e}", o.input.display()),
        }
    }
}

fn load() -> Result<ImagePresetFile, String> {
    ImagePresetFile::load_or(TOOL, default_presets).map_err(|e| e.to_string())
}

fn run(args: RunArgs) -> Result<bool, String> {
    let presets = load()?;
    let (mut params, mut rule) = match &args.preset {
        Some(id) => {
            let p = presets.find(id).ok_or_else(|| format!("unknown preset: {id}"))?;
            (p.params.clone(), p.output.clone())
        }
        None => (ImageParams::default(), OutputRule::default()),
    };
    if let Some(r) = &args.resize {
        params.resize = Some(parse_resize(r)?);
    }
    if args.quality.is_some() {
        params.quality = args.quality;
    }
    if let Some(f) = args.format {
        params.format = match f {
            FormatArg::Keep => OutFormat::Keep,
            FormatArg::Jpeg => OutFormat::Jpeg,
            FormatArg::Png => OutFormat::Png,
            FormatArg::Webp => OutFormat::Webp,
            FormatArg::Avif => OutFormat::Avif,
        };
    }
    if let Some(r) = args.rotate {
        params.transform = Some(match r {
            RotateArg::R90 => Transform::Rotate90,
            RotateArg::R180 => Transform::Rotate180,
            RotateArg::R270 => Transform::Rotate270,
            RotateArg::FlipH => Transform::FlipHorizontal,
            RotateArg::FlipV => Transform::FlipVertical,
            RotateArg::Auto => Transform::Auto,
        });
    }
    params.strip_metadata |= args.strip;
    params.progressive |= args.progressive;
    if let Some(s) = args.suffix {
        rule.suffix = s;
    }
    if args.subdir.is_some() {
        rule.subdir = args.subdir;
    }
    rule.overwrite |= args.overwrite;

    let report = run_batch(&args.files, &Printer, |input| process(input, &params, &rule).map_err(|e| e.to_string()));
    let (before, after) = (report.bytes_before(), report.bytes_after());
    if before > 0 {
        println!(
            "{} ok, {} skipped, {} failed — {} kB → {} kB",
            report.succeeded(),
            report.skipped(),
            report.failed(),
            before / 1024,
            after / 1024
        );
    }
    Ok(report.failed() == 0)
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.cmd {
        Cmd::Run(args) => run(args),
        Cmd::Presets { toml } => load().and_then(|file| {
            if toml {
                print!("{}", file.to_toml().map_err(|e| e.to_string())?);
            } else {
                let tr = Translator::from_env(TOOL);
                for p in &file.presets {
                    println!("{:<16} {:<10} {}{}", p.id, p.group, p.display_name(&tr), if p.in_menu { "" } else { "  (hidden)" });
                }
            }
            Ok(true)
        }),
        Cmd::Servicemenu { action } => (|| {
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
                    service_menu(&load()?, "kniff-image").uninstall(&paths::user_servicemenu_dir()).map_err(|e| e.to_string())?
                }
            }
            Ok(true)
        })(),
        Cmd::Info { json, files } => (|| {
            let tr = Translator::from_env(TOOL);
            for f in &files {
                let info = image_info(f, &tr).map_err(|e| format!("{}: {e}", f.display()))?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&info).map_err(|e| e.to_string())?);
                    continue;
                }
                for sec in &info.sections {
                    println!("{}", sec.title);
                    for (k, v) in &sec.rows {
                        println!("  {k:<24} {v}");
                    }
                }
                if let Some(g) = &info.gps {
                    println!("  https://www.openstreetmap.org/?mlat={0}&mlon={1}#map=15/{0}/{1}", g.latitude, g.longitude);
                }
                println!();
            }
            Ok(true)
        })(),
        Cmd::Msgids => {
            for id in msgids() {
                println!("{id}");
            }
            Ok(true)
        }
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(2),
        Err(e) => {
            eprintln!("kniff-image-cli: {e}");
            ExitCode::FAILURE
        }
    }
}
