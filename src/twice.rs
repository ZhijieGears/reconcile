//! Entries that are in a list twice.

use jiff::civil::Date;

use crate::error::{Error, Side};
use crate::groups::Groups;
use crate::keys::{Map, key};
use crate::matching::{Entry, Rules, check_list, days};

/// Entries of one list that may be the same one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Twice {
    /// Their places in the list, from 0.
    pub entries: Vec<usize>,
    /// The numbers all of them have.
    pub numbers: Vec<String>,
    /// Those they are with, if all have them.
    pub parties: Vec<String>,
    /// Days from the first to the last.
    pub days: u32,
}

/// Finds what may have been entered or paid twice: entries of one list with the same amount and currency that have a number in common, whatever their days are; or, if one of them has no number, a party in common and [`Rules::days`] between them at most.
///
/// Entries whose numbers differ are never the same: a rent is paid every month.
pub fn duplicates(list: &[Entry], rules: &Rules) -> Result<Vec<Twice>, Error> {
    check_list(Side::Left, list, rules)?;
    let mut groups = Groups::new(list.len());
    let numbers = |entry: &Entry| -> Vec<String> {
        let keys = entry
            .numbers
            .iter()
            .map(|n| key(n))
            .filter(|k| !k.is_empty());
        keys.collect()
    };
    let mut by_number: Map<(&str, i64, String), u32> = Map::default();
    /// Currency, amount and party; day, place, and whether it has no number.
    type Alike<'a> = Map<(&'a str, i64, String), Vec<(Date, u32, bool)>>;
    // Those without a number are compared with all others of the same party; those with one only with them.
    let mut by_party: Alike<'_> = Map::default();
    for (n, entry) in list.iter().enumerate() {
        if entry.amount == 0 {
            continue;
        }
        let keys = numbers(entry);
        let bare = keys.is_empty();
        let n = n as u32;
        for number in keys {
            let first = by_number
                .entry((&entry.currency, entry.amount, number))
                .or_insert(n);
            groups.join(*first, n);
        }
        for party in entry
            .parties
            .iter()
            .map(|p| key(p))
            .filter(|p| !p.is_empty())
        {
            by_party
                .entry((&entry.currency, entry.amount, party))
                .or_default()
                .push((entry.date, n, bare));
        }
    }
    for list in by_party.values_mut() {
        list.sort_unstable();
        // Each bare one with the next on either side: the others follow from these.
        for [a, b] in list.array_windows::<2>() {
            if (a.2 || b.2) && days(b.0).abs_diff(days(a.0)) <= rules.days {
                groups.join(a.1, b.1);
            }
        }
    }
    let mut all: Map<u32, Vec<usize>> = Map::default();
    for n in 0..list.len() as u32 {
        all.entry(groups.of(n)).or_default().push(n as usize);
    }
    let mut out: Vec<Twice> = all
        .into_values()
        .filter(|g| g.len() > 1)
        .map(|g| told(list, g))
        .collect();
    out.sort_by(|a, b| a.entries.cmp(&b.entries));
    Ok(out)
}

fn told(list: &[Entry], entries: Vec<usize>) -> Twice {
    let all = || entries.iter().filter_map(|n| list.get(*n));
    let common = |of: fn(&Entry) -> &[String]| -> Vec<String> {
        let has = |entry: &Entry, wanted: &str| of(entry).iter().any(|n| key(n) == wanted);
        let mut out: Vec<String> = Vec::new();
        for one in all().next().map(of).unwrap_or_default() {
            let wanted = key(one);
            if !wanted.is_empty()
                && all().all(|e| has(e, &wanted))
                && !out.iter().any(|o| key(o) == wanted)
            {
                out.push(one.trim().to_owned());
            }
        }
        out.sort_unstable();
        out
    };
    let day = || all().map(|e| days(e.date));
    let (first, last) = (day().min().unwrap_or(0), day().max().unwrap_or(0));
    Twice {
        numbers: common(|e| &e.numbers),
        parties: common(|e| &e.parties),
        days: last.abs_diff(first),
        entries,
    }
}
