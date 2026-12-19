//! Audio output: PCM conversion, WAV encoding and device playback
//! (`DESIGN.md` section 13).

use crate::error::{AppError, Code, Result};
use rubato::{Resampler, SincInterpolationParameters, SincInterpolationType, WindowFunction};
use std::path::Path;

/// Resolved audio output description.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioFormat {
    pub sample_rate: u32,
    pub channels: u16,
    pub bit_depth: u16,
}

impl Default for AudioFormat {
    fn default() -> Self {
        Self {
            sample_rate: 24_000,
            channels: 1,
            bit_depth: 16,
        }
    }
}

impl AudioFormat {
    pub fn validate(&self) -> Result<()> {
        if !(8_000..=192_000).contains(&self.sample_rate) {
            return Err(AppError::new(
                Code::InvalidArgument,
                format!(
                    "sample rate must be between 8000 and 192000 Hz; got {}",
                    self.sample_rate
                ),
            ));
        }
        if self.channels != 1 {
            return Err(AppError::new(
                Code::InvalidArgument,
                format!(
                    "only mono output is supported; got {} channels",
                    self.channels
                ),
            ));
        }
        if !matches!(self.bit_depth, 8 | 16 | 24 | 32) {
            return Err(AppError::new(
                Code::InvalidArgument,
                format!(
                    "bit depth must be 8, 16, 24 or 32; got {}",
                    self.bit_depth
                ),
            ));
        }
        Ok(())
    }
}

pub fn extension_for(format: &str) -> &'static str {
    match format.trim().to_ascii_lowercase().as_str() {
        "wav" | "wave" => "wav",
        _ => "wav",
    }
}

/// High quality band-limited resampling to the requested output rate.
pub fn resample(samples: &[f32], from: u32, to: u32) -> Result<Vec<f32>> {
    if from == to || samples.is_empty() {
        return Ok(samples.to_vec());
    }
    let ratio = to as f64 / from as f64;
    let parameters = SincInterpolationParameters {
        sinc_len: 128,
        f_cutoff: 0.95,
        interpolation: SincInterpolationType::Linear,
        oversampling_factor: 128,
        window: WindowFunction::BlackmanHarris2,
    };
    let chunk = 1024;
    let mut resampler =
        rubato::SincFixedIn::<f32>::new(ratio, 2.0, parameters, chunk, 1).map_err(|error| {
            AppError::new(
                Code::AudioEncodingFailed,
                format!("cannot initialize the resampler: {error}"),
            )
        })?;
    let mut output = Vec::with_capacity((samples.len() as f64 * ratio) as usize + chunk);
    let mut position = 0;
    while position < samples.len() {
        let end = (position + chunk).min(samples.len());
        let mut block = vec![0.0f32; chunk];
        block[..end - position].copy_from_slice(&samples[position..end]);
        let processed = resampler
            .process(&[block], None)
            .map_err(|error| {
                AppError::new(
                    Code::AudioEncodingFailed,
                    format!("resampling failed: {error}"),
                )
            })?;
        if let Some(channel) = processed.first() {
            output.extend_from_slice(channel);
        }
        position = end;
    }
    output.truncate(((samples.len() as f64) * ratio).round() as usize);
    Ok(output)
}

pub fn peak_normalize(samples: &mut [f32]) {
    let peak = samples
        .iter()
        .map(|sample| sample.abs())
        .fold(0.0f32, f32::max);
    if peak > 0.0 && peak > 1.0 {
        for sample in samples.iter_mut() {
            *sample /= peak;
        }
    }
}

/// `DESIGN.md` section 13.2: default output is 24 kHz mono PCM16 WAV.
pub fn write_wav(path: &Path, samples: &[f32], format: AudioFormat) -> Result<()> {
    format.validate()?;
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|error| {
                AppError::new(
                    Code::FileWriteFailed,
                    format!("cannot create {}: {error}", parent.display()),
                )
            })?;
        }
    }
    let spec = hound::WavSpec {
        channels: format.channels,
        sample_rate: format.sample_rate,
        bits_per_sample: format.bit_depth,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec).map_err(|error| {
        AppError::new(
            Code::FileWriteFailed,
            format!("cannot create {}: {error}", path.display()),
        )
    })?;
    let clamped = |sample: f32| sample.clamp(-1.0, 1.0);
    match format.bit_depth {
        8 => {
            for sample in samples {
                let value = (clamped(*sample) * 127.0).round() as i8;
                writer.write_sample(value).map_err(write_error(path))?;
            }
        }
        16 => {
            for sample in samples {
                let value = (clamped(*sample) * 32767.0).round() as i16;
                writer.write_sample(value).map_err(write_error(path))?;
            }
        }
        24 => {
            for sample in samples {
                let value = (clamped(*sample) * 8_388_607.0).round() as i32;
                writer.write_sample(value).map_err(write_error(path))?;
            }
        }
        _ => {
            for sample in samples {
                let value = (clamped(*sample) as f64 * 2_147_483_647.0).round() as i32;
                writer.write_sample(value).map_err(write_error(path))?;
            }
        }
    }
    writer.finalize().map_err(|error| {
        AppError::new(
            Code::FileWriteFailed,
            format!("cannot finalize {}: {error}", path.display()),
        )
    })?;
    Ok(())
}

fn write_error(path: &Path) -> impl Fn(hound::Error) -> AppError + '_ {
    move |error| {
        AppError::new(
            Code::FileWriteFailed,
            format!("cannot write {}: {error}", path.display()),
        )
    }
}

/// Available audio output devices.
pub fn output_devices() -> Result<Vec<serde_json::Value>> {
    use cpal::traits::{DeviceTrait, HostTrait};
    let host = cpal::default_host();
    let default_name = host
        .default_output_device()
        .and_then(|device| device.name().ok())
        .unwrap_or_default();
    let devices = host.output_devices().map_err(|error| {
        AppError::new(
            Code::AudioDeviceLost,
            format!("cannot enumerate audio devices: {error}"),
        )
    })?;
    let mut list = Vec::new();
    for device in devices {
        let Ok(name) = device.name() else { continue };
        let config = device.default_output_config().ok();
        let (sample_rate, channels) = config
            .as_ref()
            .map(|config| (config.sample_rate().0, config.channels()))
            .unwrap_or((0, 0));
        list.push(serde_json::json!({
            "name": name,
            "isDefault": name == default_name,
            "sampleRate": sample_rate,
            "channels": channels,
        }));
    }
    Ok(list)
}

/// Blocking playback used by `synthesize --play` and `speak`.
pub fn play(samples: &[f32], sample_rate: u32, device_name: Option<&str>) -> Result<()> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;

    struct Feeder {
        source: Vec<f32>,
        position: AtomicUsize,
        finished: AtomicBool,
    }

    impl Feeder {
        fn fill(&self, output: &mut [f32], channels: usize) {
            let start = self.position.load(Ordering::Relaxed);
            if start >= self.source.len() {
                self.finished.store(true, Ordering::Relaxed);
                output.fill(0.0);
                return;
            }
            let mut index = start;
            for frame in output.chunks_mut(channels.max(1)) {
                let value = if index < self.source.len() {
                    self.source[index]
                } else {
                    self.finished.store(true, Ordering::Relaxed);
                    0.0
                };
                for sample in frame.iter_mut() {
                    *sample = value;
                }
                index += 1;
            }
            self.position.store(index, Ordering::Relaxed);
        }

        fn finished(&self) -> bool {
            self.finished.load(Ordering::Relaxed)
        }
    }

    let host = cpal::default_host();
    let device = match device_name {
        Some(name) if !name.is_empty() && name != "default" => host
            .output_devices()
            .map_err(|error| {
                AppError::new(
                    Code::AudioDeviceLost,
                    format!("cannot enumerate audio devices: {error}"),
                )
            })?
            .find(|device| device.name().map(|value| value == name).unwrap_or(false))
            .ok_or_else(|| {
                AppError::new(
                    Code::AudioDeviceLost,
                    format!("audio output device '{name}' is not available"),
                )
            })?,
        _ => host.default_output_device().ok_or_else(|| {
            AppError::new(
                Code::AudioDeviceLost,
                "no default audio output device is available",
            )
        })?,
    };
    let supported = device.default_output_config().map_err(|error| {
        AppError::new(
            Code::AudioDeviceLost,
            format!("cannot query the audio output configuration: {error}"),
        )
    })?;
    let sample_format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let device_rate = config.sample_rate.0;
    let channels = config.channels as usize;
    let feeder = Arc::new(Feeder {
        source: resample(samples, sample_rate, device_rate)?,
        position: AtomicUsize::new(0),
        finished: AtomicBool::new(false),
    });
    let error_callback = |error| eprintln!("audio playback error: {error}");

    let stream = match sample_format {
        cpal::SampleFormat::F32 => {
            let feeder = Arc::clone(&feeder);
            device.build_output_stream(
                &config,
                move |data: &mut [f32], _| feeder.fill(data, channels),
                error_callback,
                None,
            )
        }
        cpal::SampleFormat::I16 => {
            let feeder = Arc::clone(&feeder);
            device.build_output_stream(
                &config,
                move |data: &mut [i16], _| {
                    let mut scratch = vec![0.0f32; data.len()];
                    feeder.fill(&mut scratch, channels);
                    for (target, value) in data.iter_mut().zip(scratch) {
                        *target = (value.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                    }
                },
                error_callback,
                None,
            )
        }
        cpal::SampleFormat::U16 => {
            let feeder = Arc::clone(&feeder);
            device.build_output_stream(
                &config,
                move |data: &mut [u16], _| {
                    let mut scratch = vec![0.0f32; data.len()];
                    feeder.fill(&mut scratch, channels);
                    for (target, value) in data.iter_mut().zip(scratch) {
                        *target = ((value.clamp(-1.0, 1.0) * 0.5 + 0.5) * u16::MAX as f32) as u16;
                    }
                },
                error_callback,
                None,
            )
        }
        other => {
            return Err(AppError::new(
                Code::AudioDeviceLost,
                format!("unsupported audio sample format: {other:?}"),
            ))
        }
    }
    .map_err(|error| {
        AppError::new(
            Code::AudioDeviceLost,
            format!("cannot open the audio output stream: {error}"),
        )
    })?;
    stream.play().map_err(|error| {
        AppError::new(
            Code::AudioDeviceLost,
            format!("cannot start audio playback: {error}"),
        )
    })?;
    let timeout =
        std::time::Duration::from_secs_f64((feeder.source.len() as f64 / device_rate.max(1) as f64) + 2.0);
    let started = std::time::Instant::now();
    while !feeder.finished() {
        if started.elapsed() > timeout {
            return Err(AppError::new(
                Code::AudioDeviceLost,
                "audio playback did not finish in the expected time",
            ));
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    // Let the device drain the final buffer before the stream is dropped.
    std::thread::sleep(std::time::Duration::from_millis(150));
    Ok(())
}
