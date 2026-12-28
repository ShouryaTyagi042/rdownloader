//! Parsing `ffprobe -print_format json -show_format -show_streams`.

use rdownloader_core::library::{ProbeError, ProbeInfo, VideoStream};
use serde::Deserialize;

#[derive(Deserialize)]
struct Raw {
    #[serde(default)]
    streams: Vec<Stream>,
    format: Option<Format>,
}

#[derive(Deserialize)]
struct Stream {
    codec_type: Option<String>,
    codec_name: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    #[serde(default)]
    disposition: Disposition,
}

#[derive(Deserialize, Default)]
struct Disposition {
    #[serde(default)]
    attached_pic: u8,
}

#[derive(Deserialize)]
struct Format {
    #[serde(rename = "format_name")]
    name: Option<String>,
    duration: Option<String>,
    bit_rate: Option<String>,
}

pub fn parse_ffprobe(json: &[u8]) -> Result<ProbeInfo, ProbeError> {
    let raw: Raw = serde_json::from_slice(json)
        .map_err(|e| ProbeError::Failed(format!("unexpected ffprobe output: {e}")))?;
    let mut info = ProbeInfo::default();
    for s in &raw.streams {
        match s.codec_type.as_deref() {
            Some("video") if s.disposition.attached_pic == 1 => info.has_cover = true,
            Some("video") if info.video.is_none() => {
                info.video = Some(VideoStream {
                    codec: s.codec_name.clone(),
                    width: s.width,
                    height: s.height,
                });
            }
            Some("audio") if info.audio_codec.is_none() => {
                info.audio_codec.clone_from(&s.codec_name);
            }
            _ => {}
        }
    }
    if let Some(f) = raw.format {
        info.container = f.name;
        info.duration = f
            .duration
            .and_then(|d| d.parse::<f64>().ok())
            .filter(|d| d.is_finite() && *d >= 0.0);
        info.bitrate = f.bit_rate.and_then(|b| b.parse().ok());
    }
    // Still images (png/jpeg "video" with no duration) aren't videos with
    // length; keep the stream for dimensions and thumbnails.
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_video_audio_and_format() {
        let json = br#"{"streams":[
            {"codec_type":"video","codec_name":"h264","width":1920,"height":1080,"disposition":{"attached_pic":0}},
            {"codec_type":"audio","codec_name":"aac"}],
          "format":{"format_name":"mov,mp4,m4a,3gp,3g2,mj2","duration":"596.461","bit_rate":"3200000"}}"#;
        let info = parse_ffprobe(json).unwrap();
        assert_eq!(
            info.video,
            Some(VideoStream {
                codec: Some("h264".into()),
                width: Some(1920),
                height: Some(1080)
            })
        );
        assert_eq!(info.audio_codec.as_deref(), Some("aac"));
        assert_eq!(info.duration, Some(596.461));
        assert_eq!(info.bitrate, Some(3_200_000));
        assert!(!info.has_cover);
    }

    #[test]
    fn cover_art_is_not_a_video_stream() {
        let json = br#"{"streams":[
            {"codec_type":"audio","codec_name":"mp3"},
            {"codec_type":"video","codec_name":"mjpeg","width":600,"height":600,"disposition":{"attached_pic":1}}],
          "format":{"format_name":"mp3","duration":"N/A"}}"#;
        let info = parse_ffprobe(json).unwrap();
        assert_eq!(info.video, None);
        assert!(info.has_cover);
        assert_eq!(info.duration, None);
    }

    #[test]
    fn garbage_is_an_error() {
        assert!(parse_ffprobe(b"not json").is_err());
    }
}
