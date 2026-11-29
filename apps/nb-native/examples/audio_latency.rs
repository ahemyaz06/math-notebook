//! How long sound takes from this program to the speakers: opens the default output device as
//! the graph sounds do (cpal, its default buffer), plays silence for two seconds, and prints the
//! buffer each callback fills and how far ahead of playing it is filled.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::{Arc, Mutex};

fn main() {
    let host = cpal::default_host();
    let device = host.default_output_device().expect("an output device");
    let supported = device.default_output_config().expect("its default format");
    let config = supported.config();
    println!("device: {:?}", device.description().map(|d| d.name().to_string()).unwrap_or_default());
    println!("format: {:?}, {} Hz, {} channels, buffer {:?}", supported.sample_format(), config.sample_rate, config.channels, config.buffer_size);
    let seen: Arc<Mutex<Vec<(usize, f64)>>> = Arc::default();
    let s2 = seen.clone();
    let ch = config.channels as usize;
    let stream = device
        .build_output_stream::<f32, _, _>(
            config,
            move |out: &mut [f32], info| {
                out.fill(0.0);
                let ts = info.timestamp();
                let ahead = ts.playback.duration_since(ts.callback).as_secs_f64() * 1000.0;
                s2.lock().unwrap().push((out.len() / ch, ahead));
            },
            |e| eprintln!("stream error: {e}"),
            None,
        )
        .expect("a stream");
    stream.play().unwrap();
    std::thread::sleep(std::time::Duration::from_secs(2));
    drop(stream);
    let v = seen.lock().unwrap();
    let frames: Vec<usize> = v.iter().map(|x| x.0).collect();
    let ahead: Vec<f64> = v.iter().map(|x| x.1).collect();
    println!("callbacks: {}, frames each: {:?}", v.len(), &frames[..frames.len().min(8)]);
    println!("filled ahead of playing (ms): min {:.1}, max {:.1}", ahead.iter().cloned().fold(f64::MAX, f64::min), ahead.iter().cloned().fold(0.0, f64::max));
}
