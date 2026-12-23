//! Exact decimals: rates, shares, quantities and prices.

/// Digits it may have in all, so that everything reckoned with it fits.
const MOST: usize = 15;

/// Half of the way to the next whole number goes away from nought.
pub(crate) fn round(over: i128, under: i128) -> i128 {
    let (over, under) = if under < 0 {
        (-over, -under)
    } else {
        (over, under)
    };
    let whole = (over.abs() * 2 + under) / (under * 2);
    if over < 0 { -whole } else { whole }
}

/// The digits of a number without a sign, its point a `.`, without what stands between thousands: `1.234,56`, `1 234,56`, `12,34,567.00`. None if it is no such number.
pub(crate) fn grouped(text: &str, point: char) -> Option<String> {
    let (whole, part) = text.split_once(point).unwrap_or((text, ""));
    let between = |c: char| {
        c != point
            && matches!(
                c,
                '.' | ',' | ' ' | '\'' | '\u{2019}' | '\u{a0}' | '\u{202f}'
            )
    };
    let mut groups = whole.split(between);
    let first = groups.next().unwrap_or("");
    let mut digits = first.to_owned();
    let groups: Vec<&str> = groups.collect();
    for (n, group) in groups.iter().enumerate() {
        // The last has three digits; in India the others have two.
        let is_last = n + 1 == groups.len();
        if group.len() != 3 && (is_last || group.len() != 2) || first.is_empty() || first.len() > 3
        {
            return None;
        }
        digits.push_str(group);
    }
    if digits.is_empty() && !part.is_empty() {
        digits.push('0');
    }
    if !part.bytes().all(|b| b.is_ascii_digit()) || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.push('.');
    digits.push_str(part);
    Some(digits)
}

/// `digits` / 10^`places`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Decimal {
    pub digits: i128,
    pub places: u32,
}

impl Decimal {
    /// `-12.50`, with `.` or `,` and nothing between thousands. None if it is no such number or has more than 15 digits.
    pub fn read(text: &str) -> Option<Self> {
        let text = text.trim();
        let (less, digits) = match text.strip_prefix('-') {
            Some(digits) => (true, digits),
            None => (false, text.strip_prefix('+').unwrap_or(text)),
        };
        let (whole, part) = digits.split_once(['.', ',']).unwrap_or((digits, ""));
        let part = part.trim_end_matches('0');
        let whole = match whole.trim_start_matches('0') {
            "" if !whole.is_empty() => "",
            _ if whole.is_empty() => return None,
            short => short,
        };
        let all = whole.bytes().chain(part.bytes());
        if whole.len() + part.len() > MOST || !all.clone().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let digits = all.fold(0, |sum, b| sum * 10 + i128::from(b - b'0'));
        Some(Self {
            digits: if less { -digits } else { digits },
            places: part.len() as u32,
        })
    }

    /// The same as people write it, with this point and something between thousands: `1.250,00`.
    pub fn written(text: &str, point: char) -> Option<Self> {
        let text = text.trim();
        let signs = ['-', '\u{2212}'];
        let bare = text.strip_prefix(signs);
        let digits = grouped(
            bare.unwrap_or(text)
                .strip_prefix('+')
                .unwrap_or(bare.unwrap_or(text)),
            point,
        )?;
        let read = Self::read(&digits)?;
        Some(if bare.is_some() {
            Self {
                digits: -read.digits,
                ..read
            }
        } else {
            read
        })
    }

    pub fn under(self) -> i128 {
        10_i128.pow(self.places)
    }

    /// Both with as many places as the one that has more.
    fn alike(self, other: Self) -> (i128, i128, u32) {
        let places = self.places.max(other.places);
        // 15 digits and as many places at most, and not more than can be counted of them.
        let to = |d: Self| {
            d.digits
                .saturating_mul(10_i128.saturating_pow(places - d.places))
        };
        (to(self), to(other), places)
    }

    pub fn add(self, other: Self) -> Self {
        let (a, b, places) = self.alike(other);
        Self {
            digits: a.saturating_add(b),
            places,
        }
    }

    pub fn less(self, other: Self) -> Self {
        self.add(Self {
            digits: -other.digits,
            ..other
        })
    }

    /// None if it does not fit.
    pub fn times(self, other: Self) -> Option<Self> {
        Some(Self {
            digits: self.digits.checked_mul(other.digits)?,
            places: self.places + other.places,
        })
    }

    /// Rounded to so many digits behind the point, without the point.
    pub fn minor(self, places: u32) -> Option<i64> {
        let whole = if places >= self.places {
            let more = 10_i128.checked_pow(places - self.places)?;
            self.digits.checked_mul(more)?
        } else {
            round(self.digits, 10_i128.checked_pow(self.places - places)?)
        };
        i64::try_from(whole).ok()
    }

    /// Without its sign.
    pub fn size(self) -> Self {
        Self {
            digits: self.digits.abs(),
            ..self
        }
    }

    pub fn is_above(self, other: Self) -> bool {
        let (a, b, _) = self.alike(other);
        a > b
    }
}

impl std::fmt::Display for Decimal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let sign = if self.digits < 0 { "-" } else { "" };
        let all = self.digits.unsigned_abs();
        let under = 10_u128.pow(self.places);
        let part = format!("{:0>width$}", all % under, width = self.places as usize);
        let part = if self.places == 0 {
            ""
        } else {
            part.trim_end_matches('0')
        };
        let point = if part.is_empty() { "" } else { "." };
        write!(f, "{sign}{}{point}{part}", all / under)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimals_are_read_and_told() {
        for (text, told) in [
            ("1.50", "1.5"),
            ("-0,25", "-0.25"),
            ("+007", "7"),
            ("0", "0"),
            ("100", "100"),
            ("0.000", "0"),
            ("123456789012.345", "123456789012.345"),
        ] {
            let read = Decimal::read(text).map(|d| d.to_string());
            assert_eq!(read.as_deref(), Some(told), "{text}");
        }
        for text in [
            "",
            ".",
            ".5",
            "1.2.3",
            "1e3",
            "- 1",
            "1234567890123456",
            "a",
        ] {
            assert_eq!(Decimal::read(text), None, "{text}");
        }
        let of = |t| Decimal::read(t).unwrap();
        assert_eq!(of("1.5").less(of("2.25")).to_string(), "-0.75");
        assert!(of("1.5").is_above(of("1.49")) && !of("1.50").is_above(of("1.5")));
    }

    #[test]
    fn half_goes_away_from_nought() {
        for (over, under, whole) in [(5, 2, 3), (-5, 2, -3), (4, 3, 1), (5, 3, 2), (5, -2, -3)] {
            assert_eq!(round(over, under), whole);
        }
    }
}
