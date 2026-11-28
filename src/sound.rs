//! Alarm sounds, played through the Windows mixer: a synthesised chime plus the sounds Windows ships.

use std::{
    f32::consts::TAU,
    os::windows::ffi::OsStrExt as _,
    path::PathBuf,
    sync::{
        OnceLock,
        atomic::{AtomicU8, Ordering},
    },
    time::Duration,
};
use windows::{
    Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_FLAGS, SND_LOOP, SND_MEMORY, SND_NODEFAULT},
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

/// What the speaker is busy with, so a preview never cuts off a real alarm.
static MODE: AtomicU8 = AtomicU8::new(IDLE);
const IDLE: u8 = 0;
const PREVIEW: u8 = 1;
const RINGING: u8 = 2;

/// Sound 0 is Mantel's own chime. The rest are the alarm sounds that ship with Windows,
/// named as the Windows Clock app names them.
const NAMES: [&str; 11] = [
    "Mantel",
    "Chimes",
    "Xylophone",
    "Chords",
    "Tap",
    "Jingle",
    "Transition",
    "Descending",
    "Bounce",
    "Echo",
    "Ascending",
];

/// Null-terminated paths of the Windows sounds that exist on this machine, by sound id.
fn files() -> &'static [Option<Vec<u16>>] {
    static FILES: OnceLock<Vec<Option<Vec<u16>>>> = OnceLock::new();
    FILES.get_or_init(|| {
        let windows = std::env::var_os("WINDIR").map(PathBuf::from).unwrap_or_else(|| r"C:\Windows".into());
        (0..NAMES.len())
            .map(|id| {
                let path = windows.join("Media").join(format!("Alarm{id:02}.wav"));
                (id > 0 && path.is_file()).then(|| path.as_os_str().encode_wide().chain([0]).collect())
            })
            .collect()
    })
}

fn file(sound: u8) -> Option<&'static [u16]> {
    files().get(sound as usize)?.as_deref()
}

/// Every sound that can be picked, in menu order.
pub fn available() -> Vec<u8> {
    (0..NAMES.len() as u8).filter(|id| *id == 0 || file(*id).is_some()).collect()
}

/// A missing or unknown sound falls back to the chime, and is named as such.
pub fn name(sound: u8) -> &'static str {
    if file(sound).is_some() { NAMES[sound as usize] } else { NAMES[0] }
}

/// Length of a WAV file, from its header.
fn wav_duration(bytes: &[u8]) -> Option<Duration> {
    let word = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    let (mut at, mut byte_rate) = (12, 0);
    while at + 8 <= bytes.len() {
        let size = word(at + 4)?;
        match &bytes[at..at + 4] {
            b"fmt " => byte_rate = word(at + 16)?,
            b"data" if byte_rate > 0 => return Some(Duration::from_millis(size as u64 * 1000 / byte_rate as u64)),
            _ => {}
        }
        at += 8 + size as usize + (size as usize & 1);
    }
    None
}

/// How long one play of the sound lasts.
pub fn duration(sound: u8) -> Duration {
    file(sound)
        .and_then(|path| std::fs::read(String::from_utf16_lossy(&path[..path.len() - 1])).ok())
        .and_then(|bytes| wav_duration(&bytes))
        .unwrap_or(Duration::from_millis(1600))
}

fn play(sound: u8, flags: SND_FLAGS) {
    unsafe {
        let _ = match file(sound) {
            Some(path) => PlaySoundW(PCWSTR(path.as_ptr()), None, SND_FILENAME | SND_ASYNC | SND_NODEFAULT | flags),
            None => play_memory(alarm_wav(), flags),
        };
    }
}

unsafe fn play_memory(bytes: &'static [u8], flags: SND_FLAGS) -> windows::core::BOOL {
    unsafe { PlaySoundW(PCWSTR(bytes.as_ptr() as *const u16), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT | flags) }
}

/// Loop the sound until `stop` is called.
pub fn start_alarm(sound: u8) {
    MODE.store(RINGING, Ordering::Relaxed);
    play(sound, SND_LOOP);
}

/// Play the sound once. Does nothing, and returns false, while an alarm is ringing.
pub fn preview(sound: u8) -> bool {
    if MODE.load(Ordering::Relaxed) == RINGING {
        return false;
    }
    MODE.store(PREVIEW, Ordering::Relaxed);
    play(sound, SND_FLAGS(0));
    true
}

pub fn stop_preview() {
    if MODE.load(Ordering::Relaxed) == PREVIEW {
        stop();
    }
}

/// One quiet two-note ping.
pub fn ping() {
    if MODE.load(Ordering::Relaxed) == RINGING {
        return;
    }
    MODE.store(IDLE, Ordering::Relaxed);
    unsafe {
        let _ = play_memory(ping_wav(), SND_FLAGS(0));
    }
}

pub fn stop() {
    MODE.store(IDLE, Ordering::Relaxed);
    unsafe {
        let _ = PlaySoundW(PCWSTR::null(), None, SND_FLAGS(0));
    }
}
