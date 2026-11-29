//! Audio procedural: sintetiza WAV PCM en memoria y reproduce con macroquad.

use macroquad::audio::{load_sound_from_bytes, play_sound, stop_sound, PlaySoundParams, Sound};
use std::f32::consts::PI;

pub const SAMPLE_RATE: u32 = 22_050;

/// Construye un WAV RIFF/PCM 16-bit mono válido a partir de samples [-1, 1].
pub fn build_wav(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let file_size = 36 + data_len;
    let mut out = Vec::with_capacity(44 + samples.len() * 2);

    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    let byte_rate = sample_rate * 2;
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());

    for &s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

fn env_exp(t: f32, decay: f32) -> f32 {
    (-t * decay).exp()
}

fn synth_shotgun(sr: u32) -> Vec<f32> {
    let n = (sr as f32 * 0.35) as usize;
    let mut s = vec![0.0; n];
    for (i, sample) in s.iter_mut().enumerate() {
        let t = i as f32 / sr as f32;
        let pitch = 90.0 * env_exp(t, 12.0) + 40.0;
        let boom = (2.0 * PI * pitch * t).sin() * env_exp(t, 8.0) * 0.7;
        let noise = (macroquad::rand::gen_range(-1.0_f32, 1.0)) * env_exp(t, 18.0) * 0.45;
        // Filtro burdo: mezcla ruido con seno grave.
        *sample = (boom + noise * 0.6).clamp(-1.0, 1.0);
    }
    s
}

fn synth_railgun(sr: u32) -> Vec<f32> {
    let n = (sr as f32 * 0.45) as usize;
    let mut s = vec![0.0; n];
    for (i, sample) in s.iter_mut().enumerate() {
        let t = i as f32 / sr as f32;
        let metallic = (2.0 * PI * (1800.0 - t * 900.0) * t).sin() * env_exp(t, 6.0) * 0.35;
        let zap = (2.0 * PI * 420.0 * t).sin()
            * (2.0 * PI * 60.0 * t).sin().abs()
            * env_exp(t, 4.0)
            * 0.55;
        let crackle = if (i % 17) < 3 {
            macroquad::rand::gen_range(-0.4_f32, 0.4) * env_exp(t, 10.0)
        } else {
            0.0
        };
        *sample = (metallic + zap + crackle).clamp(-1.0, 1.0);
    }
    s
}

fn synth_headshot(sr: u32) -> Vec<f32> {
    let n = (sr as f32 * 0.28) as usize;
    let mut s = vec![0.0; n];
    for (i, sample) in s.iter_mut().enumerate() {
        let t = i as f32 / sr as f32;
        let ding = (2.0 * PI * 2200.0 * t).sin() * env_exp(t, 7.0);
        let harm = (2.0 * PI * 3300.0 * t).sin() * env_exp(t, 9.0) * 0.5;
        *sample = ((ding + harm) * 0.7).clamp(-1.0, 1.0);
    }
    s
}

fn synth_hit(sr: u32) -> Vec<f32> {
    let n = (sr as f32 * 0.08) as usize;
    let mut s = vec![0.0; n];
    for (i, sample) in s.iter_mut().enumerate() {
        let t = i as f32 / sr as f32;
        let click = (2.0 * PI * 900.0 * t).sin() * env_exp(t, 40.0);
        let tick = macroquad::rand::gen_range(-0.5_f32, 0.5) * env_exp(t, 55.0);
        *sample = ((click + tick) * 0.6).clamp(-1.0, 1.0);
    }
    s
}

fn synth_whoosh(sr: u32) -> Vec<f32> {
    let n = (sr as f32 * 0.32) as usize;
    let mut s = vec![0.0; n];
    for (i, sample) in s.iter_mut().enumerate() {
        let t = i as f32 / sr as f32;
        let f = 180.0 + t * 900.0;
        let tone = (2.0 * PI * f * t).sin() * (t * PI / 0.32).sin().max(0.0);
        let air = macroquad::rand::gen_range(-0.3_f32, 0.3) * (1.0 - t / 0.32);
        *sample = ((tone * 0.45 + air) * 0.8).clamp(-1.0, 1.0);
    }
    s
}

fn synth_bass_drop(sr: u32) -> Vec<f32> {
    let n = (sr as f32 * 0.55) as usize;
    let mut s = vec![0.0; n];
    for (i, sample) in s.iter_mut().enumerate() {
        let t = i as f32 / sr as f32;
        let f = 110.0 * env_exp(t, 2.2) + 28.0;
        *sample = ((2.0 * PI * f * t).sin() * env_exp(t, 2.8) * 0.85).clamp(-1.0, 1.0);
    }
    s
}

fn synth_explosion(sr: u32) -> Vec<f32> {
    let n = (sr as f32 * 0.7) as usize;
    let mut s = vec![0.0; n];
    for (i, sample) in s.iter_mut().enumerate() {
        let t = i as f32 / sr as f32;
        let boom = (2.0 * PI * (70.0 * env_exp(t, 3.0) + 25.0) * t).sin() * env_exp(t, 3.5);
        let rumble = macroquad::rand::gen_range(-1.0_f32, 1.0) * env_exp(t, 4.5) * 0.5;
        *sample = ((boom * 0.7 + rumble) * 0.9).clamp(-1.0, 1.0);
    }
    s
}

fn synth_ambient_loop(sr: u32) -> Vec<f32> {
    // ~2s loop de bajo synthwave pulsante.
    let secs = 2.0;
    let n = (sr as f32 * secs) as usize;
    let mut s = vec![0.0; n];
    for (i, sample) in s.iter_mut().enumerate() {
        let t = i as f32 / sr as f32;
        let pulse = (2.0 * PI * 2.0 * t).sin().max(0.0).powf(2.0);
        let bass = (2.0 * PI * 55.0 * t).sin() * pulse * 0.35;
        let fifth = (2.0 * PI * 82.5 * t).sin() * pulse * 0.12;
        let pad = (2.0 * PI * 110.0 * t).sin() * 0.04 * (0.5 + 0.5 * (2.0 * PI * 0.5 * t).sin());
        *sample = (bass + fifth + pad).clamp(-1.0, 1.0);
    }
    s
}

async fn try_load(samples: &[f32]) -> Option<Sound> {
    let wav = build_wav(samples, SAMPLE_RATE);
    load_sound_from_bytes(&wav).await.ok()
}

pub struct GameAudio {
    shotgun: Option<Sound>,
    railgun: Option<Sound>,
    headshot: Option<Sound>,
    hit: Option<Sound>,
    whoosh: Option<Sound>,
    bass_drop: Option<Sound>,
    explosion: Option<Sound>,
    ambient: Option<Sound>,
    ambient_playing: bool,
    was_bullet_time: bool,
}

impl GameAudio {
    pub async fn load() -> Self {
        // Semilla estable para síntesis determinista en carga.
        macroquad::rand::srand(0xA11D10);

        let shotgun = try_load(&synth_shotgun(SAMPLE_RATE)).await;
        let railgun = try_load(&synth_railgun(SAMPLE_RATE)).await;
        let headshot = try_load(&synth_headshot(SAMPLE_RATE)).await;
        let hit = try_load(&synth_hit(SAMPLE_RATE)).await;
        let whoosh = try_load(&synth_whoosh(SAMPLE_RATE)).await;
        let bass_drop = try_load(&synth_bass_drop(SAMPLE_RATE)).await;
        let explosion = try_load(&synth_explosion(SAMPLE_RATE)).await;
        let ambient = try_load(&synth_ambient_loop(SAMPLE_RATE)).await;

        Self {
            shotgun,
            railgun,
            headshot,
            hit,
            whoosh,
            bass_drop,
            explosion,
            ambient,
            ambient_playing: false,
            was_bullet_time: false,
        }
    }

    fn play_opt(sound: &Option<Sound>, volume: f32) {
        if let Some(s) = sound {
            play_sound(
                s,
                PlaySoundParams {
                    looped: false,
                    volume,
                },
            );
        }
    }

    pub fn play_shotgun(&self) {
        Self::play_opt(&self.shotgun, 0.55);
    }

    pub fn play_railgun(&self) {
        Self::play_opt(&self.railgun, 0.5);
    }

    pub fn play_headshot(&self) {
        Self::play_opt(&self.headshot, 0.65);
    }

    pub fn play_hit(&self) {
        Self::play_opt(&self.hit, 0.4);
    }

    pub fn play_whoosh(&self) {
        Self::play_opt(&self.whoosh, 0.45);
    }

    pub fn play_explosion(&self) {
        Self::play_opt(&self.explosion, 0.6);
    }

    pub fn play_bass_drop(&self) {
        Self::play_opt(&self.bass_drop, 0.5);
    }

    pub fn start_ambient(&mut self) {
        if self.ambient_playing {
            return;
        }
        if let Some(s) = &self.ambient {
            play_sound(
                s,
                PlaySoundParams {
                    looped: true,
                    volume: 0.12,
                },
            );
            self.ambient_playing = true;
        }
    }

    pub fn stop_ambient(&mut self) {
        if let Some(s) = &self.ambient {
            stop_sound(s);
        }
        self.ambient_playing = false;
    }

    /// Detecta flanco de activación de bullet-time.
    pub fn update_bullet_time(&mut self, active: bool) {
        if active && !self.was_bullet_time {
            self.play_bass_drop();
        }
        self.was_bullet_time = active;
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_header_is_valid_riff_wave() {
        let samples = vec![0.0_f32; 100];
        let wav = build_wav(&samples, SAMPLE_RATE);
        assert!(wav.len() >= 44);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(&wav[36..40], b"data");
        let data_len = u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]);
        assert_eq!(data_len as usize, samples.len() * 2);
        assert_eq!(wav.len(), 44 + data_len as usize);
        let sr = u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]);
        assert_eq!(sr, SAMPLE_RATE);
    }

    #[test]
    fn wav_clamps_samples() {
        let wav = build_wav(&[2.0, -2.0, 0.5], 22_050);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(wav.len(), 44 + 6);
    }
}
