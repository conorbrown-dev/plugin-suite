//! Factory presets: starting points for a bass bus in three styles.
//!
//! Thresholds assume a bass bus that peaks around -6 dBFS. If yours runs
//! hotter or quieter, move Threshold until the GR meter reads the target in
//! each preset's description, then match OUT to IN with Makeup.

use crate::engine::Settings;
use crate::params::{Attack, Oversampling, Ratio, Release};

#[derive(Debug, Clone, Copy)]
pub struct Preset {
    pub name: &'static str,
    /// One line shown when you hover over the preset.
    pub description: &'static str,
    pub threshold_db: f32,
    pub ratio: Ratio,
    pub attack: Attack,
    pub release: Release,
    pub makeup_db: f32,
    /// 0.0 to 1.0
    pub mix: f32,
    /// 20 Hz means off.
    pub sc_hpf_hz: f32,
    /// 0.0 to 1.0
    pub colour: f32,
    pub oversampling: Oversampling,
}

pub const PRESETS: &[Preset] = &[
    Preset {
        name: "Default",
        description: "The plugin's starting settings.",
        threshold_db: -12.0,
        ratio: Ratio::R4,
        attack: Attack::A10,
        release: Release::Auto,
        makeup_db: 0.0,
        mix: 1.0,
        sc_hpf_hz: 20.0,
        colour: 0.2,
        oversampling: Oversampling::X2,
    },
    Preset {
        name: "Djent bass",
        description: "Brutal and flat: every note at the same level, lots of growl. Aim for 10 to 16 dB on GR on the loudest notes.",
        threshold_db: -30.0,
        ratio: Ratio::R10,
        attack: Attack::A1,
        release: Release::R0_1,
        makeup_db: 12.0,
        mix: 1.0,
        sc_hpf_hz: 20.0,
        colour: 0.6,
        oversampling: Oversampling::X4,
    },
    Preset {
        name: "Prog metal bass",
        description: "Controlled but alive, so fast lines stay clear. Aim for 3 to 5 dB on GR on the loudest notes.",
        threshold_db: -20.0,
        ratio: Ratio::R4,
        attack: Attack::A10,
        release: Release::Auto,
        makeup_db: 3.5,
        mix: 1.0,
        sc_hpf_hz: 20.0,
        colour: 0.3,
        oversampling: Oversampling::X2,
    },
    Preset {
        name: "Pop punk bass",
        description: "Punchy and driving, pumps a little with eighth notes. Aim for 6 to 9 dB on GR on the loudest notes.",
        threshold_db: -24.0,
        ratio: Ratio::R4,
        attack: Attack::A3,
        release: Release::R0_1,
        makeup_db: 5.0,
        mix: 1.0,
        sc_hpf_hz: 20.0,
        colour: 0.45,
        oversampling: Oversampling::X2,
    },
];

impl Preset {
    /// The same values in the form the sound engine uses.
    /// Input stays at 0 dB here; in the plugin a preset leaves Input alone.
    pub fn settings(&self) -> Settings {
        Settings {
            input_db: 0.0,
            threshold_db: self.threshold_db,
            ratio: self.ratio.value(),
            attack_ms: self.attack.ms(),
            release: self.release.to_engine(),
            makeup_db: self.makeup_db,
            mix: self.mix,
            sc_hpf_hz: self.sc_hpf_hz,
            colour: self.colour,
            oversampling: self.oversampling.to_engine(),
        }
    }

    pub fn find(name: &str) -> Option<&'static Preset> {
        let wanted = name.to_ascii_lowercase().replace(['-', '_'], " ");
        PRESETS.iter().find(|p| {
            let n = p.name.to_ascii_lowercase();
            n == wanted || n.starts_with(&wanted)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::BusCompEngine;

    const SR: f32 = 48_000.0;

    /// A stand-in for a bass bus: plucked notes on a buzzy low tone, peaking
    /// near -6 dBFS, with every fourth note played harder.
    fn bass_line(seconds: f32, note_len_s: f32) -> Vec<f32> {
        let n = (seconds * SR) as usize;
        let note_len = (note_len_s * SR) as usize;
        let freqs = [41.2f32, 41.2, 55.0, 49.0];
        (0..n)
            .map(|i| {
                let note = i / note_len;
                let t = (i % note_len) as f32 / SR;
                let f = freqs[note % freqs.len()];
                let accent = if note % 4 == 0 { 1.0 } else { 0.55 };
                let env = accent * (-t * 6.0).exp();
                let phase = (i as f32 * f / SR).fract();
                let buzz = (2.0 * std::f32::consts::PI * phase).sin() * 0.7 + (2.0 * phase - 1.0) * 0.3;
                0.5 * env * buzz
            })
            .collect()
    }

    fn rms_db(x: &[f32]) -> f32 {
        let ms = x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32;
        10.0 * ms.max(1e-12).log10()
    }

    /// Returns (average gain reduction in dB, output minus input loudness in dB,
    /// most gain reduction in dB).
    fn run(p: &Preset, note_len_s: f32) -> (f32, f32, f32) {
        let input = bass_line(6.0, note_len_s);
        let mut e = BusCompEngine::new(SR);
        e.set(p.settings());
        let lat = e.latency();
        let mut out = Vec::new();
        let mut gr_sum = 0.0;
        let mut gr_max = 0.0f32;
        for i in 0..input.len() + lat {
            let x = input.get(i).copied().unwrap_or(0.0);
            let mut frame = [x, x];
            let gr = e.process_frame(&mut frame);
            if i >= lat {
                out.push(frame[0]);
                gr_sum += gr;
                gr_max = gr_max.max(gr);
            }
        }
        // Skip the first second while things settle.
        let skip = SR as usize;
        (gr_sum / out.len() as f32, rms_db(&out[skip..]) - rms_db(&input[skip..]), gr_max)
    }

    #[test]
    fn presets_fit_the_controls() {
        for p in PRESETS {
            assert!((-40.0..=0.0).contains(&p.threshold_db), "{}", p.name);
            assert!((0.0..=20.0).contains(&p.makeup_db), "{}", p.name);
            assert!((0.0..=1.0).contains(&p.mix), "{}", p.name);
            assert!((20.0..=500.0).contains(&p.sc_hpf_hz), "{}", p.name);
            assert!((0.0..=1.0).contains(&p.colour), "{}", p.name);
        }
    }

    #[test]
    fn presets_squeeze_in_the_intended_order_and_keep_level() {
        // Eighth notes at about 180 bpm for pop punk, sixteenths for djent
        // chugs, a mid-tempo line for prog.
        let djent = run(Preset::find("djent").unwrap(), 0.083);
        let prog = run(Preset::find("prog").unwrap(), 0.125);
        let punk = run(Preset::find("pop punk").unwrap(), 0.167);
        println!("djent {djent:?} prog {prog:?} punk {punk:?}");
        assert!(djent.0 > punk.0 && punk.0 > prog.0, "djent squeezes most, prog least");
        for (name, (_, level, _)) in [("djent", djent), ("prog", prog), ("punk", punk)] {
            assert!(level.abs() < 2.0, "{name} makeup should keep the level about the same, got {level:.1} dB");
        }
    }
}
