//! End-to-end tests with the system ffmpeg (skipped when it is not installed).

use std::path::{Path, PathBuf};
use std::process::Command;

use kniff_core::job::{Done, Silent, run_batch_sequential};

use super::*;

/// 3 s, 640×360 @ 50 fps test video with a sine tone.
fn sample(dir: &Path) -> Option<PathBuf> {
    if !ffmpeg_available() {
        eprintln!("ffmpeg not installed, skipping");
        return None;
    }
    let p = dir.join("clip.mp4");
    let ok = Command::new(ffmpeg::ffmpeg_bin())
        .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=640x360:rate=50:duration=3"])
        .args(["-f", "lavfi", "-i", "sine=frequency=440:duration=3", "-c:v", "mpeg4", "-q:v", "2", "-c:a", "aac", "-shortest"])
        .arg(&p)
        .status()
        .ok()?
        .success();
    ok.then_some(p)
}

fn run(input: &Path, params: &VideoParams, suffix: &str) -> Result<Done, String> {
    let rule = OutputRule::suffix(suffix);
    let mut report =
        run_batch_sequential(&[input.to_path_buf()], &Silent, |p, ctx| process(p, params, &rule, ctx).map_err(|e| e.to_string()));
    report.outcomes.pop().map(|o| o.result).unwrap_or(Err("no outcome".into()))
}

#[test]
fn probe_reads_streams() {
    let dir = tempfile::tempdir().unwrap();
    let Some(clip) = sample(dir.path()) else { return };
    let p = probe(&clip).unwrap();
    assert_eq!((p.width, p.height), (640, 360));
    assert!((p.duration - 3.0).abs() < 0.2, "{}", p.duration);
    assert!((p.fps - 50.0).abs() < 0.1);
    assert_eq!(p.audio_codec.as_deref(), Some("aac"));
}

#[test]
fn compress_scales_down_caps_fps_and_writes_mp4() {
    let dir = tempfile::tempdir().unwrap();
    let Some(clip) = sample(dir.path()) else { return };
    let params = VideoParams {
        mode: Mode::Quality { level: Level::Small },
        max_size: Some(180),
        max_fps: Some(25),
        audio_kbps: 64,
        ..VideoParams::default()
    };
    let Done::Written(out) = run(&clip, &params, "_small").unwrap() else { panic!("skipped") };
    assert_eq!(out.file_name().unwrap(), "clip_small.mp4");
    let p = probe(&out).unwrap();
    assert_eq!((p.width, p.height), (320, 180));
    assert!((p.fps - 25.0).abs() < 0.1, "{}", p.fps);
    assert_eq!(p.video_codec.as_deref(), Some("h264"));
    // No leftovers from the temp file.
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[test]
fn target_size_is_met() {
    let dir = tempfile::tempdir().unwrap();
    let Some(clip) = sample(dir.path()) else { return };
    // 0.15 MB for 3 s ≈ 400 kbit/s total.
    let params = VideoParams { mode: Mode::TargetSize { megabytes: 0.15 }, audio_kbps: 64, ..VideoParams::default() };
    let Done::Written(out) = run(&clip, &params, "_t").unwrap() else { panic!("skipped") };
    let size = std::fs::metadata(&out).unwrap().len() as f64;
    assert!(size <= 0.15 * 1_000_000.0 * 1.05, "{size}");
    // No two-pass logs left behind.
    let logs = std::fs::read_dir(std::env::temp_dir())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains(&format!("kniff-2pass-{}", std::process::id())))
        .count();
    assert_eq!(logs, 0);
}

#[test]
fn target_too_small_and_already_small() {
    let dir = tempfile::tempdir().unwrap();
    let Some(clip) = sample(dir.path()) else { return };
    let tiny = VideoParams { mode: Mode::TargetSize { megabytes: 0.01 }, ..VideoParams::default() };
    assert_eq!(run(&clip, &tiny, "_x").unwrap_err(), MSG_TARGET_TOO_SMALL);
    let big = VideoParams { mode: Mode::TargetSize { megabytes: 100.0 }, ..VideoParams::default() };
    assert_eq!(run(&clip, &big, "_y").unwrap(), Done::Skipped(SKIPPED_ALREADY_SMALL.into()));
}

#[test]
fn remove_and_extract_audio() {
    let dir = tempfile::tempdir().unwrap();
    let Some(clip) = sample(dir.path()) else { return };
    let Done::Written(silent) = run(&clip, &VideoParams { mode: Mode::RemoveAudio, ..VideoParams::default() }, "_noaudio").unwrap() else {
        panic!()
    };
    let p = probe(&silent).unwrap();
    assert!(p.has_video() && !p.has_audio());

    let Done::Written(audio) = run(&clip, &VideoParams { mode: Mode::ExtractAudio, ..VideoParams::default() }, "").unwrap() else {
        panic!()
    };
    assert_eq!(audio.file_name().unwrap(), "clip.m4a");
    let p = probe(&audio).unwrap();
    assert!(!p.has_video() && p.audio_codec.as_deref() == Some("aac"));

    let err = run(&silent, &VideoParams { mode: Mode::ExtractAudio, ..VideoParams::default() }, "").unwrap_err();
    assert_eq!(err, MSG_NO_AUDIO);
}

#[test]
fn presets_roundtrip_and_menu() {
    let presets = default_presets();
    let back = VideoPresetFile::from_toml(&presets.to_toml().unwrap()).unwrap();
    assert_eq!(back, presets);
    let files = service_menu(&presets, "kniff-video").render();
    let main = &files[0].1;
    assert!(main.contains("X-KDE-Submenu=Video tools\n"));
    assert!(main.contains("Exec=kniff-video --preset size-25 %F"));
    assert!(main.contains("MimeType=video/mp4;"));
}

#[test]
fn scaled_size_keeps_portrait() {
    let p = Probe { width: 1080, height: 1920, ..Probe::default() };
    assert_eq!(scaled_size(&p, Some(720)), (720, 1280));
    assert_eq!(scaled_size(&p, Some(2000)), (1080, 1920));
}
