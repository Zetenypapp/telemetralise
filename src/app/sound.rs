//! Braking beeps and the voice after a lap. Windows only; silent elsewhere.

use std::sync::mpsc::{channel, Sender};

/// A short tone as a WAV file in memory, with soft ends so it doesn't click.
fn tone(hz: f32, ms: u32, volume: f32) -> Vec<u8> {
    let rate = 22_050u32;
    let n = rate * ms / 1000;
    let mut out = Vec::with_capacity(44 + n as usize * 2);
    out.extend(b"RIFF");
    out.extend((36 + n * 2).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend([1, 0, 1, 0]);
    out.extend(rate.to_le_bytes());
    out.extend((rate * 2).to_le_bytes());
    out.extend([2, 0, 16, 0]);
    out.extend(b"data");
    out.extend((n * 2).to_le_bytes());
    for i in 0..n {
        let edge = (i.min(n - i) as f32 / (rate as f32 * 0.006)).min(1.0);
        let v = (i as f32 / rate as f32 * hz * std::f32::consts::TAU).sin() * edge * volume.clamp(0.0, 1.0) * 0.6;
        out.extend(((v * 32_000.0) as i16).to_le_bytes());
    }
    out
}

pub struct Sound {
    beep: Sender<(f32, u32, f32)>,
    voice: Sender<(String, f32)>,
}

impl Sound {
    pub fn new() -> Self {
        let (beep, beeps) = channel::<(f32, u32, f32)>();
        std::thread::spawn(move || {
            while let Ok((hz, ms, volume)) = beeps.recv() {
                play(&tone(hz, ms, volume));
            }
        });
        let (voice, lines) = channel::<(String, f32)>();
        std::thread::spawn(move || { let _ = speak(&lines); });
        Self { beep, voice }
    }

    pub fn beep(&self, hz: f32, ms: u32, volume: f32) {
        let _ = self.beep.send((hz, ms, volume / 100.0));
    }

    pub fn say(&self, words: String, volume: f32) {
        let _ = self.voice.send((words, volume));
    }
}

impl Default for Sound {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(windows)]
fn play(wav: &[u8]) {
    use windows::{core::PCSTR, Win32::Media::Audio::{PlaySoundA, SND_MEMORY, SND_NODEFAULT, SND_SYNC}};
    // SAFETY: the sound is a complete WAV in memory that outlives the call, which waits for its end.
    unsafe { let _ = PlaySoundA(PCSTR(wav.as_ptr()), None, SND_MEMORY | SND_NODEFAULT | SND_SYNC); }
}

#[cfg(windows)]
fn speak(lines: &std::sync::mpsc::Receiver<(String, f32)>) -> windows::core::Result<()> {
    use windows::{core::HSTRING, Win32::{Media::Speech::{ISpVoice, SpVoice}, System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED}}};
    // SAFETY: plain COM calls, all from this one thread.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let voice: ISpVoice = CoCreateInstance(&SpVoice, None, CLSCTX_ALL)?;
        while let Ok((words, volume)) = lines.recv() {
            voice.SetVolume(volume.clamp(0.0, 100.0) as u16)?;
            voice.Speak(&HSTRING::from(words), 0, None)?;
        }
        Ok(())
    }
}

#[cfg(not(windows))]
fn play(_: &[u8]) {}
#[cfg(not(windows))]
fn speak(_: &std::sync::mpsc::Receiver<(String, f32)>) -> Result<(), ()> { Ok(()) }

#[test]
fn a_tone_is_a_whole_wav() {
    let wav = tone(880.0, 100, 1.0);
    assert_eq!(u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize + 8, wav.len());
    assert_eq!(&wav[36..40], b"data");
}

#[cfg(windows)]
#[test]
#[ignore = "needs a Windows voice; silent"]
fn the_voice_speaks() {
    let (send, lines) = channel();
    send.send(("Lap one, 1:26.0".to_string(), 0.0)).unwrap();
    drop(send);
    speak(&lines).unwrap();
}
