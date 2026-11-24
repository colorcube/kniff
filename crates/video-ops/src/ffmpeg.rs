//! The system ffmpeg/ffprobe: locating them, their encoders, probing a file, running a job with
//! progress and cancellation.

use std::collections::HashSet;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use kniff_core::job::FileCtx;

use crate::VideoError;

/// `KNIFF_FFMPEG` / `KNIFF_FFPROBE` override the binaries (tests, unusual installs).
pub fn ffmpeg_bin() -> String {
    std::env::var("KNIFF_FFMPEG").unwrap_or_else(|_| "ffmpeg".into())
}

pub fn ffprobe_bin() -> String {
    std::env::var("KNIFF_FFPROBE").unwrap_or_else(|_| "ffprobe".into())
}

/// Encoders the installed ffmpeg offers (empty if ffmpeg is missing).
pub fn encoders() -> &'static HashSet<String> {
    static CELL: OnceLock<HashSet<String>> = OnceLock::new();
    CELL.get_or_init(|| {
        let Ok(out) = Command::new(ffmpeg_bin()).args(["-hide_banner", "-encoders"]).stderr(Stdio::null()).output() else {
            return HashSet::new();
        };
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|l| {
                // " V....D libx264              libx264 H.264 …"
                let mut parts = l.split_whitespace();
                let flags = parts.next()?;
                let name = parts.next()?;
                (flags.len() == 6 && flags.chars().all(|c| c.is_ascii_uppercase() || c == '.')).then(|| name.to_owned())
            })
            .collect()
    })
}

pub fn has_encoder(name: &str) -> bool {
    encoders().contains(name)
}

pub fn ffmpeg_available() -> bool {
    !encoders().is_empty()
}

/// What we need to know about an input file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Probe {
    /// Seconds.
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
}

impl Probe {
    pub fn has_video(&self) -> bool {
        self.video_codec.is_some()
    }
    pub fn has_audio(&self) -> bool {
        self.audio_codec.is_some()
    }
}

pub fn probe(path: &Path) -> Result<Probe, VideoError> {
    let out = Command::new(ffprobe_bin())
        .args(["-v", "error", "-print_format", "json", "-show_format", "-show_streams"])
        .arg(path)
        .stdin(Stdio::null())
        .output()
        .map_err(|_| VideoError::FfmpegMissing)?;
    if !out.status.success() {
        return Err(VideoError::NotAVideo(String::from_utf8_lossy(&out.stderr).trim().to_owned()));
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|e| VideoError::NotAVideo(e.to_string()))?;
    let mut p = Probe::default();
    let num = |v: &serde_json::Value| v.as_str().and_then(|s| s.parse::<f64>().ok()).or_else(|| v.as_f64());
    p.duration = num(&v["format"]["duration"]).unwrap_or(0.0);
    for s in v["streams"].as_array().into_iter().flatten() {
        // Cover art in audio files and MP4s is a "video" stream with attached_pic set.
        let attached = s["disposition"]["attached_pic"].as_i64() == Some(1);
        match s["codec_type"].as_str() {
            Some("video") if p.video_codec.is_none() && !attached => {
                p.video_codec = s["codec_name"].as_str().map(str::to_owned);
                p.width = s["width"].as_u64().and_then(|w| u32::try_from(w).ok()).unwrap_or(0);
                p.height = s["height"].as_u64().and_then(|h| u32::try_from(h).ok()).unwrap_or(0);
                p.fps = s["avg_frame_rate"].as_str().and_then(parse_rate).unwrap_or(0.0);
                if p.duration <= 0.0 {
                    p.duration = num(&s["duration"]).unwrap_or(0.0);
                }
            }
            Some("audio") if p.audio_codec.is_none() => p.audio_codec = s["codec_name"].as_str().map(str::to_owned),
            _ => {}
        }
    }
    Ok(p)
}

fn parse_rate(s: &str) -> Option<f64> {
    let (n, d) = s.split_once('/')?;
    let (n, d) = (n.parse::<f64>().ok()?, d.parse::<f64>().ok()?);
    (d > 0.0 && n > 0.0).then(|| n / d)
}

/// Runs ffmpeg with `args` (without `-progress`), reporting progress for an output of
/// `duration` seconds mapped into `range` of the file's progress. Cancelling kills ffmpeg.
pub fn run(args: &[String], duration: f64, ctx: &FileCtx<'_>, range: (f64, f64)) -> Result<(), VideoError> {
    let mut child = Command::new(ffmpeg_bin())
        .args(["-hide_banner", "-nostdin", "-y", "-loglevel", "error", "-nostats", "-progress", "pipe:1"])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| VideoError::FfmpegMissing)?;

    // stderr is read on a thread so a chatty ffmpeg never blocks on a full pipe.
    let stderr = child.stderr.take();
    let err_reader = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(mut e) = stderr {
            let _ = e.read_to_string(&mut s);
        }
        s
    });

    let mut cancelled = false;
    if let Some(stdout) = child.stdout.take() {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if ctx.is_cancelled() {
                cancelled = true;
                let _ = child.kill();
                break;
            }
            if let Some(us) = line.strip_prefix("out_time_us=").and_then(|v| v.trim().parse::<f64>().ok())
                && duration > 0.0
            {
                let f = (us / 1_000_000.0 / duration).clamp(0.0, 1.0);
                ctx.set_fraction(range.0 + (range.1 - range.0) * f);
            }
        }
    }
    let status = child.wait().map_err(|e| VideoError::Ffmpeg(e.to_string()))?;
    let stderr = err_reader.join().unwrap_or_default();
    if cancelled || ctx.is_cancelled() {
        return Err(VideoError::Cancelled);
    }
    if !status.success() {
        let msg = stderr.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("ffmpeg failed").trim().to_owned();
        return Err(VideoError::Ffmpeg(msg));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates() {
        assert_eq!(parse_rate("30000/1001").map(|r| (r * 100.0).round()), Some(2997.0));
        assert_eq!(parse_rate("0/0"), None);
    }
}
