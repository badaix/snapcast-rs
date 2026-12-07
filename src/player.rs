//! Audio player based on cpal

use std::sync::atomic::{AtomicI16, Ordering::Relaxed};

use crate::stream::AudioStream;
use cpal::{
    Device, Error, ErrorKind, FromSample, OutputCallbackInfo, SizedSample, StreamConfig,
    SupportedStreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use log::{debug, info, trace};
use std::sync::{Arc, Mutex};

pub struct Player {
    stream: Option<cpal::Stream>,
    pub volume: Arc<AtomicI16>,
    device: Device,
}

impl Player {
    pub fn new(device: &Option<String>) -> Self {
        let host = cpal::default_host();
        let dev: Device;
        if device.is_none() {
            debug!("Soundcard: None");
            dev = host.default_output_device().unwrap();
        } else {
            let idx = device.as_ref().unwrap().trim().parse::<usize>();
            if let Ok(idx) = &idx {
                debug!("Soundcard idx: {}", idx);
                dev = host.output_devices().unwrap().nth(*idx).unwrap();
            } else {
                debug!("Soundcard card: {}", device.as_ref().unwrap());
                dev = host
                    .output_devices()
                    .unwrap()
                    .find(|d| d.id().unwrap().id().contains(device.as_ref().unwrap()))
                    .unwrap();
            }
        }

        info!("Player device: {}", dev.id().unwrap());

        Player {
            stream: None,
            volume: Arc::new(AtomicI16::new(100)),
            device: dev,
        }
    }

    pub fn print_devices() {
        let host = cpal::default_host();
        if let Ok(devices) = host.output_devices() {
            for (id, dev) in devices.enumerate() {
                println!("{}: {}", id, dev.id().unwrap());
                for desc in dev.description().unwrap().extended() {
                    println!("{}", desc);
                }
                println!();
            }
        }
    }

    pub fn play(&mut self, audiostream: Arc<Mutex<AudioStream>>) {
        // let host = cpal::default_host();
        // let device = host
        //     .default_output_device()
        //     .expect("no output device available");

        let channels: u16;
        let rate: u32;
        {
            let stream = audiostream.lock().unwrap();
            channels = stream.sampleformat.channels;
            rate = stream.sampleformat.rate;
        }

        let config = SupportedStreamConfig::new(
            channels,
            rate,
            *self.device.default_output_config().unwrap().buffer_size(),
            cpal::SampleFormat::I16,
        );

        self.run::<i16>(
            &self.device.clone(),
            config.into(),
            audiostream,
            Arc::clone(&self.volume),
        )
        .unwrap();
    }

    pub fn run<T>(
        &mut self,
        device: &Device,
        config: StreamConfig,
        audiostream: Arc<Mutex<AudioStream>>,
        volume: Arc<AtomicI16>,
    ) -> Result<(), anyhow::Error>
    where
        T: SizedSample + FromSample<f32>,
    {
        // let sample_rate = config.sample_rate as f32;
        let channels = config.channels as usize;

        let err_fn = |err: Error| match err.kind() {
            ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied => {
                eprintln!("{err}")
            }
            _ => eprintln!("Stream error: {err}"),
        };

        self.stream = Some(device.build_output_stream(
            config,
            move |data: &mut [T], info: &OutputCallbackInfo| {
                let when = info.timestamp().playback - info.timestamp().callback;

                // if info.xrun() {
                //     eprintln!("output underrun");
                // }
                // if muted, volume is set to -1 * volume
                trace!(
                    "Callback ts: {:?}, playback ts: {:?}, diff: {:?}",
                    info.timestamp().callback,
                    info.timestamp().playback,
                    info.timestamp().playback - info.timestamp().callback
                );
                let vol: f32 = f32::max(volume.load(Relaxed) as f32 / 100., 0.);
                // debug!("Callback, volume: {}", vol);
                let mut audiostream = audiostream.lock().unwrap();
                let samples =
                    audiostream.get_player_cbunk(when, data.chunks(channels).len() as u32);
                let mut sample_idx = 0;
                for frame in data.chunks_mut(channels) {
                    for sample in frame.iter_mut() {
                        *sample = T::from_sample(samples[sample_idx] * vol);
                        sample_idx += 1;
                    }
                }
            },
            err_fn,
            None,
        )?);

        Ok(self.stream.as_mut().unwrap().play()?)
    }
}

// fn write_data<T>(output: &mut [T], channels: usize, next_sample: &mut dyn FnMut() -> f32)
// where
//     T: Sample + FromSample<f32>,
// {
//     debug!("write data");
//     for frame in output.chunks_mut(channels) {
//         let value: T = T::from_sample(next_sample());
//         for sample in frame.iter_mut() {
//             *sample = value;
//         }
//     }
// }

// fn write_silence<T>(data: &mut [T], _: &cpal::OutputCallbackInfo)
// where
//     T: Sample + FromSample<f32>,
// {
//     debug!("write silence");
//     for sample in data.iter_mut() {
//         *sample = T::from_sample(rand::random_range(-10000..10000) as f32 / 100.0); // Sample::EQUILIBRIUM;
//     }
// }
