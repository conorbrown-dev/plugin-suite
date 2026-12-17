//! Run a WAV file through the bus compressor's sound engine without REAPER.
//! Handy for quick A/B listening, or for checking a change on a real stem.
//!
//! Run: cargo run -p bus_comp --release --example render -- in.wav out.wav threshold=-18 ratio=4 attack=10 release=auto makeup=3 mix=100 hpf=90 colour=20 os=2
//! Any setting you leave out keeps the plugin's default.
//! Start from a preset with preset=djent, preset=prog or "preset=pop punk"; later settings change it.

use bus_comp::engine::{BusCompEngine, Release, Settings};
use bus_comp::presets::Preset;
use suite_dsp::OversamplingFactor;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: render <in.wav> <out.wav> [input=0] [threshold=-18] [ratio=4] [attack=10] [release=auto|ms] [makeup=0] [mix=100] [hpf=20] [colour=20] [os=1|2|4]");
        std::process::exit(1);
    }
    let mut s = Settings::default();
    for kv in &args[2..] {
        let (k, v) = kv.split_once('=').expect("settings look like name=value");
        let num = || v.parse::<f32>().expect("number");
        match k {
            "preset" => s = Preset::find(v).unwrap_or_else(|| panic!("no preset called {v}")).settings(),
            "input" => s.input_db = num(),
            "threshold" => s.threshold_db = num(),
            "ratio" => s.ratio = num(),
            "attack" => s.attack_ms = num(),
            "release" => s.release = if v == "auto" { Release::Auto } else { Release::Manual { ms: num() } },
            "makeup" => s.makeup_db = num(),
            "mix" => s.mix = num() / 100.0,
            "hpf" => s.sc_hpf_hz = num(),
            "colour" | "color" => s.colour = num() / 100.0,
            "os" => {
                s.oversampling = match v {
                    "1" => OversamplingFactor::Off,
                    "4" => OversamplingFactor::X4,
                    _ => OversamplingFactor::X2,
                }
            }
            other => panic!("unknown setting {other}"),
        }
    }

    let mut reader = hound::WavReader::open(&args[0]).expect("open input wav");
    let spec = reader.spec();
    let channels = spec.channels as usize;
    assert!(channels == 1 || channels == 2, "mono or stereo files only");
    let samples: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().map(|s| s.unwrap()).collect(),
        hound::SampleFormat::Int => {
            let scale = (1u64 << (spec.bits_per_sample - 1)) as f32;
            reader.samples::<i32>().map(|s| s.unwrap() as f32 / scale).collect()
        }
    };

    let mut engine = BusCompEngine::new(spec.sample_rate as f32);
    engine.set(s);
    let latency = engine.latency();
    let frames = samples.len() / channels;

    // Feed extra silence at the end, then drop the first `latency` frames, so
    // the output lines up exactly with the input.
    let mut out = Vec::with_capacity(samples.len());
    let mut max_gr = 0.0f32;
    for f in 0..frames + latency {
        let mut frame = [0.0f32; 2];
        for ch in 0..channels {
            frame[ch] = if f < frames { samples[f * channels + ch] } else { 0.0 };
        }
        max_gr = max_gr.max(engine.process_frame(&mut frame[..channels]));
        if f >= latency {
            out.extend_from_slice(&frame[..channels]);
        }
    }

    let out_spec = hound::WavSpec { channels: spec.channels, sample_rate: spec.sample_rate, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
    let mut writer = hound::WavWriter::create(&args[1], out_spec).expect("create output wav");
    for v in out {
        writer.write_sample(v).unwrap();
    }
    writer.finalize().unwrap();
    println!("Wrote {} ({frames} frames). Most gain reduction: {max_gr:.1} dB", args[1]);
}
