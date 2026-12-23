//! Everything together, as those who use it see it.

#[cfg(feature = "statements")]
mod banks;
mod differences;
mod doubts;
#[cfg(feature = "serde")]
mod kept;
mod known;
mod lists;
mod matching;
mod names;
mod returned;
#[cfg(feature = "statements")]
mod statements;
#[cfg(feature = "statements")]
mod tables;

use jiff::civil::Date;
use reconcile::Entry;

/// An entry in EUR, in short: amount, day of January 2026 counted on, numbers, texts, parties.
fn entry(amount: i64, day: i32, numbers: &[&str], texts: &[&str], parties: &[&str]) -> Entry {
    let all = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect();
    let first = Date::constant(2026, 1, 1);
    Entry {
        amount,
        currency: "EUR".to_owned(),
        date: first + jiff::Span::new().days(day),
        numbers: all(numbers),
        texts: all(texts),
        parties: all(parties),
        ..Entry::default()
    }
}
