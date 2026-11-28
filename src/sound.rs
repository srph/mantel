//! Synthesised chimes played through the Windows mixer. No audio files, no extra dependencies.

use std::{f32::consts::TAU, sync::OnceLock};
use windows::{
    Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FLAGS, SND_LOOP, SND_MEMORY, SND_NODEFAULT},
    core::PCWSTR,
};

const RATE: u32 = 44_100;

static ALARM: OnceLock<Vec<u8>> = OnceLock::new();
static PING: OnceLock<Vec<u8>> = OnceLock::new();

/// A soft mallet note: fundamental plus two quieter, faster-decaying overtones.
fn note(buf: &mut [f32], start_s: f32, freq: f32, amp: f32, decay_s: f32) {
    let start = (start_s * RATE as f32) as usize;
    for (i, sample) in buf.iter_mut().enumerate().skip(start) {
        let t = (i - start) as f32 / RATE as f32;
        let attack = (t / 0.006).min(1.0);
        let body = (TAU * freq * t).sin() * (-t / decay_s).exp();
        let second = 0.30 * (TAU * freq * 2.0 * t).sin() * (-t / (decay_s * 0.45)).exp();
        let third = 0.10 * (TAU * freq * 3.0 * t).sin() * (-t / (decay_s * 0.25)).exp();
        *sample += amp * attack * (body + second + third);
    }
}

fn wav(samples: &[f32]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        let v = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

fn alarm_wav() -> &'static [u8] {
    ALARM.get_or_init(|| {
        // A rising G-major arpeggio, then a rest. The whole buffer loops.
        let mut buf = vec![0.0; (RATE as f32 * 2.4) as usize];
        note(&mut buf, 0.00, 783.99, 0.26, 0.42);
        note(&mut buf, 0.17, 987.77, 0.26, 0.42);
        note(&mut buf, 0.34, 1174.66, 0.26, 0.46);
        note(&mut buf, 0.51, 1567.98, 0.24, 0.60);
        wav(&buf)
    })
}

fn ping_wav() -> &'static [u8] {
    PING.get_or_init(|| {
        let mut buf = vec![0.0; (RATE as f32 * 1.3) as usize];
        note(&mut buf, 0.00, 1174.66, 0.16, 0.34);
        note(&mut buf, 0.11, 1567.98, 0.15, 0.48);
        wav(&buf)
    })
}

fn play(bytes: &'static [u8], flags: SND_FLAGS) {
    unsafe {
        let _ = PlaySoundW(
            PCWSTR(bytes.as_ptr() as *const u16),
            None,
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT | flags,
        );
    }
}

/// Loop the alarm chime until `stop` is called.
pub fn start_alarm() {
    play(alarm_wav(), SND_LOOP);
}

/// One quiet two-note ping.
pub fn ping() {
    play(ping_wav(), SND_FLAGS(0));
}

pub fn stop() {
    unsafe {
        let _ = PlaySoundW(PCWSTR::null(), None, SND_FLAGS(0));
    }
}
