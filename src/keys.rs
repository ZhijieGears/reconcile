//! Numbers of orders and invoices, and finding them in texts people and banks wrote.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, DefaultHasher};

/// The same on every run: nothing here depends on chance.
pub(crate) type Map<K, V> = HashMap<K, V, BuildHasherDefault<DefaultHasher>>;

/// A letter of the usual width: `Ａ－１` is written with those of Chinese.
fn narrow(letter: char) -> char {
    match letter {
        '\u{FF01}'..='\u{FF5E}' => char::from_u32(letter as u32 - 0xFEE0).unwrap_or(letter),
        '\u{2010}'..='\u{2015}' => '-',
        _ => letter,
    }
}

/// A letter as it is compared: large, and of the usual width; None if it only separates.
fn plain(letter: char) -> Option<char> {
    let letter = narrow(letter);
    if !letter.is_alphanumeric() {
        return None;
    }
    let mut large = letter.to_uppercase();
    match (large.next(), large.next()) {
        (Some(one), None) => Some(one),
        _ => Some(letter),
    }
}

/// Without the noughts in front, if it is all digits: programs fill them up as they like.
fn short(text: &str) -> &str {
    if text.bytes().all(|b| b.is_ascii_digit()) {
        text.trim_start_matches('0')
    } else {
        text
    }
}

/// A number as it is compared: letters and digits only.
pub(crate) fn key(number: &str) -> String {
    let all: String = number.chars().filter_map(plain).collect();
    short(&all).to_owned()
}

/// Which numbers there are, each with what stands for it.
pub(crate) struct Keys {
    /// By currency and number.
    all: Map<(u32, String), u32>,
    /// How each was written.
    pub written: Vec<String>,
    longest: usize,
}

/// Digits broken by a space are looked for as one number from this length on: shorter ones are two.
const BROKEN: usize = 8;

/// So many pieces a number has at most: `RE-2026/08-0015` has four.
const PIECES: usize = 8;

/// A piece of a text: letters only or digits only.
struct Piece {
    from: usize,
    to: usize,
    /// What stands before it: nothing, something that can be inside a number, a space, something else.
    before: Gap,
    digits: bool,
    /// Two digits right behind a comma.
    cents: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Gap {
    None,
    Inside,
    Space,
    Other,
}

impl Keys {
    pub fn new() -> Self {
        Self {
            all: Map::default(),
            written: Vec::new(),
            longest: 0,
        }
    }

    /// The place of a number that belongs to an entry; None if nothing is left of it.
    pub fn add(&mut self, currency: u32, number: &str) -> Option<u32> {
        let key = key(number);
        if key.is_empty() {
            return None;
        }
        self.longest = self.longest.max(key.len());
        let next = self.written.len() as u32;
        let place = *self.all.entry((currency, key)).or_insert(next);
        if place == next {
            self.written.push(number.trim().to_owned());
        }
        Some(place)
    }

    /// The numbers of others a text names, of so many letters at least.
    pub fn find(&self, currency: u32, text: &str, least: usize, out: &mut Vec<u32>) {
        let (letters, pieces) = cut(text);
        // Where each found one begins and ends, by pieces.
        let mut found: Vec<(usize, usize, u32)> = Vec::new();
        let mut ask = (currency, String::new());
        for (from, first) in pieces.iter().enumerate() {
            // Letters may be stuck to its front, `RE4711`; digits may not.
            if first.before == Gap::None && from > 0 && !first.digits {
                continue;
            }
            let mut spaces = false;
            let mut digits = first.digits;
            for (to, last) in pieces.iter().enumerate().skip(from).take(PIECES) {
                if to > from {
                    match last.before {
                        Gap::Other => break,
                        // `RE 4711` is as good as `RE4711`.
                        Gap::Space => spaces |= last.digits == digits,
                        Gap::None | Gap::Inside => {}
                    }
                }
                digits = last.digits;
                let long = last.to - first.from;
                if long > self.longest + 24 {
                    break;
                }
                // `4711A` is not `4711`.
                if pieces
                    .get(to + 1)
                    .is_some_and(|next| next.before == Gap::None)
                {
                    continue;
                }
                // Nor is the first half of `4711,50`.
                if pieces.get(to + 1).is_some_and(|next| next.cents) {
                    continue;
                }
                let Some(part) = letters.get(first.from..last.to).map(short) else {
                    continue;
                };
                if part.chars().count() < if spaces { least.max(BROKEN) } else { least } {
                    continue;
                }
                ask.1.clear();
                ask.1.push_str(part);
                if let Some(place) = self.all.get(&ask) {
                    found.push((from, to, *place));
                }
            }
        }
        for (from, to, place) in &found {
            // `AB 4711` says nothing of `4711` if there is an `AB4711`.
            let inside =
                |(f, t, _): &(usize, usize, u32)| f <= from && to <= t && (f, t) != (from, to);
            if !found.iter().any(inside) {
                out.push(*place);
            }
        }
    }
}

/// The letters of a text as they are compared, and where its pieces are in them.
fn cut(text: &str) -> (String, Vec<Piece>) {
    let mut letters = String::with_capacity(text.len());
    let mut pieces: Vec<Piece> = Vec::new();
    let mut gap = Gap::Other;
    let mut comma = false;
    for letter in text.chars() {
        let Some(one) = plain(letter) else {
            comma = gap == Gap::None && letter == ',';
            gap = gap.max(match narrow(letter) {
                '-' | '/' | '.' | '_' | '\\' => Gap::Inside,
                _ if letter.is_whitespace() => Gap::Space,
                _ => Gap::Other,
            });
            continue;
        };
        let digits = one.is_ascii_digit();
        let from = letters.len();
        letters.push(one);
        match pieces.last_mut() {
            Some(piece) if gap == Gap::None && piece.digits == digits => piece.to = letters.len(),
            _ => pieces.push(Piece {
                from,
                to: letters.len(),
                before: gap,
                digits,
                cents: comma,
            }),
        }
        gap = Gap::None;
    }
    for piece in &mut pieces {
        piece.cents &= piece.digits && piece.to - piece.from == 2;
    }
    (letters, pieces)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(numbers: &[&str], text: &str) -> Vec<String> {
        let mut keys = Keys::new();
        for number in numbers {
            keys.add(0, number);
        }
        let mut out = Vec::new();
        keys.find(0, text, 4, &mut out);
        out.iter()
            .map(|n| keys.written[*n as usize].clone())
            .collect()
    }

    #[test]
    fn numbers_are_found_however_they_were_written() {
        for text in [
            "RE-2026-0815 vom 1.12.",
            "Rechnung re 2026/0815, danke",
            "RE20260815",
            "KD 77 RE2026 0815",
            "ＲＥ－２０２６－０８１５",
        ] {
            assert_eq!(found(&["RE-2026-0815"], text), ["RE-2026-0815"], "{text}");
        }
        assert_eq!(
            found(&["4711", "4712", "4713"], "4711,4712 4713"),
            ["4711", "4712", "4713"]
        );
        assert_eq!(found(&["0004711"], "Rg4711/12"), ["0004711"]);
        assert_eq!(found(&["4711"], "no 000004711"), ["4711"]);
        assert_eq!(
            found(&["订单2026081"], "付款 订单2026081 谢谢"),
            ["订单2026081"]
        );
    }

    #[test]
    fn parts_of_other_numbers_are_none() {
        for text in ["47110", "14711", "4711A", "47 11", "471", "4,711", "47-12"] {
            assert_eq!(found(&["4711"], text), [""; 0], "{text}");
        }
        assert_eq!(found(&["4711", "AB4711"], "AB 4711"), ["AB4711"]);
        assert_eq!(found(&["4711"], "EUR 4.711,50"), [""; 0]);
        assert_eq!(found(&["47110815"], "4711 0815"), ["47110815"]);
        // Too short to mean anything.
        assert_eq!(found(&["17"], "17 pieces"), [""; 0]);
        assert_eq!(found(&["000", "-"], "000 -"), [""; 0]);
    }
}
