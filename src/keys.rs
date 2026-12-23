//! Numbers of orders and invoices, and finding them in texts people and banks wrote.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, DefaultHasher};

/// The same on every run: nothing here depends on chance.
pub(crate) type Map<K, V> = HashMap<K, V, BuildHasherDefault<DefaultHasher>>;

/// A letter of the usual width: `Ａ－１` is written with those of Chinese.
pub(crate) fn narrow(letter: char) -> char {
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
    all: Map<String, u32>,
    /// How each was written.
    pub written: Vec<String>,
    longest: usize,
}

/// Digits broken by a space are looked for as one number from this length on: shorter ones are two.
const BROKEN: usize = 8;

/// So many pieces a number has at most: `RE-2026/08-0015` has four.
const PIECES: usize = 8;

/// What stands between numbers of which the others are shortened: "and" of several languages, and "number".
const AND: [&str; 16] = [
    "AND", "UND", "U", "ET", "Y", "E", "EN", "I", "OG", "OCH", "JA", "A", "NR", "NO", "和", "及",
];

/// What stands between the first and the last of several.
const TO: [&str; 12] = [
    "BIS", "TO", "THRU", "THROUGH", "À", "AL", "HASTA", "TOT", "DO", "TILL", "至", "到",
];

/// So many numbers may be between the first and the last.
const BETWEEN: u64 = 200;

/// What stands in front of a number that is one of an invoice or an order.
#[rustfmt::skip]
const LABELS: [&str; 62] = [
    "RE", "RG", "RN", "RECH", "RECHN", "RECHNUNG", "RECHNUNGS", "RECHNUNGEN", "BELEG", "AUFTRAG", "AUFTRAGS", "BESTELLUNG", "BESTELL",
    "INV", "INVOICE", "INVOICES", "BILL", "ORDER", "ORDERS", "PO", "SO", "REF", "REFERENCE", "PAYOUT", "RECEIPT",
    "FACTURE", "FACTURES", "FACT", "FAC", "COMMANDE", "FACTURA", "FACTURAS", "FRA", "PEDIDO", "FATTURA", "FATTURE", "FATT", "FT", "ORDINE",
    "FACTUUR", "FACTUREN", "BESTELLING", "FATURA", "NF", "ENCOMENDA", "FAKTURA", "FAKTURY", "FV", "FAKTUR", "FAKTURANR", "ORDRE", "LASKU",
    "SZÁMLA", "СЧЕТ", "СЧЁТ", "发票", "發票", "订单", "訂單", "单号", "請求書", "注文",
];

/// "Number", which may stand between that and the number, or behind it in one word.
const NUMBER: [&str; 14] = [
    "NUMMER", "NUMBER", "NUMERO", "NÚMERO", "NUMÉRO", "NUM", "NR", "NO", "Nº", "N", "ID", "NRO",
    "号", "番号",
];

/// How sure it is that a number a text names is meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum How {
    /// It stands there by itself, and is like no other thing.
    Sure,
    /// Digits that may as well be a day, a post code, or an amount: only if who it is with agrees, too.
    Loose,
    /// Only its last digits are there, behind this other number: only together with that.
    Short(u32),
    /// It goes on with something else, `RE-1001-1`: perhaps another number.
    Longer,
}

/// A piece of a text: letters only or digits only.
struct Piece {
    from: usize,
    to: usize,
    /// What stands before it: nothing, something that can be inside a number, a space, something else.
    before: Gap,
    digits: bool,
    /// Two digits right behind a comma, or right behind a point with nothing behind them.
    cents: bool,
    /// Right behind a point.
    point: bool,
    /// What stands before it is nothing but a line: `1001-1003`.
    line: bool,
    /// The sign of a currency stands before it.
    sign: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Gap {
    None,
    Inside,
    Space,
    Other,
}

/// A number found in a text: its pieces, and which it is.
#[derive(Clone, Copy)]
struct Found {
    from: usize,
    to: usize,
    place: u32,
}

/// A text taken apart.
struct Text {
    /// As they are compared.
    letters: String,
    pieces: Vec<Piece>,
    /// The sign of a currency stands at the end.
    sign: bool,
}

impl Text {
    fn piece(&self, n: usize) -> &str {
        let piece = self.pieces.get(n);
        piece.map_or("", |p| self.letters.get(p.from..p.to).unwrap_or(""))
    }

    fn whole(&self, from: usize, to: usize) -> &str {
        let ends = self.pieces.get(from).zip(self.pieces.get(to));
        ends.map_or("", |(a, b)| self.letters.get(a.from..b.to).unwrap_or(""))
    }

    fn before(&self, n: usize) -> Option<Gap> {
        self.pieces.get(n).map(|p| p.before)
    }

    fn is_digits(&self, n: usize) -> bool {
        self.pieces.get(n).is_some_and(|p| p.digits)
    }

    /// Whether this is an amount: a currency stands before it, or behind it and no amount behind that.
    fn is_money(&self, from: usize, to: usize) -> bool {
        let before = self.pieces.get(from).is_some_and(|p| p.sign)
            || from > 0 && is_currency(self.piece(from - 1));
        let sign = self
            .pieces
            .get(to + 1)
            .map_or(self.sign, |p| p.sign && !p.digits);
        before || sign || is_currency(self.piece(to + 1)) && !self.is_digits(to + 2)
    }

    /// Whether what goes on behind this piece is a day: `RE-1001/03.12.2026`.
    fn is_day_behind(&self, to: usize) -> bool {
        let all = |n: usize| (n..n + 3).all(|n| self.is_digits(n));
        let glued = |n: usize| self.before(n) == Some(Gap::Inside);
        all(to + 1) && glued(to + 2) && glued(to + 3) && is_day(self.whole(to + 1, to + 3))
    }

    /// Whether it goes on with something that belongs to it: `RE-1001-1`, `RE-1001/A`.
    fn goes_on(&self, to: usize) -> bool {
        let next = to + 1;
        if self.before(next) != Some(Gap::Inside) || self.is_day_behind(to) {
            return false;
        }
        let ends = !matches!(self.before(next + 1), Some(Gap::None | Gap::Inside));
        self.is_digits(next) || self.piece(next).chars().count() <= 2 && ends
    }

    /// Whether the word before this piece says that it is the number of an invoice.
    fn is_labelled(&self, from: usize) -> bool {
        let Some(mut at) = from.checked_sub(1) else {
            return false;
        };
        let mut said = self.piece(at);
        if NUMBER.contains(&said) {
            // `Nr. 4711` with nothing before it.
            let Some(before) = at.checked_sub(1).filter(|n| !self.is_digits(*n)) else {
                return true;
            };
            at = before;
            said = self.piece(at);
        }
        let short = NUMBER.iter().find_map(|n| said.strip_suffix(n));
        [Some(said), short].into_iter().flatten().any(|said| {
            LABELS.iter().any(|label| {
                // Where no space stands between words it ends with it.
                said == *label || !label.is_ascii() && said.ends_with(label)
            })
        })
    }
}

/// A currency behind an amount, as people write it.
fn is_currency(word: &str) -> bool {
    const ALL: [&str; 44] = [
        "EUR", "EURO", "EUROS", "USD", "DOLLAR", "DOLLARS", "GBP", "POUND", "POUNDS", "CHF", "FR",
        "FRANKEN", "SEK", "NOK", "DKK", "KR", "PLN", "ZL", "CZK", "KC", "HUF", "FT", "RON", "LEI",
        "BGN", "TRY", "TL", "RUB", "UAH", "CNY", "RMB", "JPY", "KRW", "INR", "RS", "AUD", "CAD",
        "NZD", "SGD", "HKD", "BRL", "MXN", "元", "円",
    ];
    ALL.contains(&word)
}

/// Whether digits can be a day: `20261203`, `03122026`, `261203`, `031226`.
fn is_day(digits: &str) -> bool {
    let two = |n: usize| digits.get(n..n + 2).and_then(|d| d.parse::<u8>().ok());
    let is = |month: Option<u8>, day: Option<u8>| {
        month.is_some_and(|m| (1..=12).contains(&m)) && day.is_some_and(|d| (1..=31).contains(&d))
    };
    let century = |n: usize| matches!(two(n), Some(19 | 20));
    match digits.len() {
        8 => {
            century(0) && is(two(4), two(6))
                || century(4) && (is(two(2), two(0)) || is(two(0), two(2)))
        }
        // The nought in front is not counted.
        7 => is_day(&format!("0{digits}")),
        6 => is(two(2), two(4)) || is(two(2), two(0)) || is(two(0), two(2)),
        _ => false,
    }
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
    pub fn add(&mut self, number: &str) -> Option<u32> {
        let key = key(number);
        if key.is_empty() {
            return None;
        }
        self.longest = self.longest.max(key.len());
        let next = self.written.len() as u32;
        let place = *self.all.entry(key).or_insert(next);
        if place == next {
            self.written.push(number.trim().to_owned());
        }
        Some(place)
    }

    /// The numbers of others a text names, of so many letters at least, and how sure each is.
    pub fn find(&self, text: &str, least: usize, out: &mut Vec<(u32, How)>) {
        let text = cut(text);
        let pieces = &text.pieces;
        let mut found: Vec<Found> = Vec::new();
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
                // `4711A` is not `4711`, nor is the first half of `4711,50`.
                if pieces
                    .get(to + 1)
                    .is_some_and(|next| next.before == Gap::None || next.cents)
                {
                    continue;
                }
                let part = short(text.whole(from, to));
                if part.chars().count() < if spaces { least.max(BROKEN) } else { least } {
                    continue;
                }
                if let Some(place) = self.all.get(part) {
                    let place = *place;
                    found.push(Found { from, to, place });
                }
            }
        }
        if found.is_empty() {
            return;
        }
        // `AB 4711` says nothing of `4711` if there is an `AB4711`.
        let is_inside = |one: &Found| {
            let ends = (one.from, one.to);
            found
                .iter()
                .any(|f| f.from <= one.from && one.to <= f.to && (f.from, f.to) != ends)
        };
        let found: Vec<Found> = found.iter().filter(|f| !is_inside(f)).copied().collect();
        let mut covered = vec![false; pieces.len()];
        for one in &found {
            let of = covered.iter_mut().take(one.to + 1).skip(one.from);
            of.for_each(|c| *c = true);
        }
        let mut last: Option<(Found, How)> = None;
        for one in found {
            let behind =
                self.go_on(&text, &covered, one, out) || covered.get(one.to + 1) == Some(&true);
            let after = one.from > 0 && covered.get(one.from - 1) == Some(&true);
            let mut how = self.how(&text, one, behind, after);
            if let Some((before, was)) = last {
                let between = before.to + 1..one.from;
                let words = between.clone().map(|n| text.piece(n));
                // `4711, 4712 and 4713`: the others are what the first is.
                if how == How::Loose
                    && was == How::Sure
                    && !text.is_money(one.from, one.to)
                    && words.clone().all(|w| AND.contains(&w))
                {
                    how = How::Sure;
                }
                let is_line = between.is_empty()
                    && pieces.get(one.from).is_some_and(|p| p.line)
                    && one.from > 0;
                if is_line || between.len() == 1 && words.clone().all(|w| TO.contains(&w)) {
                    let ends = (
                        text.whole(before.from, before.to),
                        text.whole(one.from, one.to),
                    );
                    self.between(ends.0, ends.1, before.place, out);
                }
            }
            out.push((one.place, how));
            last = Some((one, how));
        }
    }

    /// How sure it is that a found one is meant; `behind` is whether what goes on behind it are the last digits of others, `after` whether one stands right before it.
    fn how(&self, text: &Text, one: Found, behind: bool, after: bool) -> How {
        let Found { from, to, .. } = one;
        if text.goes_on(to) && !behind {
            return How::Longer;
        }
        let digits = (from..=to).all(|n| text.is_digits(n));
        if !digits {
            return How::Sure;
        }
        let is_labelled = text.is_labelled(from);
        // `99-4711`, `AB-4711`.
        let is_glued = from > 0 && matches!(text.before(from), Some(Gap::None | Gap::Inside));
        if is_glued && !after && text.is_digits(from - 1) {
            return How::Longer;
        }
        if text.is_money(from, to) {
            return How::Loose;
        }
        let whole = text.whole(from, to);
        if is_labelled {
            return How::Sure;
        }
        let is_all = from == 0 && to + 1 == text.pieces.len();
        if is_day(whole) || is_glued {
            return How::Loose;
        }
        // Nothing else is written, or it is longer than a post code and a day.
        if is_all || short(whole).len() > 6 {
            How::Sure
        } else {
            How::Loose
        }
    }

    /// `RE-26-1001, 1002 and 1003`, `RE-26-1001 to 1003`: digits behind a number that stand for its last ones. Whether what follows directly is one of them.
    fn go_on(&self, text: &Text, covered: &[bool], one: Found, out: &mut Vec<(u32, How)>) -> bool {
        let whole = text.whole(one.from, one.to);
        let (mut word, mut range, mut directly) = (false, false, false);
        let mut before = whole.to_owned();
        for (n, piece) in text.pieces.iter().enumerate().skip(one.to + 1) {
            let long = piece.to - piece.from;
            if covered.get(n) != Some(&false) || piece.cents {
                break;
            }
            let said = text.piece(n);
            if !piece.digits {
                // One word between them. Any short one will not do: `Tel. 030`, `vom 2026`.
                range = TO.contains(&said);
                if word || !range && !AND.contains(&said) {
                    break;
                }
                word = true;
                continue;
            }
            let next = text.pieces.get(n + 1);
            let glued = next.is_some_and(|p| p.before == Gap::None || p.cents);
            // Two digits are as likely a day; and `450 EUR` is an amount.
            if piece.before == Gap::None
                || glued
                || long < 3
                || long >= whole.len()
                || text.is_money(n, n)
            {
                break;
            }
            let Some((front, tail)) = whole.split_at_checked(whole.len() - long) else {
                break;
            };
            if !tail.bytes().all(|b| b.is_ascii_digit()) {
                break;
            }
            let number = format!("{front}{said}");
            if let Some(place) = self.all.get(short(&number)) {
                out.push((*place, How::Short(one.place)));
                directly |= n == one.to + 1;
            }
            if range || piece.line {
                self.between(&before, &number, one.place, out);
            }
            before = number;
            (word, range) = (false, false);
        }
        directly
    }

    /// Those between the first and the last, as far as there are any.
    fn between(&self, first: &str, last: &str, of: u32, out: &mut Vec<(u32, How)>) {
        let digits = |t: &str| {
            t.bytes()
                .rev()
                .take_while(u8::is_ascii_digit)
                .count()
                .min(18)
        };
        let long = digits(first);
        if first.len() != last.len() || long == 0 || digits(last) != long {
            return;
        }
        let (Some((front, from)), Some((other, to))) = (
            first.split_at_checked(first.len() - long),
            last.split_at_checked(last.len() - long),
        ) else {
            return;
        };
        let (Ok(from), Ok(to)) = (from.parse::<u64>(), to.parse::<u64>()) else {
            return;
        };
        if front != other || to <= from || to - from > BETWEEN {
            return;
        }
        for n in from + 1..to {
            let number = format!("{front}{n:0long$}");
            if let Some(place) = self.all.get(short(&number)) {
                out.push((*place, How::Short(of)));
            }
        }
    }
}

/// Whether a text names another number that looks like this one: the same letters, as many digits, `RE-2025-0815` for `RE-2026-0815`.
pub(crate) fn names_another(number: &str, text: &str) -> bool {
    let wanted = key(number);
    if !wanted.bytes().any(|b| b.is_ascii_digit()) {
        return false;
    }
    let like = |part: &str| {
        let part = short(part);
        let alike = |(a, b): (char, char)| a == b || a.is_ascii_digit() && b.is_ascii_digit();
        part != wanted
            && part.chars().count() == wanted.chars().count()
            && part.chars().zip(wanted.chars()).all(alike)
    };
    let Text {
        letters, pieces, ..
    } = cut(text);
    pieces.iter().enumerate().any(|(from, first)| {
        let glued = first.before == Gap::None && from > 0 && !first.digits;
        let more = pieces.iter().enumerate().skip(from + 1);
        // As long as nothing stands between that ends a number.
        let ends = more.take_while(|(_, p)| p.before != Gap::Other);
        !glued
            && [(from, first)]
                .into_iter()
                .chain(ends.take(PIECES - 1))
                .filter(|(to, _)| {
                    !pieces
                        .get(to + 1)
                        .is_some_and(|next| next.before == Gap::None || next.cents)
                })
                .any(|(_, last)| letters.get(first.from..last.to).is_some_and(like))
    })
}

/// The letters of a text as they are compared, and where its pieces are in them.
fn cut(text: &str) -> Text {
    let mut letters = String::with_capacity(text.len());
    let mut pieces: Vec<Piece> = Vec::new();
    let mut gap = Gap::Other;
    let (mut comma, mut point, mut line, mut other, mut sign) = (false, false, false, false, false);
    for letter in text.chars() {
        let Some(one) = plain(letter) else {
            let (is_first, narrow) = (gap == Gap::None, narrow(letter));
            comma = is_first && narrow == ',';
            point = is_first && narrow == '.';
            line |= narrow == '-';
            other |= narrow != '-' && !letter.is_whitespace();
            sign |= "€$£¥₹₩₽₺".contains(letter);
            gap = gap.max(match narrow {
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
            _ => {
                // A point before two digits that go on is that of a day.
                if gap <= Gap::Inside
                    && let Some(last) = pieces.last_mut()
                {
                    last.cents &= !last.point;
                }
                pieces.push(Piece {
                    from,
                    to: letters.len(),
                    before: gap,
                    digits,
                    cents: comma || point,
                    point,
                    line: line && !other,
                    sign,
                });
                sign = false;
            }
        }
        gap = Gap::None;
        (line, other) = (false, false);
    }
    for n in 0..pieces.len() {
        // The first two digits behind `RE-` are no cents, nor those of `3.12`.
        let long = |p: &Piece| p.to - p.from;
        let before = n.checked_sub(1).and_then(|n| pieces.get(n));
        let is_amount = before.is_some_and(|p| p.digits);
        if let Some(piece) = pieces.get_mut(n) {
            piece.cents &= is_amount && piece.digits && long(piece) == 2;
        }
    }
    Text {
        letters,
        pieces,
        sign,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(numbers: &[&str], text: &str) -> Vec<(String, How)> {
        let mut keys = Keys::new();
        for number in numbers {
            keys.add(number);
        }
        let mut out = Vec::new();
        keys.find(text, 4, &mut out);
        out.sort_unstable();
        out.iter()
            .map(|(n, how)| (keys.written[*n as usize].clone(), *how))
            .collect()
    }

    fn found(numbers: &[&str], text: &str) -> Vec<String> {
        told(numbers, text).into_iter().map(|(n, _)| n).collect()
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
    fn numbers_may_go_on_with_their_last_digits() {
        let all = [
            "RE-26-1001",
            "RE-26-1002",
            "RE-26-1003",
            "RE-26-2026",
            "RE-26-1012",
        ];
        for text in [
            "RE-26-1001, 1002 und 1003",
            "RE-26-1001/1002/1003",
            "RE 26 1001 + 002 + 003",
            "RE261001 & 1002, RE-26-1003",
        ] {
            assert_eq!(found(&all, text), all[..3], "{text}");
        }
        for text in [
            "RE-26-1001 vom 01.12.2026",
            "RE-26-1001 EUR 1002,00",
            "RE-26-1001 Tel. 1002",
            "RE-26-1001 1002A",
            "RE-26-1001 of customer 1002",
            "RE-26-1001 12",
        ] {
            assert_eq!(found(&all, text), all[..1], "{text}");
        }
    }

    #[test]
    fn another_number_of_the_same_kind() {
        for text in ["Rechnung RE-2025-0815", "RE 2026 0816 danke", "re20260001"] {
            assert!(names_another("RE-2026-0815", text), "{text}");
        }
        for text in [
            "RE-2026-0815",
            "AB-2025-0815",
            "RE-2025-815",
            "RE-2025-08156",
            "thanks",
            "2025 0815",
        ] {
            assert!(!names_another("RE-2026-0815", text), "{text}");
        }
        assert!(names_another("4711", "paid 4712") && !names_another("4711", "4.712,00 and 47120"));
        assert!(!names_another("RENT", "RATE"));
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

    /// Digits can be anything.
    #[test]
    fn how_sure_a_number_is() {
        let how = |number: &str, text: &str| {
            let all = told(&[number], text);
            all.first().map(|(_, how)| *how)
        };
        for (number, text, wanted) in [
            // An address, a day, an amount.
            ("10115", "Musterweg 1, 10115 Berlin", How::Loose),
            ("20261203", "Zahlung vom 2026-12-03", How::Loose),
            ("20261203", "20261203", How::Loose),
            ("03122026", "paid 03.12.2026", How::Loose),
            ("261203", "261203", How::Loose),
            ("4711", "Zahlung 4711 EUR", How::Loose),
            ("4711", "Zahlung €4711", How::Loose),
            ("10115", "Kd.Nr. 10115", How::Loose),
            // Said to be one, or nothing else it could be.
            ("10115", "Rechnung 10115", How::Sure),
            ("10115", "Rechnungs-Nr.: 10115", How::Sure),
            ("10115", "Invoice no. 10115 EUR 50,00", How::Sure),
            ("10115", "RG10115", How::Sure),
            ("10115", "发票号10115", How::Sure),
            ("10115", "Nr 10115", How::Sure),
            ("10115", "10115", How::Sure),
            ("20261203", "Rechnung 20261203", How::Sure),
            ("2026100123", "danke 2026100123", How::Sure),
            ("RE-2026-1001", "Musterweg RE-2026-1001 EUR", How::Sure),
            // Perhaps another one.
            ("RE-2026-1001", "RE-2026-1001-1", How::Longer),
            ("RE-2026-1001", "RE-2026-1001/A", How::Longer),
            ("4711", "Rg4711/12", How::Longer),
            ("4711", "Rechnung 99-4711", How::Longer),
            ("RE-2026-1001", "RE-2026-1001/03.12.2026", How::Sure),
            ("RE-2026-1001", "RE-2026-1001-Muster", How::Sure),
            ("20261001", "AB-2026-1001", How::Loose),
        ] {
            assert_eq!(how(number, text), Some(wanted), "{number} in {text}");
        }
        let all = ["4711", "4712", "4713"];
        for text in ["Rechnung 4711, 4712 und 4713", "INV 4711/4712/4713"] {
            assert!(told(&all, text).iter().all(|t| t.1 == How::Sure), "{text}");
        }
    }

    #[test]
    fn amounts_behind_a_number_are_none() {
        let all = ["RE-2026-1001", "RE-2026-1002", "RE-2026-1450"];
        for text in [
            "RE-2026-1001, 450 EUR Anzahlung",
            "RE-2026-1001 / 450 Euro",
            "RE-2026-1001, 450€",
            "RE-2026-1001, 450 € danke",
            "RE-2026-1001, 1002.00 EUR",
            "RE-2026-1001 1002.00",
            "RE-2026-1001 1002,00",
        ] {
            assert_eq!(told(&all, text), [(all[0].to_owned(), How::Sure)], "{text}");
        }
        // Whatever cannot be told goes with the one before it only.
        let short = |text: &str| told(&all, text)[1].clone();
        assert_eq!(
            short("RE-2026-1001/450"),
            (all[2].to_owned(), How::Short(0))
        );
        assert_eq!(short("RE-2026-1001, 1002 EUR 300,00").1, How::Short(0));
    }

    #[test]
    fn from_one_to_another() {
        let all = ["RE-26-1001", "RE-26-1002", "RE-26-1003", "RE-26-1004"];
        for text in [
            "RE-26-1001 bis 1003",
            "RE-26-1001-1003",
            "RE-26-1001 - 1003",
            "RE-26-1001 to RE-26-1003",
            "RE-26-1001 - RE-26-1003",
            "RE-26-1001-RE-26-1003",
            "RE-26-1001 hasta 003",
        ] {
            assert_eq!(found(&all, text), all[..3], "{text}");
            assert_eq!(told(&all, text)[1].1, How::Short(0), "{text}");
        }
        for text in ["RE-26-1001, RE-26-1003", "RE-26-1001 1003"] {
            assert_eq!(found(&all, text), [all[0], all[2]], "{text}");
        }
        // Not that many.
        assert_eq!(
            found(&["4711", "5000", "9711"], "4711 bis 9711"),
            ["4711", "9711"]
        );
    }
}
