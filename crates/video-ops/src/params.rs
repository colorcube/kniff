use serde::{Deserialize, Serialize};

/// What a video preset does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoParams {
    pub mode: Mode,
    /// Limit for the *shorter* side in pixels (720 = "720p", also for portrait videos).
    /// Smaller videos are never enlarged.
    pub max_size: Option<u32>,
    /// Frame rate limit (e.g. 30 for 60 fps phone videos).
    pub max_fps: Option<u32>,
    pub codec: Codec,
    /// Audio bitrate in kbit/s when re-encoding (AAC, stereo).
    pub audio_kbps: u32,
    /// Drop the audio track while compressing.
    pub remove_audio: bool,
    pub speed: Speed,
}

impl Default for VideoParams {
    fn default() -> Self {
        VideoParams {
            mode: Mode::Quality { level: Level::Medium },
            max_size: None,
            max_fps: None,
            codec: Codec::H264,
            audio_kbps: 128,
            remove_audio: false,
            speed: Speed::Medium,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Mode {
    /// Constant quality; file size follows the content.
    Quality { level: Level },
    /// Aim for a file size in MB (1 MB = 1 000 000 bytes, the safe reading of upload limits);
    /// two passes where the encoder supports it.
    TargetSize { megabytes: f64 },
    /// Copy the video unchanged, without audio.
    RemoveAudio,
    /// Save only the audio track (copied when possible).
    ExtractAudio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    High,
    Medium,
    Small,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Codec {
    /// H.264 in MP4: plays everywhere.
    #[default]
    H264,
    /// H.265/HEVC in MP4: about half the size, not supported everywhere.
    H265,
    /// AV1 in MP4: smallest, slow to encode, newer devices only.
    Av1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Speed {
    Fast,
    #[default]
    Medium,
    /// Smaller files, takes longer.
    Slow,
}
