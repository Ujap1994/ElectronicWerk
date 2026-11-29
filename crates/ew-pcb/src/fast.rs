//! A fast hasher for maps and sets of keys the program makes itself (item
//! references, finding keys): the standard hasher is built against attacks
//! these maps do not face, and it took most of the time of the online check.

use std::collections::HashSet;

/// A fast hasher for item keys (the standard hasher is built against
/// attacks this map does not face; it took most of the time here).
#[derive(Default, Clone, Copy)]
pub(crate) struct FastHash(u64);

impl std::hash::Hasher for FastHash {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut word = [0_u8; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            self.write_u64(u64::from_le_bytes(word));
        }
    }

    fn write_u64(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }

    fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }

    fn write_u32(&mut self, value: u32) {
        self.write_u64(u64::from(value));
    }

    fn write_u128(&mut self, value: u128) {
        self.write_u64(value as u64);
        self.write_u64((value >> 64) as u64);
    }
}

/// A set with the fast hasher.
pub(crate) type FastSet<K> = HashSet<K, std::hash::BuildHasherDefault<FastHash>>;
