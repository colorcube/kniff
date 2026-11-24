//! Video operations for `kniff-video`. Everything runs through the system ffmpeg; this crate
//! picks the encoder, builds the command line and reports progress.

pub mod ffmpeg;
mod params;
mod presets;

use std::fs;
use std::path::{Path, PathBuf};

use kniff_core::job::{Done, FileCtx};
use kniff_core::output::{OutputRule, target_path};

pub use ffmpeg::{Probe, ffmpeg_available, probe};
pub use params::{Codec, Level, Mode, Speed, VideoParams};
pub use presets::{APP_ICON, GROUPS, Group, MENU_TITLE, default_presets, mime_types, msgids, service_menu};

pub type VideoPreset = kniff_core::preset::Preset<VideoParams>;
pub type VideoPresetFile = kniff_core::preset::PresetFile<VideoParams>;

/// Tool id: config file `~/.config/kniff/video.toml`, translation domain `video`.
pub const TOOL: &str = "video";

/// Messages shown to the user (msgids, translated by the caller).
pub const SKIPPED_NOT_SMALLER: &str = "Already well compressed — the result would not be smaller";
pub const SKIPPED_ALREADY_SMALL: &str = "Already smaller than the target size";
pub const MSG_NO_AUDIO: &str = "The video has no audio track.";
pub const MSG_TARGET_TOO_SMALL: &str = "The target size is too small for this video length.";
pub const MSG_FFMPEG_MISSING: &str = "ffmpeg is not installed.";
pub const MSG_NO_ENCODER: &str = "This ffmpeg has no encoder for the chosen video format.";

#[derive(Debug, thiserror::Error)]
pub enum VideoError {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{}", MSG_FFMPEG_MISSING)]
    FfmpegMissing,
    #[error("{}", MSG_NO_ENCODER)]
    NoEncoder,
    #[error("not a video: {0}")]
    NotAVideo(String),
    #[error("{}", MSG_NO_AUDIO)]
    NoAudio,
    #[error("{}", MSG_TARGET_TOO_SMALL)]
    TargetTooSmall,
    #[error("ffmpeg: {0}")]
    Ffmpeg(String),
    #[error("cancelled")]
    Cancelled,
}

impl VideoError {
    /// The msgid to translate, if the message is one of ours.
    pub fn msgid(&self) -> Option<&'static str> {
        match self {
            VideoError::FfmpegMissing => Some(MSG_FFMPEG_MISSING),
            VideoError::NoEncoder => Some(MSG_NO_ENCODER),
            VideoError::NoAudio => Some(MSG_NO_AUDIO),
            VideoError::TargetTooSmall => Some(MSG_TARGET_TOO_SMALL),
            _ => None,
        }
    }
}

/// Removes the temporary output unless it was renamed into place.
struct TempOut(PathBuf);
impl Drop for TempOut {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn temp_for(out: &Path) -> PathBuf {
    let name = out.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    out.with_file_name(format!(".{name}.kniff-{}.part", std::process::id()))
}

/// Processes one video.
pub fn process(input: &Path, params: &VideoParams, rule: &OutputRule, ctx: &FileCtx<'_>) -> Result<Done, VideoError> {
    if !ffmpeg_available() {
        return Err(VideoError::FfmpegMissing);
    }
    let info = probe(input)?;
    let input_size = fs::metadata(input)?.len();
    let s = |v: &str| v.to_owned();

    // Where the result goes; ffmpeg writes to a temp file next to it first.
    let (ext, mut args): (String, Vec<String>) = match params.mode {
        Mode::ExtractAudio => {
            let Some(codec) = info.audio_codec.as_deref() else { return Err(VideoError::NoAudio) };
            let (ext, copy) = match codec {
                "aac" => ("m4a", true),
                "mp3" => ("mp3", true),
                "opus" => ("opus", true),
                "flac" => ("flac", true),
                _ => ("m4a", false),
            };
            let mut a = vec![s("-i"), input.display().to_string(), s("-map"), s("0:a:0"), s("-vn")];
            if copy {
                a.extend([s("-c:a"), s("copy")]);
            } else {
                a.extend([s("-c:a"), s("aac"), s("-b:a"), s("192k")]);
            }
            (s(ext), a)
        }
        Mode::RemoveAudio => {
            let ext = input.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_else(|| s("mp4"));
            (ext, vec![s("-i"), input.display().to_string(), s("-map"), s("0:v"), s("-c"), s("copy"), s("-an")])
        }
        Mode::Quality { .. } | Mode::TargetSize { .. } => {
            if !info.has_video() {
                return Err(VideoError::NotAVideo(input.display().to_string()));
            }
            if let Mode::TargetSize { megabytes } = params.mode
                && (input_size as f64) <= megabytes * 1_000_000.0
            {
                return Ok(Done::Skipped(SKIPPED_ALREADY_SMALL.to_owned()));
            }
            (s("mp4"), Vec::new())
        }
    };

    let out = target_path(input, &ext, rule);
    let tmp = TempOut(temp_for(&out));
    let tmp_arg = tmp.0.display().to_string();

    match params.mode {
        Mode::ExtractAudio | Mode::RemoveAudio => {
            // ffmpeg picks the muxer from the extension; ours ends in ".part".
            let muxer = match ext.to_lowercase().as_str() {
                "m4a" | "mp4" | "m4v" | "mov" => "mp4",
                "mkv" => "matroska",
                "webm" => "webm",
                "mp3" => "mp3",
                "opus" => "opus",
                "flac" => "flac",
                "avi" => "avi",
                _ => "mp4",
            };
            args.extend([s("-f"), s(muxer), tmp_arg]);
            ffmpeg::run(&args, info.duration, ctx, (0.0, 1.0))?;
        }
        Mode::Quality { level } => {
            let enc = encoder(params.codec)?;
            let mut a = input_args(input, params, &info);
            a.extend(enc.quality_args(level, &info, params));
            a.extend(output_args(params, &info));
            a.push(tmp_arg);
            ffmpeg::run(&a, info.duration, ctx, (0.0, 1.0))?;
        }
        Mode::TargetSize { megabytes } => {
            let enc = encoder(params.codec)?;
            let audio_kbps = if params.remove_audio || !info.has_audio() { 0.0 } else { f64::from(params.audio_kbps) };
            // 4 % for the container and rate control overshoot.
            let total_kbps = megabytes * 1000.0 * 8.0 * 0.96 / info.duration.max(0.1);
            let video_kbps = (total_kbps - audio_kbps).floor();
            if video_kbps < 100.0 {
                return Err(VideoError::TargetTooSmall);
            }
            let kbps = video_kbps as u32;
            if let Some(pass_args) = enc.two_pass_flags() {
                let log = std::env::temp_dir().join(format!("kniff-2pass-{}-{}", std::process::id(), ctx_id(&out)));
                let log_arg = log.display().to_string();
                let mut p1 = input_args(input, params, &info);
                p1.extend(enc.bitrate_args(kbps, params));
                p1.extend(pass_args(1, &log_arg));
                p1.extend([s("-an"), s("-f"), s("null"), s("/dev/null")]);
                let r1 = ffmpeg::run(&p1, info.duration, ctx, (0.0, 0.45));
                let r = r1.and_then(|()| {
                    let mut p2 = input_args(input, params, &info);
                    p2.extend(enc.bitrate_args(kbps, params));
                    p2.extend(pass_args(2, &log_arg));
                    p2.extend(output_args(params, &info));
                    p2.push(tmp_arg.clone());
                    ffmpeg::run(&p2, info.duration, ctx, (0.45, 1.0))
                });
                remove_pass_logs(&log);
                r?;
            } else {
                let mut a = input_args(input, params, &info);
                a.extend(enc.bitrate_args(kbps, params));
                a.extend(output_args(params, &info));
                a.push(tmp_arg);
                ffmpeg::run(&a, info.duration, ctx, (0.0, 1.0))?;
            }
        }
    }

    let written = fs::metadata(&tmp.0)?.len();
    if matches!(params.mode, Mode::Quality { .. })
        && params.max_size.is_none_or(|m| info.width.min(info.height) <= m)
        && written >= input_size
    {
        return Ok(Done::Skipped(SKIPPED_NOT_SMALLER.to_owned()));
    }
    fs::rename(&tmp.0, &out)?;
    Ok(Done::Written(out))
}

fn ctx_id(out: &Path) -> String {
    out.file_stem().map(|s| s.to_string_lossy().chars().filter(char::is_ascii_alphanumeric).take(16).collect()).unwrap_or_default()
}

fn remove_pass_logs(prefix: &Path) {
    let (Some(dir), Some(name)) = (prefix.parent(), prefix.file_name().map(|n| n.to_string_lossy().into_owned())) else { return };
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            if e.file_name().to_string_lossy().starts_with(&name) {
                let _ = fs::remove_file(e.path());
            }
        }
    }
}

/// `-i input` plus scaling/frame-rate filters.
fn input_args(input: &Path, params: &VideoParams, info: &Probe) -> Vec<String> {
    let mut a = vec!["-i".to_owned(), input.display().to_string(), "-map".into(), "0:v:0".into()];
    if !params.remove_audio && info.has_audio() {
        a.extend(["-map".into(), "0:a:0".into()]);
    }
    let mut filters = Vec::new();
    if let Some(m) = params.max_size
        && info.width.min(info.height) > m
    {
        // Shorter side → m, longer side follows (even number for the encoders).
        filters.push(if info.width >= info.height { format!("scale=-2:{m}") } else { format!("scale={m}:-2") });
    }
    if let Some(f) = params.max_fps
        && info.fps > f64::from(f) + 0.5
    {
        filters.push(format!("fps={f}"));
    }
    if !filters.is_empty() {
        a.extend(["-vf".into(), filters.join(",")]);
    }
    a
}

/// Audio, pixel format and MP4 flags.
fn output_args(params: &VideoParams, info: &Probe) -> Vec<String> {
    let mut a: Vec<String> = vec!["-pix_fmt".into(), "yuv420p".into()];
    if params.remove_audio || !info.has_audio() {
        a.push("-an".into());
    } else {
        a.extend(["-c:a".into(), "aac".into(), "-b:a".into(), format!("{}k", params.audio_kbps), "-ac".into(), "2".into()]);
    }
    a.extend(["-movflags".into(), "+faststart".into(), "-map_metadata".into(), "0".into(), "-f".into(), "mp4".into()]);
    a
}

/// A video encoder of the installed ffmpeg and how to drive it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Encoder {
    X264,
    OpenH264,
    X265,
    SvtAv1,
    AomAv1,
}

fn encoder(codec: Codec) -> Result<Encoder, VideoError> {
    let candidates: &[(Encoder, &str)] = match codec {
        Codec::H264 => &[(Encoder::X264, "libx264"), (Encoder::OpenH264, "libopenh264")],
        Codec::H265 => &[(Encoder::X265, "libx265")],
        Codec::Av1 => &[(Encoder::SvtAv1, "libsvtav1"), (Encoder::AomAv1, "libaom-av1")],
    };
    candidates.iter().find(|(_, name)| ffmpeg::has_encoder(name)).map(|(e, _)| *e).ok_or(VideoError::NoEncoder)
}

impl Encoder {
    fn name(self) -> &'static str {
        match self {
            Encoder::X264 => "libx264",
            Encoder::OpenH264 => "libopenh264",
            Encoder::X265 => "libx265",
            Encoder::SvtAv1 => "libsvtav1",
            Encoder::AomAv1 => "libaom-av1",
        }
    }

    fn speed_args(self, speed: Speed) -> Vec<String> {
        let (x26x, svt, aom) = match speed {
            Speed::Fast => ("veryfast", "10", "8"),
            Speed::Medium => ("medium", "8", "6"),
            Speed::Slow => ("slow", "5", "4"),
        };
        match self {
            Encoder::X264 | Encoder::X265 => vec!["-preset".into(), x26x.into()],
            Encoder::SvtAv1 => vec!["-preset".into(), svt.into()],
            Encoder::AomAv1 => vec!["-cpu-used".into(), aom.into(), "-row-mt".into(), "1".into()],
            Encoder::OpenH264 => vec![],
        }
    }

    fn quality_args(self, level: Level, info: &Probe, params: &VideoParams) -> Vec<String> {
        let mut a = vec!["-c:v".to_owned(), self.name().to_owned()];
        a.extend(self.speed_args(params.speed));
        let crf = |h: u8, m: u8, s: u8| match level {
            Level::High => h,
            Level::Medium => m,
            Level::Small => s,
        };
        match self {
            Encoder::X264 => a.extend(["-crf".into(), crf(20, 23, 28).to_string()]),
            Encoder::X265 => a.extend(["-crf".into(), crf(22, 26, 30).to_string(), "-tag:v".into(), "hvc1".into()]),
            Encoder::SvtAv1 => a.extend(["-crf".into(), crf(28, 35, 42).to_string()]),
            Encoder::AomAv1 => a.extend(["-crf".into(), crf(26, 32, 40).to_string(), "-b:v".into(), "0".into()]),
            Encoder::OpenH264 => {
                // No constant-quality mode: bitrate from bits per pixel and frame.
                let (w, h) = scaled_size(info, params.max_size);
                let fps = params.max_fps.map_or(info.fps, |f| info.fps.min(f64::from(f))).max(1.0);
                let bpp = match level {
                    Level::High => 0.12,
                    Level::Medium => 0.08,
                    Level::Small => 0.05,
                };
                let kbps = (f64::from(w) * f64::from(h) * fps * bpp / 1000.0).max(150.0) as u32;
                a.extend(["-b:v".into(), format!("{kbps}k")]);
            }
        }
        a
    }

    fn bitrate_args(self, kbps: u32, params: &VideoParams) -> Vec<String> {
        let mut a = vec!["-c:v".to_owned(), self.name().to_owned()];
        a.extend(self.speed_args(params.speed));
        a.extend(["-b:v".into(), format!("{kbps}k")]);
        if matches!(self, Encoder::X264 | Encoder::X265) {
            a.extend(["-maxrate".into(), format!("{}k", kbps * 3 / 2), "-bufsize".into(), format!("{}k", kbps * 2)]);
        }
        if self == Encoder::X265 {
            a.extend(["-tag:v".into(), "hvc1".into()]);
        }
        a
    }

    /// Two-pass flags for pass 1/2, if the encoder supports two-pass through ffmpeg.
    #[allow(clippy::type_complexity)]
    fn two_pass_flags(self) -> Option<fn(u8, &str) -> Vec<String>> {
        match self {
            Encoder::X264 => Some(|pass, log| vec!["-pass".into(), pass.to_string(), "-passlogfile".into(), log.to_owned()]),
            Encoder::X265 => {
                Some(|pass, log| vec!["-x265-params".into(), format!("pass={pass}:stats={log}.log"), "-passlogfile".into(), log.to_owned()])
            }
            _ => None,
        }
    }
}

/// Output size after the `max_size` limit.
fn scaled_size(info: &Probe, max_size: Option<u32>) -> (u32, u32) {
    let (w, h) = (info.width.max(1), info.height.max(1));
    match max_size {
        Some(m) if w.min(h) > m => {
            let scale = f64::from(m) / f64::from(w.min(h));
            ((f64::from(w) * scale).round() as u32, (f64::from(h) * scale).round() as u32)
        }
        _ => (w, h),
    }
}

#[cfg(test)]
mod tests;
