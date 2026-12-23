//! What banks say was paid.

mod bai2;
mod camt;
mod cfonb;
mod coda;
mod columns;
mod fixed;
mod mt940;
mod norma43;
mod ofx;
mod qif;
mod table;

use jiff::civil::Date;

use crate::entry::Entry;
use crate::error::{Error, Limit};

pub use columns::{Proposal, columns};
pub use qif::{Days, qif};
pub use table::{Amount, Columns, table};

/// What a bank says about an account and some days. Amounts are in the smallest unit of the currency; what goes out is below nought.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Statement {
    /// The account, as the bank writes it: an IBAN, or bank and account number.
    pub account: String,
    /// Its currency.
    pub currency: String,
    /// The number of the statement.
    pub number: String,
    /// The first day it is about, or that of the opening balance.
    pub from: Option<Date>,
    /// The last day.
    pub to: Option<Date>,
    /// How much there was before.
    pub opening: Option<i64>,
    /// How much there is after.
    pub closing: Option<i64>,
    /// What was booked, in the order of the bank.
    pub lines: Vec<Line>,
    /// Whether it is as many lines, or records, and as much money as the bank counted. None if it does not say.
    pub sums: Option<bool>,
    /// What the bank says that belongs to no line.
    pub notes: Vec<String>,
}

/// A line of a statement.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Line {
    /// Above nought if it came in, below if it went out.
    pub amount: i64,
    /// The currency.
    pub currency: String,
    /// The day it was booked.
    pub booked: Option<Date>,
    /// The day it counts from.
    pub valued: Option<Date>,
    /// Not booked yet: may still change or go away.
    pub pending: bool,
    /// Takes back an earlier one.
    pub reversal: bool,
    /// Numbers of the payment that stand in places of their own: of the payer, of the invoice, of the bank.
    pub numbers: Vec<String>,
    /// What was written to it.
    pub texts: Vec<String>,
    /// The name on the other side.
    pub name: String,
    /// The account on the other side.
    pub party: String,
    /// What sort of booking it is, as the bank calls it.
    pub sort: String,
    /// Why it was returned or refused, as the bank calls it: `AC04`.
    pub reason: String,
    /// The amount in another currency before it was changed into this one, and that currency.
    pub original: Option<(i64, String)>,
    /// The payments a line is made of, if it is several, and the bank says how much each is. They add up to the line.
    pub parts: Vec<Line>,
}

impl Statement {
    /// Whether what there was and all that is booked make what there is, and the bank counted as much ([`Statement::sums`]): if not, lines are missing. None if the bank says neither.
    pub fn adds_up(&self) -> Option<bool> {
        let booked = self.lines.iter().filter(|l| !l.pending);
        let all = booked.map(|l| i128::from(l.amount)).sum::<i128>();
        let balances = self.opening.zip(self.closing);
        let is_whole = balances.map(|(from, to)| i128::from(from) + all == i128::from(to));
        match (is_whole, self.sums) {
            (Some(one), Some(two)) => Some(one && two),
            (one, two) => one.or(two),
        }
    }

    fn note(&mut self, note: &str) {
        let note = note.trim();
        if !note.is_empty() {
            self.notes.push(note.to_owned());
        }
    }

    /// Every payment by itself: lines that are made of several are replaced by these. For [`crate::reconcile`].
    pub fn payments(&self) -> Vec<&Line> {
        let mut out = Vec::with_capacity(self.lines.len());
        for line in &self.lines {
            if line.parts.is_empty() {
                out.push(line);
            } else {
                out.extend(&line.parts);
            }
        }
        out
    }
}

impl Line {
    /// As it can be put together with other lists. Without any day it is that of the caller.
    pub fn entry(&self, day: Date) -> Entry {
        let parties = [&self.party, &self.name];
        Entry {
            amount: self.amount,
            currency: self.currency.clone(),
            date: self.booked.or(self.valued).unwrap_or(day),
            numbers: self.numbers.clone(),
            texts: self.texts.clone(),
            parties: parties
                .into_iter()
                .filter(|p| !p.is_empty())
                .cloned()
                .collect(),
            also: self.original.iter().cloned().collect(),
            back: self.reversal,
            ..Entry::default()
        }
    }

    /// Puts a number to it that says something.
    fn number(&mut self, number: &str) {
        let number = number.trim();
        let none = ["", "NOTPROVIDED", "NOT PROVIDED", "NONREF", "NONE", "N/A"];
        if !none.iter().any(|n| number.eq_ignore_ascii_case(n))
            && !self.numbers.iter().any(|n| n == number)
        {
            self.numbers.push(number.to_owned());
        }
    }

    /// A text from places of fixed width: without the blanks that fill them.
    fn words(&mut self, text: &str) {
        let words: Vec<&str> = text.split_whitespace().collect();
        self.text(&words.join(" "));
    }

    /// What it was in another currency, going the same way.
    fn original(&mut self, amount: i64, currency: &str) {
        if amount != 0 && currency != self.currency {
            self.original = Some((amount.abs() * self.amount.signum(), currency.to_owned()));
        }
    }

    fn text(&mut self, text: &str) {
        let text = text.trim();
        if !text.is_empty() && !self.texts.iter().any(|t| t == text) {
            self.texts.push(text.to_owned());
        }
    }
}

/// One more line, if there may be so many.
fn count_line(count: &mut usize, most: usize) -> Result<(), Error> {
    *count += 1;
    if *count > most {
        return Err(Error::TooLarge(Limit::Entries));
    }
    Ok(())
}

/// Reads the statements in a file: camt.052, camt.053 and camt.054 of any version, MT940 and MT942, OFX and QFX, BAI2, CODA, CFONB 120 and Norma 43; what it is it sees by itself. `lines` is how many there may be in all, each payment of a collective booking counted.
pub fn statements(file: &[u8], lines: usize) -> Result<Vec<Statement>, Error> {
    if let Some(wide) = Wide::of(file) {
        return wide.read(|text| statements(text.as_bytes(), lines));
    }
    let begin = file.strip_prefix(MARK).unwrap_or(file).trim_ascii_start();
    let head = begin.get(..2000).unwrap_or(begin);
    let has = |what: &[u8]| head.windows(what.len()).any(|w| w == what);
    // The others begin with a record that always looks alike: `9` for a digit, `A` for a letter.
    let is_like = |form: &[u8]| {
        let fits = |(byte, form): (&u8, &u8)| match form {
            b'9' => byte.is_ascii_digit(),
            b'A' => byte.is_ascii_uppercase(),
            b'?' => true,
            _ => byte == form,
        };
        head.len() >= form.len() && head.iter().zip(form).all(fits)
    };
    let is_ofx = begin.starts_with(b"OFXHEADER") || begin.starts_with(b"<") && has(b"<OFX>");
    let is_xml = begin.starts_with(b"<") && !is_ofx;
    let is_mt = begin.starts_with(b"{1:")
        || begin.starts_with(b":20:")
        || begin.windows(5).take(2000).any(|w| w == b"\n:20:");
    let read = if is_ofx {
        ofx::read
    } else if is_xml {
        camt::read
    } else if is_mt {
        mt940::read
    } else if is_like(b"01,") {
        bai2::read
    } else if is_like(b"0000099999999905") {
        coda::read
    } else if is_like(b"01??????????????AAA9") {
        cfonb::read
    } else if is_like(b"11999999999999999999999999999999") {
        norma43::read
    } else {
        return Err(Error::UnknownFormat);
    };
    with_letters(file, is_xml, |text| read(text, lines))
}

/// What may stand before a file to say that it is UTF-8.
const MARK: &[u8] = b"\xEF\xBB\xBF";

/// Windows-1252 from 0x80 on, where it is not the same as Unicode.
const WINDOWS: &str = "€\u{81}‚ƒ„…†‡ˆ‰Š‹Œ\u{8d}Ž\u{8f}\u{90}‘’“”•–—˜™š›œ\u{9d}žŸ";

/// A file in UTF-16: two bytes or four for each letter, as some programs save tables.
struct Wide {
    units: Vec<u16>,
    /// Bytes before the first letter.
    before: usize,
    /// Whether half a letter is left over at the end.
    is_cut: bool,
}

impl Wide {
    /// None if it is not in UTF-16: it says so by its first two bytes, or every other byte is nought.
    fn of(file: &[u8]) -> Option<Self> {
        let (before, big) = match file {
            [0xFF, 0xFE, ..] => (2, false),
            [0xFE, 0xFF, ..] => (2, true),
            [a, 0, b, 0, ..] if *a != 0 && *b != 0 => (0, false),
            [0, a, 0, b, ..] if *a != 0 && *b != 0 => (0, true),
            _ => return None,
        };
        let (pairs, rest) = file.get(before..)?.as_chunks::<2>();
        let unit = |pair: &[u8; 2]| {
            if big {
                u16::from_be_bytes(*pair)
            } else {
                u16::from_le_bytes(*pair)
            }
        };
        Some(Self {
            units: pairs.iter().map(unit).collect(),
            before,
            is_cut: !rest.is_empty(),
        })
    }

    /// Where something is damaged is a place in the file, not in the text.
    fn read<T>(&self, read: impl FnOnce(&str) -> Result<T, Error>) -> Result<T, Error> {
        let mut text = String::with_capacity(self.units.len());
        let mut at = self.before;
        for letter in char::decode_utf16(self.units.iter().copied()) {
            let letter = letter.map_err(|_| Error::Damaged(at))?;
            at += 2 * letter.len_utf16();
            text.push(letter);
        }
        if self.is_cut {
            return Err(Error::Damaged(at));
        }
        read(&text).map_err(|error| match error {
            Error::Damaged(at) => {
                let units = text.get(..at).map_or(at, |t| t.encode_utf16().count());
                Error::Damaged(self.before + 2 * units)
            }
            error => error,
        })
    }
}

/// Reads a file as text: UTF-8 or UTF-16, else one byte each as Western Europe has them. XML says itself what it is. Where something is damaged is a place in the file, not in the text.
fn with_letters<T>(
    file: &[u8],
    xml: bool,
    read: impl FnOnce(&str) -> Result<T, Error>,
) -> Result<T, Error> {
    if let Some(wide) = Wide::of(file) {
        return wide.read(read);
    }
    let bare = file.strip_prefix(MARK).unwrap_or(file);
    let before = file.len() - bare.len();
    let moved = |error, place: &dyn Fn(usize) -> usize| match error {
        Error::Damaged(at) => Error::Damaged(before + place(at)),
        error => error,
    };
    let wrong = match std::str::from_utf8(bare) {
        Ok(text) => return read(text).map_err(|e| moved(e, &|at| at)),
        Err(wrong) => wrong.valid_up_to(),
    };
    let head = bare.get(..200.min(bare.len())).unwrap_or_default();
    let head = head.to_ascii_lowercase();
    let said = |name: &[u8]| head.windows(name.len()).any(|w| w == name);
    if xml && !said(b"iso-8859-1") && !said(b"windows-1252") {
        return Err(Error::Damaged(before + wrong));
    }
    let letter = |byte: &u8| match byte {
        0x80..=0x9F => WINDOWS.chars().nth(usize::from(byte - 0x80)),
        _ => Some(char::from(*byte)),
    };
    let text: String = bare.iter().filter_map(letter).collect();
    let place = |at: usize| text.get(..at).map_or(at, |t| t.chars().count());
    read(&text).map_err(|e| moved(e, &place))
}
