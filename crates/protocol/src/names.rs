//! Validation and generation of the short identifiers players see or type.

use rand::Rng;

/// Alphabet of join codes and link codes: no `0/O`, `1/I/L` look-alikes, so a
/// code read aloud or typed with a controller cannot be mistyped that way.
pub const CODE_ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";

/// Length of a room join code (`K7QM3X`). 31^6 ≈ 887 million combinations; the
/// server rate-limits guesses, so brute force is not practical.
pub const ROOM_CODE_LEN: usize = 6;

/// Length of an account link code (adding a second device).
pub const LINK_CODE_LEN: usize = 8;

/// Length of a friend code. Unlike a join code it lives until its owner rotates
/// it, so it is long enough that guessing one is not worth trying.
pub const FRIEND_CODE_LEN: usize = 12;

/// A fresh random code of `len` characters from [`CODE_ALPHABET`].
pub fn generate_code(len: usize) -> String {
    let mut rng = rand::rng();
    (0..len).map(|_| CODE_ALPHABET[rng.random_range(0..CODE_ALPHABET.len())] as char).collect()
}

/// Normalise what a player typed: upper case, spaces and dashes dropped.
pub fn normalize_code(input: &str) -> String {
    input.chars().filter(|c| !c.is_whitespace() && *c != '-').map(|c| c.to_ascii_uppercase()).collect()
}

/// Whether `code` (already normalised) could be a code of `len` characters.
pub fn is_code(code: &str, len: usize) -> bool {
    code.len() == len && code.bytes().all(|b| CODE_ALPHABET.contains(&b))
}

/// Controller codes: every code above can also be entered with eight buttons
/// of a game controller — the D-pad's four directions and the four face
/// buttons — as a fixed-length sequence of button presses. It is the same
/// code in another notation (the code as a base-31 number, written in base 8,
/// most significant press first), so nothing new is stored or sent: a client
/// turns the presses back into the letters and uses those.
///
/// Symbols: 0 ↑, 1 →, 2 ↓, 3 ←, 4 A, 5 B, 6 X, 7 Y (Xbox / Steam Deck labels;
/// A is the bottom face button, B the right, X the left, Y the top).
pub const PAD_SYMBOLS: [char; 8] = ['↑', '→', '↓', '←', 'A', 'B', 'X', 'Y'];

/// Number of button presses for a code of `code_len` characters: the smallest
/// n with 8^n ≥ 31^code_len (room 6 → 10, link 8 → 14, friend 12 → 20).
pub fn pad_len(code_len: usize) -> usize {
    let bits = code_len as f64 * (CODE_ALPHABET.len() as f64).log2();
    (bits / 3.0).ceil() as usize
}

/// The button presses (symbols 0–7) of a normalised code; `None` when it is
/// not a code (wrong characters, or longer than 12).
pub fn to_pad(code: &str) -> Option<Vec<u8>> {
    if code.is_empty() || code.len() > 12 {
        return None;
    }
    let mut n: u64 = 0;
    for b in code.bytes() {
        let d = CODE_ALPHABET.iter().position(|c| *c == b)? as u64;
        n = n * CODE_ALPHABET.len() as u64 + d;
    }
    let len = pad_len(code.len());
    let mut out = vec![0u8; len];
    for i in (0..len).rev() {
        out[i] = (n % 8) as u8;
        n /= 8;
    }
    Some(out)
}

/// The code of `code_len` characters that the presses `pad` stand for;
/// `None` when the count is wrong, a symbol is out of range, or the
/// sequence is past the last code (only possible for mistyped presses).
pub fn from_pad(pad: &[u8], code_len: usize) -> Option<String> {
    if code_len == 0 || code_len > 12 || pad.len() != pad_len(code_len) || pad.iter().any(|s| *s > 7) {
        return None;
    }
    let base = CODE_ALPHABET.len() as u64;
    let mut n: u128 = 0;
    for s in pad {
        n = n * 8 + *s as u128;
    }
    if n >= (base as u128).pow(code_len as u32) {
        return None;
    }
    let mut n = n as u64;
    let mut out = vec![0u8; code_len];
    for i in (0..code_len).rev() {
        out[i] = CODE_ALPHABET[(n % base) as usize];
        n /= base;
    }
    String::from_utf8(out).ok()
}

/// The presses as text, in groups of five: `↑ A → X B  ↓ Y Y ← A`.
pub fn pad_text(pad: &[u8]) -> String {
    let mut s = String::new();
    for (i, p) in pad.iter().enumerate() {
        if i > 0 {
            s.push_str(if i % 5 == 0 { "   " } else { " " });
        }
        s.push(PAD_SYMBOLS[*p as usize & 7]);
    }
    s
}

/// [`pad_text`] of a code, or an empty string when it is not one.
pub fn pad_text_of(code: &str) -> String {
    to_pad(code).map(|p| pad_text(&p)).unwrap_or_default()
}

/// Usernames: 3–16 ASCII letters, digits, `_` or `-`, starting with a letter or
/// digit. ASCII only, so no two names can look alike through Unicode
/// confusables; uniqueness is case-insensitive (enforced by the server).
pub fn valid_username(name: &str) -> bool {
    let b = name.as_bytes();
    (3..=16).contains(&b.len()) && b[0].is_ascii_alphanumeric() && b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'-')
}

/// Mod names: 1–48 characters of `a-z 0-9 _ -`, starting with a letter or digit.
pub fn valid_mod_name(name: &str) -> bool {
    let b = name.as_bytes();
    (1..=48).contains(&b.len())
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_' || *c == b'-')
}

/// Game ids: 2–40 characters of `a-z 0-9 -`, starting with a letter or digit.
pub fn valid_game_id(id: &str) -> bool {
    let b = id.as_bytes();
    (2..=40).contains(&b.len())
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

/// Short identifiers chosen by game authors (queue ids, board ids, categories,
/// presets, metadata keys): 1–32 characters of `a-z 0-9 _ - .`.
pub fn valid_slug(id: &str) -> bool {
    let b = id.as_bytes();
    (1..=32).contains(&b.len()) && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'_' | b'-' | b'.'))
}

/// The key of a board in a `per_key` leaderboard family (`moves.<key>`):
/// 1–48 characters of `a-z 0-9 _ - .`.
pub fn valid_board_key(key: &str) -> bool {
    let b = key.as_bytes();
    (1..=48).contains(&b.len()) && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'_' | b'-' | b'.'))
}

/// Language tags in room audiences: ISO 639-1 two-letter codes (`en`, `de`).
pub fn valid_language(tag: &str) -> bool {
    tag.len() == 2 && tag.bytes().all(|c| c.is_ascii_lowercase())
}

/// BCP 47 language tags in descriptors, in their usual spelling (`en`, `zh-Hans`,
/// `pt-BR`, `es-419`): a lower-case language, then a title-case script, an
/// upper-case or numeric region, and variants. The spelling is
/// checked so that `zh-hans` cannot quietly miss the required `zh-Hans`.
pub fn valid_language_tag(tag: &str) -> bool {
    let mut parts = tag.split('-');
    let lang = parts.next().unwrap_or("");
    if !(2..=3).contains(&lang.len()) || !lang.bytes().all(|c| c.is_ascii_lowercase()) || tag.len() > 35 {
        return false;
    }
    parts.all(|p| {
        let b = p.as_bytes();
        match b.len() {
            2 => b.iter().all(u8::is_ascii_uppercase),
            3 => b.iter().all(u8::is_ascii_digit),
            // A script, or a variant such as the 1996 spelling.
            4 => (b[0].is_ascii_uppercase() && b[1..].iter().all(u8::is_ascii_lowercase)) || b.iter().all(u8::is_ascii_digit),
            5..=8 => b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()),
            _ => false,
        }
    })
}

/// Names nobody may register: they would impersonate the service or its staff.
pub const RESERVED_USERNAMES: &[&str] = &[
    "admin",
    "administrator",
    "moderator",
    "mod",
    "root",
    "system",
    "server",
    "warpzone",
    "support",
    "staff",
    "official",
    "warpzone",
    "host",
    "guest",
    "anonymous",
    "null",
    "nobody",
];

/// Whether `name` is reserved (case-insensitive).
pub fn reserved_username(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    RESERVED_USERNAMES.contains(&lower.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes() {
        let c = generate_code(ROOM_CODE_LEN);
        assert!(is_code(&c, ROOM_CODE_LEN));
        assert_eq!(normalize_code(" k7q-m3x "), "K7QM3X");
        assert!(!is_code("K7QM3O", 6), "O is not in the alphabet");
    }

    #[test]
    fn pad_codes() {
        assert_eq!((pad_len(ROOM_CODE_LEN), pad_len(LINK_CODE_LEN), pad_len(FRIEND_CODE_LEN)), (10, 14, 20));
        for len in [ROOM_CODE_LEN, LINK_CODE_LEN, FRIEND_CODE_LEN] {
            for _ in 0..200 {
                let c = generate_code(len);
                let p = to_pad(&c).unwrap();
                assert_eq!(p.len(), pad_len(len));
                assert_eq!(from_pad(&p, len).as_deref(), Some(c.as_str()));
            }
            let first = "A".repeat(len);
            assert!(to_pad(&first).unwrap().iter().all(|s| *s == 0));
            let last = "9".repeat(len);
            assert_eq!(from_pad(&to_pad(&last).unwrap(), len), Some(last));
            // Past the last code: all Y.
            assert_eq!(from_pad(&vec![7; pad_len(len)], len), None);
        }
        assert_eq!(from_pad(&[0; 9], ROOM_CODE_LEN), None);
        assert_eq!(to_pad("K7QM3O"), None);
        // Java (android/…/PadCode.java) gives the same for this one.
        assert_eq!(pad_text_of("K7QM3X"), "↓ ↑ Y ← ↑   A ↑ A → A");
    }

    #[test]
    fn usernames() {
        assert!(valid_username("Jan_99"));
        assert!(!valid_username("ab"));
        assert!(!valid_username("_lead"));
        assert!(!valid_username("Jän"));
        assert!(reserved_username("Admin"));
    }

    #[test]
    fn ids() {
        assert!(valid_mod_name("cave-tiles"));
        assert!(!valid_mod_name("Cave"));
        assert!(valid_game_id("a-long-game-port"));
        assert!(valid_slug("any-1.1"));
        assert!(valid_language("de"));
        assert!(!valid_language("deu"));
    }

    #[test]
    fn language_tags() {
        for t in ["en", "de", "zh-Hans", "zh-Hant", "pt-BR", "es-419", "sr-Latn-RS", "de-1996"] {
            assert!(valid_language_tag(t), "{t}");
        }
        for t in ["", "e", "EN", "english", "zh-hans", "zh_Hans", "pt-br", "en-", "en-x"] {
            assert!(!valid_language_tag(t), "{t}");
        }
    }
}
