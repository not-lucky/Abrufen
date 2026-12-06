//! Deterministic Anki GUID, numeric ID, and `csum` derivation.

use sha1::{Digest, Sha1};

const BASE91_TABLE: &[u8; 91] =
    b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789!#$%&()*+,-./:;<=>?@[]^_`{|}~";

const MIN_ANKI_ID: i64 = 1_000_000_000;

/// Derives a deterministic compact base91 Anki Note GUID from a canonical key.
#[must_use]
pub fn note_guid(canonical_key: &str) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"abrufen:v1:note:");
    hasher.update(canonical_key.as_bytes());
    let hash = hasher.finalize();

    let mut num = u64::from_be_bytes(hash.as_bytes()[..8].try_into().expect("8 bytes"));
    let mut buf = Vec::with_capacity(11);
    while num > 0 {
        let rem = usize::try_from(num % 91).expect("mod 91 fits usize");
        buf.push(BASE91_TABLE[rem]);
        num /= 91;
    }
    if buf.is_empty() {
        buf.push(BASE91_TABLE[0]);
    }
    buf.reverse();
    String::from_utf8(buf).expect("ascii base91")
}

/// Derives a deterministic positive 63-bit Anki integer ID in `[1_000_000_000, i64::MAX]`.
#[must_use]
pub fn deterministic_id(domain: &str, key: &str) -> i64 {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"abrufen:v1:");
    hasher.update(domain.as_bytes());
    hasher.update(b":");
    hasher.update(key.as_bytes());
    hash_to_anki_id(&hasher.finalize())
}

fn hash_to_anki_id(hash: &blake3::Hash) -> i64 {
    let raw = u64::from_be_bytes(hash.as_bytes()[..8].try_into().expect("8 bytes"));
    let masked = i64::try_from(raw & 0x7FFF_FFFF_FFFF_FFFF).expect("masked fits i64");
    if masked < MIN_ANKI_ID {
        masked + MIN_ANKI_ID
    } else {
        masked
    }
}

/// Derives a deterministic Anki Deck ID from a full `::`-delimited deck name.
#[must_use]
pub fn deck_id(full_deck_name: &str) -> i64 {
    deterministic_id("deck", full_deck_name)
}

/// Derives a deterministic Anki Note Type (Model) ID from its canonical name.
#[must_use]
pub fn model_id(model_name: &str) -> i64 {
    deterministic_id("model", model_name)
}

/// Derives a deterministic Anki Note ID from its canonical key.
#[must_use]
pub fn note_id(canonical_key: &str) -> i64 {
    deterministic_id("nid", canonical_key)
}

/// Derives a deterministic Anki Card ID from its canonical key and template ordinal.
#[must_use]
pub fn card_id(canonical_key: &str, ord: u32) -> i64 {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"abrufen:v1:cid:");
    hasher.update(canonical_key.as_bytes());
    hasher.update(b":");
    let mut ord_buf = [0u8; 10];
    let ord_str = format_u32(ord, &mut ord_buf);
    hasher.update(ord_str.as_bytes());
    hash_to_anki_id(&hasher.finalize())
}

fn format_u32(mut n: u32, buf: &mut [u8; 10]) -> &str {
    if n == 0 {
        buf[9] = b'0';
        return std::str::from_utf8(&buf[9..]).expect("ascii digit");
    }
    let mut pos = 10;
    while n > 0 {
        pos -= 1;
        buf[pos] = b'0' + u8::try_from(n % 10).expect("digit");
        n /= 10;
    }
    std::str::from_utf8(&buf[pos..]).expect("ascii digits")
}

/// Computes Anki's `notes.csum` (first 8 hex chars of SHA-1 of Field 0 parsed as `u32`).
#[must_use]
pub fn field_csum(sort_field: &str) -> i64 {
    let mut hasher = Sha1::new();
    hasher.update(sort_field.as_bytes());
    let digest = hasher.finalize();
    let prefix = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]);
    i64::from(prefix)
}
