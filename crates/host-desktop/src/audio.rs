//! Sound for the desktop host: rodio on a thread of its own, which owns the output device (so the
//! host stays `Send`). The thread starts with the first sound and ends when the host is dropped.

use std::io::Cursor;
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::time::Duration;

use rodio::source::SineWave;
use rodio::{Decoder, DeviceSinkBuilder, Player, Source};

/// At most this many sounds play at once; a new one beyond it stops the oldest.
const MAX_PLAYING: usize = 32;

enum Msg {
    Play(Vec<u8>),
    Beep,
    Stop,
}

/// Why a sound did not play.
#[derive(Debug, PartialEq)]
pub enum AudioError {
    /// The machine has no sound output (or it would not open).
    NoOutput,
    /// The bytes are not a sound this build plays (WAV, MP3, Ogg Vorbis, FLAC).
    NotASound(String),
}

/// The sound output of one host.
#[derive(Default)]
pub struct Audio {
    tx: Option<Sender<Msg>>,
    no_output: bool,
}

/// `Ok` when `bytes` is a sound this build can play.
pub fn check(bytes: &[u8]) -> Result<(), AudioError> {
    // rodio's decoders own their data ('static), hence the copy; sounds are small.
    Decoder::new(Cursor::new(bytes.to_vec())).map(|_| ()).map_err(|e| AudioError::NotASound(e.to_string()))
}

impl Audio {
    /// Plays `bytes` (checked first, so a broken file is reported here, not lost on the thread).
    pub fn play(&mut self, bytes: &[u8]) -> Result<(), AudioError> {
        check(bytes)?;
        self.send(Msg::Play(bytes.to_vec()))
    }

    /// A short tone.
    pub fn beep(&mut self) -> Result<(), AudioError> {
        self.send(Msg::Beep)
    }

    /// Stops every sound (nothing to do before the first one).
    pub fn stop(&mut self) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(Msg::Stop);
        }
    }

    fn send(&mut self, msg: Msg) -> Result<(), AudioError> {
        if self.no_output {
            return Err(AudioError::NoOutput);
        }
        if self.tx.is_none() {
            self.tx = Some(self.start()?);
        }
        match &self.tx {
            Some(tx) if tx.send(msg).is_ok() => Ok(()),
            _ => {
                self.tx = None;
                Err(AudioError::NoOutput)
            }
        }
    }

    /// Starts the sound thread and waits until it has the output device (or knows there is none).
    fn start(&mut self) -> Result<Sender<Msg>, AudioError> {
        let (tx, rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let spawned = std::thread::Builder::new().name("hyperspace-sound".into()).spawn(move || run(&rx, &ready_tx));
        let ready = spawned.is_ok() && matches!(ready_rx.recv(), Ok(true));
        if ready {
            Ok(tx)
        } else {
            self.no_output = true;
            log::warn!("no sound output; sounds will be silent");
            Err(AudioError::NoOutput)
        }
    }
}

/// The sound thread: opens the default output, then plays what it is sent until the host goes.
fn run(rx: &Receiver<Msg>, ready: &SyncSender<bool>) {
    let mut sink = match DeviceSinkBuilder::open_default_sink() {
        Ok(sink) => sink,
        Err(e) => {
            log::warn!("sound output: {e}");
            let _ = ready.send(false);
            return;
        }
    };
    sink.log_on_drop(false);
    let _ = ready.send(true);
    let mut playing: Vec<Player> = Vec::new();
    while let Ok(msg) = rx.recv() {
        playing.retain(|p| !p.empty());
        let player = || Player::connect_new(sink.mixer());
        match msg {
            Msg::Play(bytes) => {
                if let Ok(sound) = Decoder::new(Cursor::new(bytes)) {
                    let p = player();
                    p.append(sound);
                    playing.push(p);
                }
            }
            Msg::Beep => {
                let p = player();
                let ms = Duration::from_millis;
                p.append(SineWave::new(880.0).take_duration(ms(160)).fade_in(ms(8)).fade_out(ms(40)).amplify(0.25));
                playing.push(p);
            }
            Msg::Stop => {
                for p in playing.drain(..) {
                    p.stop();
                }
            }
        }
        while playing.len() > MAX_PLAYING {
            playing.remove(0).stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AudioError, check};

    /// A WAV file: `samples` of 16-bit mono at 8 kHz.
    fn wav(samples: &[i16]) -> Vec<u8> {
        let data = u32::try_from(samples.len() * 2).unwrap();
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes()); // PCM
        out.extend_from_slice(&1u16.to_le_bytes()); // mono
        out.extend_from_slice(&8000u32.to_le_bytes());
        out.extend_from_slice(&16000u32.to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data.to_le_bytes());
        for s in samples {
            out.extend_from_slice(&s.to_le_bytes());
        }
        out
    }

    /// Run by hand (`cargo test -p hs-host-desktop -- --ignored`): opens and closes the sound
    /// output without playing anything.
    #[test]
    #[ignore = "needs this machine's sound output"]
    fn the_sound_output_opens() {
        let sink = rodio::DeviceSinkBuilder::open_default_sink();
        assert!(sink.is_ok(), "{:?}", sink.err().map(|e| e.to_string()));
    }

    /// MP3 silence written by hand: MPEG-1 Layer III frames at 128 kbit/s, 44.1 kHz, joint stereo
    /// (header FF FB 90 64), each 417 bytes, with all-zero side information (no audio data).
    fn mp3_silence(frames: usize) -> Vec<u8> {
        let mut out = Vec::new();
        for _ in 0..frames {
            out.extend_from_slice(&[0xFF, 0xFB, 0x90, 0x64]);
            out.extend(std::iter::repeat_n(0u8, 413));
        }
        out
    }

    #[test]
    fn mp3_files_are_sounds() {
        assert_eq!(check(&mp3_silence(20)), Ok(()));
    }

    #[test]
    fn wav_files_are_sounds_and_other_bytes_are_not() {
        assert_eq!(check(&wav(&[0, 1000, -1000, 0])), Ok(()));
        assert!(matches!(check(b"not a sound at all"), Err(AudioError::NotASound(_))));
        assert!(matches!(check(&[]), Err(AudioError::NotASound(_))));
    }
}
