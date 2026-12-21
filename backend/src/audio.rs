use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde_json::Value;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

use crate::{
    extract::{Extracted, ExtractedSegment},
    state::AppState,
};

const TARGET_RATE: u32 = 16_000;

#[derive(Debug, Clone)]
pub struct WhisperPaths {
    pub binary: PathBuf,
    pub model: PathBuf,
}

pub fn whisper_paths(state: &AppState) -> WhisperPaths {
    let dir = state.config.data_dir.join("tools").join("whisper");

    let mut binary = state
        .config
        .whisper_bin
        .clone()
        .unwrap_or_else(|| dir.join("whisper-cli"));
    if !binary.exists() {
        let fallback = dir.join("main");
        if fallback.exists() {
            binary = fallback;
        }
    }

    let model = state
        .config
        .whisper_model
        .clone()
        .unwrap_or_else(|| dir.join("ggml-base.en.bin"));

    WhisperPaths { binary, model }
}

pub fn whisper_status(state: &AppState) -> (bool, String, String) {
    let paths = whisper_paths(state);
    let available = paths.binary.exists() && paths.model.exists();
    (
        available,
        paths.binary.display().to_string(),
        paths.model.display().to_string(),
    )
}

/// Synchronous: decode audio and run the local whisper.cpp binary.
/// Call from `spawn_blocking`.
pub fn transcribe_local(state: &AppState, audio: &Path, max_seconds: u32) -> Result<Extracted> {
    let paths = whisper_paths(state);

    if !paths.binary.exists() {
        bail!(
            "Local Whisper is not installed ({}). Run `make setup-whisper` or set WHISPER_BIN.",
            paths.binary.display()
        );
    }
    if !paths.model.exists() {
        bail!(
            "Whisper model not found ({}). Run `make setup-whisper` or set WHISPER_MODEL.",
            paths.model.display()
        );
    }

    let temp = tempfile::tempdir().context("failed to create temp directory")?;
    let wav = temp.path().join("audio.wav");
    decode_to_wav(audio, &wav, max_seconds)?;

    let prefix = temp.path().join("transcript");
    let output = Command::new(&paths.binary)
        .arg("-m")
        .arg(&paths.model)
        .arg("-f")
        .arg(&wav)
        .arg("-oj")
        .arg("-of")
        .arg(&prefix)
        .arg("-l")
        .arg("en")
        .output()
        .context("failed to run whisper")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let last = stderr.lines().last().unwrap_or("unknown error");
        bail!("Whisper failed: {last}");
    }

    let json_path = prefix.with_extension("json");
    let bytes = std::fs::read(&json_path)
        .with_context(|| format!("whisper did not write {}", json_path.display()))?;
    let value: Value = serde_json::from_slice(&bytes).context("invalid whisper JSON")?;
    parse_whisper_json(&value)
}

fn parse_whisper_json(value: &Value) -> Result<Extracted> {
    let items = value["transcription"]
        .as_array()
        .or_else(|| value["segments"].as_array())
        .context("whisper output has no transcription")?;

    let mut segments = Vec::new();
    let mut text = String::new();

    for (index, item) in items.iter().enumerate() {
        let segment_text = item["text"].as_str().unwrap_or("").trim();
        if segment_text.is_empty() {
            continue;
        }
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(segment_text);

        segments.push(ExtractedSegment {
            seq: index as i64 + 1,
            start_ms: item["offsets"]["from"].as_i64(),
            end_ms: item["offsets"]["to"].as_i64(),
            text: segment_text.to_string(),
            page_no: None,
            confidence: None,
        });
    }

    if text.trim().is_empty() {
        bail!("Whisper produced an empty transcript");
    }

    Ok(Extracted {
        text,
        method: "asr",
        model: Some("whisper.cpp".to_string()),
        page_count: None,
        segments,
    })
}

fn decode_to_wav(input: &Path, output: &Path, max_seconds: u32) -> Result<()> {
    let file = std::fs::File::open(input).context("failed to open audio file")?;
    let source = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    if let Some(extension) = input.extension().and_then(|value| value.to_str()) {
        hint.with_extension(extension);
    }

    let mut format = symphonia::default::get_probe().probe(
        &hint,
        source,
        FormatOptions::default(),
        MetadataOptions::default(),
    )?;

    let (track_id, codec_params) = {
        let track = format
            .default_track(TrackType::Audio)
            .context("audio file has no default audio track")?;
        let codec_params = track
            .codec_params
            .as_ref()
            .and_then(|params| params.audio())
            .context("audio track has no audio codec parameters")?
            .clone();
        (track.id, codec_params)
    };

    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&codec_params, &AudioDecoderOptions::default())?;

    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: TARGET_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };

    let mut writer: Option<hound::WavWriter<std::io::BufWriter<std::fs::File>>> = None;
    let mut resampler: Option<LinearResampler> = None;
    let mut written: u64 = 0;

    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            Err(SymphoniaError::IoError(error))
                if error.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(SymphoniaError::ResetRequired) => break,
            Err(error) => return Err(error.into()),
        };

        if packet.track_id != track_id {
            continue;
        }

        let decoded = decoder.decode(&packet)?;
        let rate = decoded.spec().rate();
        let channels = decoded.spec().channels().count();
        if channels == 0 {
            bail!("decoded audio has no channels");
        }

        if writer.is_none() {
            writer = Some(hound::WavWriter::create(output, spec)?);
            resampler = Some(LinearResampler::new(rate, TARGET_RATE));
        }

        let mut samples = vec![0.0f32; decoded.samples_interleaved()];
        decoded.copy_to_slice_interleaved(&mut samples);

        let frames = samples.len() / channels;
        let mut mono = Vec::with_capacity(frames);
        for frame in 0..frames {
            let mut sum = 0.0f32;
            for channel in 0..channels {
                sum += samples[frame * channels + channel];
            }
            mono.push(sum / channels as f32);
        }

        let output_samples = resampler
            .as_mut()
            .expect("resampler initialised with writer")
            .process(&mono);

        written += output_samples.len() as u64;
        if written > u64::from(TARGET_RATE) * u64::from(max_seconds) {
            bail!("audio is longer than the {max_seconds} second limit");
        }

        let writer = writer.as_mut().expect("writer initialised above");
        for sample in output_samples {
            let value = (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16;
            writer.write_sample(value)?;
        }
    }

    match writer {
        Some(writer) => writer.finalize().context("failed to finalize WAV")?,
        None => bail!("no audio could be decoded"),
    }

    Ok(())
}

/// Streaming linear resampler for mono f32 samples.
struct LinearResampler {
    step: f64,
    position: f64,
    previous: Option<f32>,
}

impl LinearResampler {
    fn new(input_rate: u32, output_rate: u32) -> Self {
        Self {
            step: f64::from(input_rate) / f64::from(output_rate),
            position: 0.0,
            previous: None,
        }
    }

    fn process(&mut self, input: &[f32]) -> Vec<f32> {
        if input.is_empty() {
            return Vec::new();
        }

        let mut output = Vec::with_capacity(
            ((input.len() as f64 / self.step).ceil() as usize).saturating_add(2),
        );
        let last_index = input.len() as f64 - 1.0;

        while self.position < last_index {
            let index = self.position.floor() as isize;
            let fraction = (self.position - index as f64) as f32;

            let a = if index < 0 {
                self.previous.unwrap_or(input[0])
            } else {
                input[index as usize]
            };
            let b = input[(index + 1) as usize];

            output.push(a + (b - a) * fraction);
            self.position += self.step;
        }

        self.position -= input.len() as f64;
        self.previous = input.last().copied();
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resampler_keeps_length_ratio() {
        let input: Vec<f32> = (0..16_000).map(|value| (value as f32).sin()).collect();
        let mut resampler = LinearResampler::new(32_000, 16_000);
        let output = resampler.process(&input);
        assert!((output.len() as i64 - 8_000).abs() < 2);
    }

    #[test]
    fn parses_whisper_json() {
        let value: Value = serde_json::from_str(
            r#"{
                "transcription": [
                    {"offsets": {"from": 0, "to": 1200}, "text": " Hello there."},
                    {"offsets": {"from": 1200, "to": 2400}, "text": " General."}
                ]
            }"#,
        )
        .unwrap();

        let extracted = parse_whisper_json(&value).unwrap();
        assert_eq!(extracted.text, "Hello there. General.");
        assert_eq!(extracted.segments.len(), 2);
        assert_eq!(extracted.segments[1].start_ms, Some(1200));
    }
}
