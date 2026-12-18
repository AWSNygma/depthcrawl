//! cpal output stream setup. The callback drains the command queue without
//! blocking and pulls frames from the pre-allocated [`Mixer`].

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};
use crossbeam_channel::{Receiver, Sender};

use crate::mixer::{Cmd, Mixer};

pub struct Opened {
    pub stream: cpal::Stream,
    pub tx: Sender<Cmd>,
    pub sample_rate: u32,
    pub channels: u16,
}

/// Commands handled per callback at most (keeps the callback bounded).
const MAX_CMDS_PER_CALLBACK: usize = 256;

pub fn open() -> Result<Opened, String> {
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or_else(|| "no default output device".to_string())?;
    let name = device.description().map(|d| d.name().to_string()).unwrap_or_else(|_| "<unknown device>".to_string());
    let supported = device.default_output_config().map_err(|e| format!("{name}: no default output config: {e}"))?;
    let sample_rate = supported.sample_rate();
    let channels = supported.channels();
    let format = supported.sample_format();
    let config = StreamConfig { channels, sample_rate, buffer_size: cpal::BufferSize::Default };

    let (tx, rx) = crossbeam_channel::bounded::<Cmd>(1024);
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u32)
        .unwrap_or(0x1234_5678);
    let mixer = Mixer::new(sample_rate, seed);

    let stream = match format {
        SampleFormat::F32 => build::<f32>(&device, config, mixer, rx),
        SampleFormat::F64 => build::<f64>(&device, config, mixer, rx),
        SampleFormat::I16 => build::<i16>(&device, config, mixer, rx),
        SampleFormat::I32 => build::<i32>(&device, config, mixer, rx),
        SampleFormat::U16 => build::<u16>(&device, config, mixer, rx),
        SampleFormat::I8 => build::<i8>(&device, config, mixer, rx),
        SampleFormat::U8 => build::<u8>(&device, config, mixer, rx),
        other => Err(format!("unsupported sample format {other:?}")),
    }
    .map_err(|e| format!("{name}: {e}"))?;
    stream.play().map_err(|e| format!("{name}: failed to start stream: {e}"))?;
    log::info!("sfx: output '{name}' {sample_rate} Hz, {channels} ch, {format:?}");
    Ok(Opened { stream, tx, sample_rate, channels })
}

fn build<T>(device: &cpal::Device, config: StreamConfig, mut mixer: Mixer, rx: Receiver<Cmd>) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32> + Send + 'static,
{
    let channels = (config.channels as usize).max(1);
    let silence = T::from_sample(0.0f32);
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _info: &cpal::OutputCallbackInfo| {
                for _ in 0..MAX_CMDS_PER_CALLBACK {
                    match rx.try_recv() {
                        Ok(c) => mixer.handle(c),
                        Err(_) => break,
                    }
                }
                for frame in data.chunks_mut(channels) {
                    let [l, r] = mixer.next_frame();
                    if channels == 1 {
                        frame[0] = T::from_sample(0.5 * (l + r));
                    } else {
                        frame[0] = T::from_sample(l);
                        frame[1] = T::from_sample(r);
                        for x in frame.iter_mut().skip(2) {
                            *x = silence;
                        }
                    }
                }
            },
            |e: cpal::Error| log::warn!("sfx: output stream error: {e}"),
            None,
        )
        .map_err(|e| format!("failed to build output stream: {e}"))
}
