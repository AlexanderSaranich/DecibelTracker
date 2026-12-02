//! Microphone capture and level measurement.
//!
//! The audio callback runs on a real-time thread owned by `cpal`. It only
//! accumulates the sum of squares of incoming samples
//! into a small shared struct; the UI thread drains that struct every frame
//! and turns it into decibel values.

use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream};

/// Raw accumulation filled by the audio callback.
#[derive(Default)]
struct Accumulator {
    sum_squares: f64,
    count: u64,
}

/// Block of measurements handed to the UI.
#[derive(Debug, Clone, Copy)]
pub struct Block {
    /// Root-mean-square amplitude in [0, 1] (full scale = 1).
    pub rms: f32,
}

/// An open input stream plus the buffer it writes into.
pub struct AudioInput {
    _stream: Stream,
    shared: Arc<Mutex<Accumulator>>,
    pub device_name: String,
    pub sample_rate: u32,
}

/// Names of all input devices on the default host.
pub fn list_input_devices() -> Vec<String> {
    let host = cpal::default_host();
    host.input_devices()
        .map(|devs| devs.filter_map(|d| d.name().ok()).collect())
        .unwrap_or_default()
}

impl AudioInput {
    /// Opens `device_name`, or the system default input device when `None`.
    pub fn open(device_name: Option<&str>) -> Result<Self, String> {
        let host = cpal::default_host();
        let device = match device_name {
            Some(name) => host
                .input_devices()
                .map_err(|e| e.to_string())?
                .find(|d| d.name().map(|n| n == name).unwrap_or(false))
                .ok_or_else(|| format!("Input device \"{name}\" not found"))?,
            None => host
                .default_input_device()
                .ok_or("No microphone / input device found")?,
        };
        let name = device.name().unwrap_or_else(|_| "Unknown device".into());
        let config = device
            .default_input_config()
            .map_err(|e| format!("Cannot query input config: {e}"))?;
        let sample_rate = config.sample_rate().0;
        let format = config.sample_format();
        let stream_config: cpal::StreamConfig = config.into();

        let shared = Arc::new(Mutex::new(Accumulator::default()));
        let err_fn = |e| eprintln!("audio stream error: {e}");

        macro_rules! build {
            ($t:ty, $to_f32:expr) => {{
                let shared = Arc::clone(&shared);
                device.build_input_stream(
                    &stream_config,
                    move |data: &[$t], _: &_| {
                        accumulate(&shared, data.iter().map(|&s| $to_f32(s)))
                    },
                    err_fn,
                    None,
                )
            }};
        }

        let stream = match format {
            SampleFormat::F32 => build!(f32, |s: f32| s),
            SampleFormat::F64 => build!(f64, |s: f64| s as f32),
            SampleFormat::I16 => build!(i16, |s: i16| s as f32 / i16::MAX as f32),
            SampleFormat::I32 => build!(i32, |s: i32| s as f32 / i32::MAX as f32),
            SampleFormat::I8 => build!(i8, |s: i8| s as f32 / i8::MAX as f32),
            SampleFormat::U16 => build!(u16, |s: u16| (s as f32 - 32768.0) / 32768.0),
            SampleFormat::U8 => build!(u8, |s: u8| (s as f32 - 128.0) / 128.0),
            other => return Err(format!("Unsupported sample format: {other:?}")),
        }
        .map_err(|e| format!("Cannot open input stream: {e}"))?;

        stream
            .play()
            .map_err(|e| format!("Cannot start input stream: {e}"))?;

        Ok(Self {
            _stream: stream,
            shared,
            device_name: name,
            sample_rate,
        })
    }

    /// Returns everything captured since the last call, or `None` if no new
    /// samples arrived.
    pub fn take_block(&self) -> Option<Block> {
        let mut acc = self.shared.lock().ok()?;
        if acc.count == 0 {
            return None;
        }
        let block = Block {
            rms: (acc.sum_squares / acc.count as f64).sqrt() as f32,
        };
        *acc = Accumulator::default();
        Some(block)
    }
}

fn accumulate(shared: &Mutex<Accumulator>, samples: impl Iterator<Item = f32>) {
    let mut sum = 0.0f64;
    let mut count = 0u64;
    for s in samples {
        sum += (s as f64) * (s as f64);
        count += 1;
    }
    if let Ok(mut acc) = shared.lock() {
        acc.sum_squares += sum;
        acc.count += count;
    }
}

/// Converts a linear amplitude (full scale = 1.0) to dBFS, floored at -120.
pub fn amplitude_to_dbfs(a: f32) -> f32 {
    if a <= 1e-6 { -120.0 } else { 20.0 * a.log10() }
}

/// Exponential time weighting, like the "Fast" (125 ms) / "Slow" (1 s)
/// settings on a sound level meter. Works in the power domain.
pub fn time_weight(prev_db: f32, new_db: f32, dt_secs: f32, tau_secs: f32) -> f32 {
    let alpha = 1.0 - (-dt_secs / tau_secs).exp();
    let prev_p = 10f32.powf(prev_db / 10.0);
    let new_p = 10f32.powf(new_db / 10.0);
    10.0 * (prev_p + alpha * (new_p - prev_p)).log10()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_scale_is_zero_dbfs() {
        assert!((amplitude_to_dbfs(1.0)).abs() < 1e-5);
        assert!((amplitude_to_dbfs(0.5) + 6.0206).abs() < 1e-3);
        assert_eq!(amplitude_to_dbfs(0.0), -120.0);
    }

    #[test]
    fn sine_rms_is_minus_3_db() {
        let acc = Mutex::new(Accumulator::default());
        let n = 48_000;
        accumulate(
            &acc,
            (0..n).map(|i| (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / 48_000.0).sin()),
        );
        let a = acc.lock().unwrap();
        let rms = (a.sum_squares / a.count as f64).sqrt() as f32;
        assert!((amplitude_to_dbfs(rms) + 3.0103).abs() < 0.01);
    }

    #[test]
    fn time_weighting_converges() {
        let mut v = 30.0;
        for _ in 0..200 {
            v = time_weight(v, 80.0, 0.016, 0.125);
        }
        assert!((v - 80.0).abs() < 0.01);
    }
}
