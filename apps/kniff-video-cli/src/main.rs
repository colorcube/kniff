//! `kniff-video-cli`: the video tool without GUI.
//!
//! ```text
//! kniff-video-cli run --preset share clip.mp4
//! kniff-video-cli run --size 25 --max 720 clip.mov
//! kniff-video-cli run --quality small --codec h265 clip.mp4
//! kniff-video-cli probe clip.mp4
//! kniff-video-cli servicemenu print --dir build/servicemenus
//! ```

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use kniff_core::i18n::Translator;
use kniff_core::job::{Done, FileOutcome, Progress, run_batch_sequential};
use kniff_core::output::OutputRule;
use kniff_core::paths;
use kniff_video_ops::{
    Codec, Level, Mode, TOOL, VideoParams, VideoPresetFile, default_presets, ffmpeg_available, msgids, probe, process, service_menu,
};

#[derive(Parser)]
#[command(name = "kniff-video-cli", version, about = "Compress and convert videos, remove or extract audio (uses ffmpeg)")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Process videos with a preset or ad-hoc options.
    Run(RunArgs),
    /// List the presets (user presets if saved, otherwise the built-in ones).
    Presets {
        #[arg(long)]
        toml: bool,
    },
    /// Show what ffprobe reports (duration, size, codecs).
    Probe {
        #[arg(required = true)]
        files: Vec<PathBuf>,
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
    /// Write the menu files for the default presets to a directory (packaging).
    Print {
        #[arg(long)]
        dir: PathBuf,
        #[arg(long, default_value = "kniff-video")]
        exec: String,
    },
    /// Install the menu for the current presets into ~/.local/share/kio/servicemenus.
    Install {
        #[arg(long, default_value = "kniff-video")]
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
    /// Compress to a quality level.
    #[arg(long, value_enum)]
    quality: Option<LevelArg>,
    /// Compress to a file size in MB.
    #[arg(long)]
    size: Option<f64>,
    /// Limit for the shorter side (720 = 720p).
    #[arg(long)]
    max: Option<u32>,
    /// Frame rate limit.
    #[arg(long)]
    fps: Option<u32>,
    #[arg(long, value_enum)]
    codec: Option<CodecArg>,
    /// Audio bitrate in kbit/s.
    #[arg(long)]
    audio: Option<u32>,
    #[arg(long)]
    remove_audio: bool,
    #[arg(long)]
    extract_audio: bool,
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
enum LevelArg {
    High,
    Medium,
    Small,
}

#[derive(Clone, Copy, ValueEnum)]
enum CodecArg {
    H264,
    H265,
    Av1,
}

struct Printer;
impl Progress for Printer {
    fn file_done(&self, done: usize, total: usize, o: &FileOutcome) {
        let tr = Translator::from_env(TOOL);
        eprint!("\r\x1b[K");
        match &o.result {
            Ok(Done::Written(p)) => println!("[{done}/{total}] {} → {}", o.input.display(), p.display()),
            Ok(Done::WrittenMany(v)) => println!("[{done}/{total}] {} → {} files", o.input.display(), v.len()),
            Ok(Done::Skipped(why)) => println!("[{done}/{total}] {}: {}", o.input.display(), tr.tr(why)),
            Err(e) => eprintln!("[{done}/{total}] {}: {}", o.input.display(), tr.tr(e)),
        }
    }
    fn fraction(&self, overall: f64) {
        eprint!("\r{:5.1} %", overall * 100.0);
        let _ = std::io::stderr().flush();
    }
}

fn load() -> Result<VideoPresetFile, String> {
    VideoPresetFile::load_or(TOOL, default_presets).map_err(|e| e.to_string())
}

fn run(a: RunArgs) -> Result<bool, String> {
    if !ffmpeg_available() {
        return Err("ffmpeg is not installed".into());
    }
    let presets = load()?;
    let (mut params, mut rule) = match &a.preset {
        Some(id) => {
            let p = presets.find(id).ok_or_else(|| format!("unknown preset: {id}"))?;
            (p.params.clone(), p.output.clone())
        }
        None => (VideoParams::default(), OutputRule::suffix("_small")),
    };
    if let Some(l) = a.quality {
        params.mode = Mode::Quality {
            level: match l {
                LevelArg::High => Level::High,
                LevelArg::Medium => Level::Medium,
                LevelArg::Small => Level::Small,
            },
        };
    }
    if let Some(mb) = a.size {
        params.mode = Mode::TargetSize { megabytes: mb };
    }
    if a.extract_audio {
        params.mode = Mode::ExtractAudio;
    }
    if a.remove_audio {
        if matches!(params.mode, Mode::Quality { .. } | Mode::TargetSize { .. }) && (a.quality.is_some() || a.size.is_some()) {
            params.remove_audio = true;
        } else {
            params.mode = Mode::RemoveAudio;
        }
    }
    if a.max.is_some() {
        params.max_size = a.max;
    }
    if a.fps.is_some() {
        params.max_fps = a.fps;
    }
    if let Some(c) = a.codec {
        params.codec = match c {
            CodecArg::H264 => Codec::H264,
            CodecArg::H265 => Codec::H265,
            CodecArg::Av1 => Codec::Av1,
        };
    }
    if let Some(k) = a.audio {
        params.audio_kbps = k;
    }
    if let Some(s) = a.suffix {
        rule.suffix = s;
    }
    if a.subdir.is_some() {
        rule.subdir = a.subdir;
    }
    rule.overwrite |= a.overwrite;

    let report = run_batch_sequential(&a.files, &Printer, |input, ctx| {
        process(input, &params, &rule, ctx).map_err(|e| e.msgid().map_or_else(|| e.to_string(), str::to_owned))
    });
    eprint!("\r\x1b[K");
    let (before, after) = (report.bytes_before(), report.bytes_after());
    if before > 0 {
        println!(
            "{} ok, {} skipped, {} failed — {:.1} MB → {:.1} MB",
            report.succeeded(),
            report.skipped(),
            report.failed(),
            before as f64 / 1048576.0,
            after as f64 / 1048576.0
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
                    println!("{:<14} {:<9} {}{}", p.id, p.group, p.display_name(&tr), if p.in_menu { "" } else { "  (hidden)" });
                }
            }
            Ok(true)
        }),
        Cmd::Probe { files } => (|| {
            for f in &files {
                let p = probe(f).map_err(|e| format!("{}: {e}", f.display()))?;
                println!(
                    "{}: {:.1} s, {}×{} @ {:.2} fps, video {}, audio {}",
                    f.display(),
                    p.duration,
                    p.width,
                    p.height,
                    p.fps,
                    p.video_codec.as_deref().unwrap_or("-"),
                    p.audio_codec.as_deref().unwrap_or("-")
                );
            }
            Ok(true)
        })(),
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
                    service_menu(&load()?, "kniff-video").uninstall(&paths::user_servicemenu_dir()).map_err(|e| e.to_string())?
                }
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
            eprintln!("kniff-video-cli: {e}");
            ExitCode::FAILURE
        }
    }
}
