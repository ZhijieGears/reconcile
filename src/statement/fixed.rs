//! What the files with places for everything have in common.

use jiff::civil::Date;

use crate::money::decimals;

/// A record, and at which byte of the file it begins.
#[derive(Clone, Copy)]
pub(super) struct Row<'a> {
    text: &'a str,
    pub at: usize,
}

/// The records of a file: a line each, or one behind the other if they are all of this width. Empty ones are left out.
pub(super) fn rows(file: &str, width: usize) -> impl Iterator<Item = Row<'_>> {
    let lines = file.split_inclusive('\n').scan(0, |at, line| {
        let from = *at;
        *at += line.len();
        Some((from, line.trim_end_matches(['\r', '\n', '\u{1a}'])))
    });
    lines.flat_map(move |(at, line)| {
        let mut rest = Row { text: line, at };
        std::iter::from_fn(move || {
            if rest.text.trim().is_empty() {
                return None;
            }
            let now = Row {
                text: rest.cut(1, width),
                at: rest.at,
            };
            rest.text = rest.text.get(now.text.len()..).unwrap_or("");
            rest.at += now.text.len();
            Some(now)
        })
    })
}

impl<'a> Row<'a> {
    /// What stands from this place to that one, both counted from 1 and included, as the books of banks do; less if the record is shorter.
    pub fn cut(&self, from: usize, to: usize) -> &'a str {
        if self.text.is_ascii() {
            let end = to.min(self.text.len());
            return self.text.get(from - 1..end).unwrap_or("");
        }
        let place = |n: usize| {
            let mut all = self.text.char_indices();
            all.nth(n).map_or(self.text.len(), |(at, _)| at)
        };
        self.text.get(place(from - 1)..place(to)).unwrap_or("")
    }

    /// The same without blanks around it.
    pub fn said(&self, from: usize, to: usize) -> &'a str {
        self.cut(from, to).trim()
    }

    /// A number of digits only. None if anything else is there, or not all of it.
    pub fn count(&self, from: usize, to: usize) -> Option<u64> {
        let text = self.cut(from, to);
        let is_whole = text.len() == to + 1 - from && text.bytes().all(|b| b.is_ascii_digit());
        is_whole.then(|| text.parse().ok())?
    }

    /// An amount of digits only, of which so many stand behind the point.
    pub fn money(&self, from: usize, to: usize, places: u32, currency: &str) -> Option<i64> {
        minor(self.count(from, to)?, places, currency)
    }

    /// A day of six digits, None if it is none; what is only noughts or blank is no day, too, but may be so.
    pub fn day(&self, from: usize, order: Order) -> Option<Option<Date>> {
        let text = self.cut(from, from + 5);
        if text.trim_matches([' ', '0']).is_empty() {
            return Some(None);
        }
        let two = |n: usize| self.count(from + n, from + n + 1);
        let (a, month, b) = (two(0)?, two(2)?, two(4)?);
        let (year, day) = match order {
            Order::YearFirst => (a, b),
            Order::DayFirst => (b, a),
        };
        // No bank has files from before 1980.
        let year = if year < 80 { 2000 + year } else { 1900 + year };
        let (year, month, day) = (year as i16, month as i8, day as i8);
        Some(Some(Date::new(year, month, day).ok()?))
    }
}

/// How the digits of a day follow each other.
#[derive(Clone, Copy)]
pub(super) enum Order {
    YearFirst,
    DayFirst,
}

/// Digits of which so many are behind the point, in the smallest unit of the currency. None if it is finer than the currency.
pub(super) fn minor(digits: u64, places: u32, currency: &str) -> Option<i64> {
    let digits = i64::try_from(digits).ok()?;
    let has = decimals(currency);
    if places <= has {
        return digits.checked_mul(10_i64.checked_pow(has - places)?);
    }
    let more = 10_i64.checked_pow(places - has)?;
    (digits % more == 0).then_some(digits / more)
}

/// A number of noughts only is none.
pub(super) fn some(number: &str) -> &str {
    if number.bytes().all(|b| b == b'0') {
        ""
    } else {
        number
    }
}

/// The currencies by their numbers, ISO 4217 as of 2026.
const NUMBERS: &str = "008ALL012DZD032ARS036AUD044BSD048BHD050BDT051AMD052BBD060BMD064BTN068BOB072BWP084BZD\
090SBD096BND104MMK108BIF116KHR124CAD132CVE136KYD144LKR152CLP156CNY170COP174KMF188CRC192CUP203CZK208DKK\
214DOP222SVC230ETB232ERN238FKP242FJD262DJF270GMD292GIP320GTQ324GNF328GYD332HTG340HNL344HKD348HUF352ISK\
356INR360IDR364IRR368IQD376ILS388JMD392JPY398KZT400JOD404KES408KPW410KRW414KWD417KGS418LAK422LBP426LSL\
430LRD434LYD446MOP454MWK458MYR462MVR480MUR484MXN496MNT498MDL504MAD512OMR516NAD524NPR532XCG533AWG548VUV\
554NZD558NIO566NGN578NOK586PKR590PAB598PGK600PYG604PEN608PHP634QAR643RUB646RWF654SHP682SAR690SCR702SGD\
704VND706SOS710ZAR728SSP748SZL752SEK756CHF760SYP764THB776TOP780TTD784AED788TND800UGX807MKD818EGP826GBP\
834TZS840USD858UYU860UZS882WST886YER901TWD924ZWG925SLE926VED927UYW928VES929MRU930STN933BYN934TMT936GHS\
938SDG940UYI941RSD943MZN944AZN946RON949TRY950XAF951XCD952XOF953XPF967ZMW968SRD969MGA971AFN972TJS973AOA\
975BGN976CDF977BAM978EUR980UAH981GEL985PLN986BRL";

/// `978` is `EUR`.
pub(super) fn currency(number: &str) -> Option<&'static str> {
    let (all, _) = NUMBERS.as_bytes().as_chunks::<6>();
    let found = all.iter().position(|c| c.starts_with(number.as_bytes()));
    let at = found.filter(|_| number.len() == 3)? * 6;
    NUMBERS.get(at + 3..at + 6)
}

/// Whether there is such a currency.
pub(super) fn is_known(code: &str) -> bool {
    let (all, _) = NUMBERS.as_bytes().as_chunks::<6>();
    code.len() == 3 && all.iter().any(|c| c.ends_with(code.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn currencies_by_number() {
        for (number, is) in [
            ("978", "EUR"),
            ("840", "USD"),
            ("008", "ALL"),
            ("986", "BRL"),
        ] {
            assert_eq!(currency(number), Some(is));
        }
        for number in ["", "9", "999", "EUR", "78E"] {
            assert_eq!(currency(number), None, "{number}");
        }
        let all: Vec<&[u8]> = NUMBERS.as_bytes().chunks(6).collect();
        assert!(all.is_sorted_by(|a, b| a < b) && all.iter().all(|c| c.len() == 6));
    }

    #[test]
    fn records_are_cut_by_letters() {
        let row = Row {
            text: "aéb ",
            at: 0,
        };
        assert_eq!(
            (row.cut(2, 2), row.cut(3, 9), row.said(3, 4), row.cut(8, 9)),
            ("é", "b ", "b", "")
        );
        let all: Vec<_> = rows("abcdef\r\n\r\nghi\n\u{1a}", 3)
            .map(|r| (r.text, r.at))
            .collect();
        assert_eq!(all, [("abc", 0), ("def", 3), ("ghi", 10)]);
        assert_eq!(
            (minor(1230, 3, "EUR"), minor(1234, 3, "EUR")),
            (Some(123), None)
        );
        assert_eq!(
            (minor(12, 0, "EUR"), minor(1200, 2, "JPY")),
            (Some(1200), Some(12))
        );
    }
}
