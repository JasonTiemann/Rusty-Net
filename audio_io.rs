// cpal glue: a mono microphone stream feeding a lock-free ring buffer, and a speaker stream that
// renders the oscillator bank from per-band target amplitudes shared through atomics.
// No locks or allocations happen inside either audio callback.
use crate::audio_synth::Synth;
use crate::constants::OUTPUT_NEURONS;
use atomic_float::AtomicF32;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{
    BuildStreamError, Device, FromSample, Sample, SampleFormat, SizedSample, Stream, StreamConfig,
};
use ringbuf::traits::{Producer, Split};
use ringbuf::{HeapCons, HeapProd, HeapRb};
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// Per-oscillator target amplitudes (0..1) written by the brain thread, read by the output callback.
pub type SynthTargets = Arc<[AtomicF32; OUTPUT_NEURONS]>;

pub fn new_synth_targets() -> SynthTargets {
    Arc::new(std::array::from_fn(|_| AtomicF32::new(0.0)))
}

/// Keep the stream alive for as long as audio should flow (dropping it stops capture).
pub struct AudioInput {
    pub _stream: Stream,
    pub consumer: HeapCons<f32>,
    pub sample_rate: u32,
}

pub struct AudioOutput {
    pub _stream: Stream,
    pub sample_rate: u32,
}

pub fn start_input() -> Result<AudioInput, String> {
    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or("no default input device (microphone) found")?;
    let supported = device
        .default_input_config()
        .map_err(|e| format!("input config: {e}"))?;
    let format = supported.sample_format();
    let config: StreamConfig = supported.config();
    let sample_rate = config.sample_rate.0;

    // ~1 second of headroom so a slow consumer never blocks the callback.
    let (producer, consumer) = HeapRb::<f32>::new(sample_rate as usize).split();

    let stream = match format {
        SampleFormat::F32 => build_input::<f32>(&device, &config, producer),
        SampleFormat::I16 => build_input::<i16>(&device, &config, producer),
        SampleFormat::U16 => build_input::<u16>(&device, &config, producer),
        other => return Err(format!("unsupported input sample format: {other:?}")),
    }
    .map_err(|e| format!("build input stream: {e}"))?;
    stream.play().map_err(|e| format!("start input stream: {e}"))?;

    Ok(AudioInput {
        _stream: stream,
        consumer,
        sample_rate,
    })
}

fn build_input<T>(
    device: &Device,
    config: &StreamConfig,
    mut producer: HeapProd<f32>,
) -> Result<Stream, BuildStreamError>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = config.channels as usize;
    device.build_input_stream(
        config,
        move |data: &[T], _| {
            // Downmix to mono; overflow samples are simply dropped.
            producer.push_iter(data.chunks(channels).map(|frame| {
                frame.iter().map(|s| f32::from_sample(*s)).sum::<f32>() / channels as f32
            }));
        },
        |err| eprintln!("input stream error: {err}"),
        None,
    )
}

pub fn start_output(targets: SynthTargets) -> Result<AudioOutput, String> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or("no default output device (speakers) found")?;
    let supported = device
        .default_output_config()
        .map_err(|e| format!("output config: {e}"))?;
    let format = supported.sample_format();
    let config: StreamConfig = supported.config();
    let sample_rate = config.sample_rate.0;

    let stream = match format {
        SampleFormat::F32 => build_output::<f32>(&device, &config, targets),
        SampleFormat::I16 => build_output::<i16>(&device, &config, targets),
        SampleFormat::U16 => build_output::<u16>(&device, &config, targets),
        other => return Err(format!("unsupported output sample format: {other:?}")),
    }
    .map_err(|e| format!("build output stream: {e}"))?;
    stream.play().map_err(|e| format!("start output stream: {e}"))?;

    Ok(AudioOutput {
        _stream: stream,
        sample_rate,
    })
}

fn build_output<T>(
    device: &Device,
    config: &StreamConfig,
    targets: SynthTargets,
) -> Result<Stream, BuildStreamError>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = config.channels as usize;
    let mut synth = Synth::new(config.sample_rate.0 as f32);
    let mut snapshot = [0.0_f32; OUTPUT_NEURONS];

    device.build_output_stream(
        config,
        move |data: &mut [T], _| {
            for (slot, target) in snapshot.iter_mut().zip(targets.iter()) {
                *slot = target.load(Ordering::Relaxed);
            }
            for frame in data.chunks_mut(channels) {
                let value = T::from_sample(synth.next_sample(&snapshot));
                frame.fill(value);
            }
        },
        |err| eprintln!("output stream error: {err}"),
        None,
    )
}
