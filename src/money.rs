//! Decimals in text to whole numbers of the smallest unit.

/// How many digits a currency has behind the point, by ISO 4217 as of 2026: 2 for all but these.
pub fn decimals(currency: &str) -> u32 {
    match currency {
        "BIF" | "CLP" | "DJF" | "GNF" | "ISK" | "JPY" | "KMF" | "KRW" | "PYG" | "RWF" | "UGX"
        | "UYI" | "VND" | "VUV" | "XAF" | "XOF" | "XPF" => 0,
        "BHD" | "IQD" | "JOD" | "KWD" | "LYD" | "OMR" | "TND" => 3,
        "CLF" | "UYW" => 4,
        _ => 2,
    }
}

/// An amount in the smallest unit of its currency: `12.5` of EUR is 1250. The point is `.` or `,`, before thousands stands nothing. None if it is no such number, or finer than the currency has it.
pub fn units(amount: &str, currency: &str) -> Option<i64> {
    let (less, digits) = match amount.strip_prefix('-') {
        Some(digits) => (true, digits),
        None => (false, amount.strip_prefix('+').unwrap_or(amount)),
    };
    let (whole, part) = digits.split_once(['.', ',']).unwrap_or((digits, ""));
    // Noughts behind what the currency has say nothing: `100.00` of JPY.
    let part = part.trim_end_matches('0');
    let places = decimals(currency) as usize;
    if whole.is_empty()
        || part.len() > places
        || !(whole.bytes().chain(part.bytes())).all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let mut all = 0_i64;
    let missing = places - part.len();
    for digit in whole
        .bytes()
        .chain(part.bytes())
        .chain(std::iter::repeat_n(b'0', missing))
    {
        all = all.checked_mul(10)?.checked_add(i64::from(digit - b'0'))?;
    }
    Some(if less { -all } else { all })
}

/// The other way round, with a point: 1250 of EUR is `12.50`, 100 of JPY is `100`.
pub fn written(amount: i64, currency: &str) -> String {
    let places = decimals(currency) as usize;
    let size = amount.unsigned_abs();
    let digits = format!("{size:0width$}", width = places + 1);
    let (whole, part) = digits
        .split_at_checked(digits.len() - places)
        .unwrap_or((&digits, ""));
    let sign = if amount < 0 { "-" } else { "" };
    let point = if part.is_empty() { "" } else { "." };
    format!("{sign}{whole}{point}{part}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_become_whole_numbers() {
        for (text, currency, amount) in [
            ("12.5", "EUR", Some(1250)),
            ("1234,56", "EUR", Some(123_456)),
            ("1234,", "EUR", Some(123_400)),
            ("-0.01", "EUR", Some(-1)),
            ("100.00", "JPY", Some(100)),
            ("1.234", "KWD", Some(1234)),
            ("0.12345", "EUR", None),
            ("1.234,56", "EUR", None),
            ("", "EUR", None),
            (".5", "EUR", None),
            ("1e3", "EUR", None),
            ("92233720368547758.07", "EUR", Some(i64::MAX)),
            ("92233720368547758.08", "EUR", None),
        ] {
            assert_eq!(units(text, currency), amount, "{text}");
        }
    }

    #[test]
    fn whole_numbers_become_amounts() {
        for (amount, currency, text) in [
            (1250, "EUR", "12.50"),
            (-5, "EUR", "-0.05"),
            (0, "EUR", "0.00"),
            (100, "JPY", "100"),
            (1234, "KWD", "1.234"),
            (i64::MAX, "EUR", "92233720368547758.07"),
            (i64::MIN, "EUR", "-92233720368547758.08"),
        ] {
            assert_eq!(written(amount, currency), text);
            if amount != i64::MIN {
                assert_eq!(units(text, currency), Some(amount));
            }
        }
    }
}
