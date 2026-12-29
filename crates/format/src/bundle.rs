//! A stack bundled into an executable: `stack-cli build --target windows` appends a `.stack`
//! file's bytes to a copy of the player, then the length and a magic marker, and the player reads
//! them back from its own file at start-up. Nothing is unpacked to run.
//!
//! Layout: `[player bytes][stack bytes][stack length: u64 little-endian][MAGIC]`.

/// Marks the end of a bundled executable.
pub const MAGIC: &[u8; 8] = b"HSSTACK1";

/// `player` with `stack` appended.
pub fn append(player: &[u8], stack: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(player.len() + stack.len() + 16);
    out.extend_from_slice(player);
    out.extend_from_slice(stack);
    out.extend_from_slice(&(stack.len() as u64).to_le_bytes());
    out.extend_from_slice(MAGIC);
    out
}

/// The stack bytes bundled at the end of `exe`, if there are any.
pub fn embedded(exe: &[u8]) -> Option<&[u8]> {
    let body = exe.strip_suffix(MAGIC.as_slice())?;
    let len_at = body.len().checked_sub(8)?;
    let len = u64::from_le_bytes(body.get(len_at..)?.try_into().ok()?);
    let len = usize::try_from(len).ok()?;
    let start = len_at.checked_sub(len)?;
    body.get(start..len_at)
}

/// Which build a running app's kept data came from: FNV-1a, 64-bit, over the bundled stack's bytes
/// (stable across Rust versions, unlike `DefaultHasher`). The player and the web page compare it
/// with what they kept to notice a new version.
pub fn build_id(stack: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in stack {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// `exe` without a bundled stack (what to append to when rebundling a bundled player).
pub fn player_part(exe: &[u8]) -> &[u8] {
    match embedded(exe) {
        Some(stack) => &exe[..exe.len() - stack.len() - 16],
        None => exe,
    }
}

#[cfg(test)]
mod tests {
    use super::{append, embedded, player_part};

    #[test]
    fn round_trip_and_odd_inputs() {
        let exe = append(b"MZ player", b"PK stack");
        assert_eq!(embedded(&exe), Some(&b"PK stack"[..]));
        assert_eq!(player_part(&exe), b"MZ player");
        assert_eq!(embedded(b"MZ player"), None);
        assert_eq!(player_part(b"MZ player"), b"MZ player");
        // A marker with a length longer than the file is not a bundle.
        let mut liar = b"xx".to_vec();
        liar.extend_from_slice(&999u64.to_le_bytes());
        liar.extend_from_slice(super::MAGIC);
        assert_eq!(embedded(&liar), None);
        assert_eq!(embedded(b""), None);
        // Rebundling replaces the stack.
        let again = append(player_part(&exe), b"new");
        assert_eq!(embedded(&again), Some(&b"new"[..]));
    }

    #[test]
    fn a_build_id_never_changes_for_the_same_bytes() {
        // FNV-1a's published values: data kept by an older player is still recognised.
        assert_eq!(super::build_id(b""), "cbf29ce484222325");
        assert_eq!(super::build_id(b"a"), "af63dc4c8601ec8c");
    }
}
