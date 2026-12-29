//! Sound when the host is built without the `audio` feature: the same interface, always silent.

/// Why a sound did not play.
#[derive(Debug, PartialEq)]
pub enum AudioError {
    /// This build has no sound.
    NoOutput,
    /// Never made here; the real module reports undecodable bytes with it.
    NotASound(String),
}

/// No sound output.
#[derive(Default)]
pub struct Audio;

/// Without decoders every sound is accepted, then not played.
pub fn check(_: &[u8]) -> Result<(), AudioError> {
    Ok(())
}

impl Audio {
    pub fn play(&mut self, _: &[u8]) -> Result<(), AudioError> {
        Err(AudioError::NoOutput)
    }

    pub fn beep(&mut self) -> Result<(), AudioError> {
        Err(AudioError::NoOutput)
    }

    pub fn stop(&mut self) {}
}
