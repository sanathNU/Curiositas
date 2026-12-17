//! ULIDs: a 48-bit millisecond timestamp followed by 80 random bits, written
//! as 26 Crockford base32 characters, so IDs sort by creation time.
//! Spec: <https://github.com/ulid/spec>
//!
//! The randomness comes from the caller (WebCrypto in the Worker), which keeps
//! this crate free of platform RNG plumbing and makes IDs reproducible in tests.

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const ULID_LEN: usize = 26;

/// Number of random bytes a ULID needs.
pub const RANDOM_BYTES: usize = 10;

/// Builds a ULID from Unix milliseconds and 10 random bytes.
///
/// Only the low 48 bits of `ms` are used; that covers dates until the year 10889.
pub fn ulid(ms: u64, random: [u8; RANDOM_BYTES]) -> String {
    let time = u128::from(ms & 0xFFFF_FFFF_FFFF);
    let entropy = random
        .iter()
        .fold(0u128, |acc, &byte| (acc << 8) | u128::from(byte));
    let value = (time << 80) | entropy;
    (0..ULID_LEN)
        .map(|i| {
            let shift = 5 * (ULID_LEN - 1 - i);
            char::from(ALPHABET[((value >> shift) & 31) as usize])
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_the_spec_timestamp() {
        // The ulid/javascript test suite encodes 1469918176385 as "01ARYZ6S41".
        let id = ulid(1_469_918_176_385, [0; RANDOM_BYTES]);
        assert_eq!(&id[..10], "01ARYZ6S41");
        assert_eq!(&id[10..], "0000000000000000");
    }

    #[test]
    fn has_fixed_length_and_alphabet() {
        let id = ulid(u64::MAX, [0xFF; RANDOM_BYTES]);
        assert_eq!(id, "7ZZZZZZZZZZZZZZZZZZZZZZZZZ");
        assert_eq!(ulid(0, [0; RANDOM_BYTES]).len(), ULID_LEN);
    }

    #[test]
    fn sorts_by_time() {
        let earlier = ulid(1_797_448_268_023, [0xFF; RANDOM_BYTES]);
        let later = ulid(1_797_448_268_024, [0x00; RANDOM_BYTES]);
        assert!(earlier < later);
    }
}
