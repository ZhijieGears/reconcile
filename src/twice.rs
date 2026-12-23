//! Entries that are in a list twice.

use crate::entry::{Entry, Rules, check_list};
use crate::error::{Error, Side};
use crate::groups::Groups;
use crate::keys::{Map, key};
use crate::matching::days;
use crate::names::{Name, STRANGE};

/// Entries of one list that may be the same one.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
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
/// Entries whose numbers differ are never the same: a rent is paid every month. Nor are those of parties whose names are clearly different: two suppliers may both have an invoice 1001. One without a number that could be either goes with the nearest; and those that only a party puts together have [`Rules::days`] between the first and the last of them at most.
///
/// It only looks at the same amount: an invoice entered twice with another amount, or in another currency, is not found.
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
    // The first of each party that has it.
    let mut by_number: Map<(&str, i64, String), Vec<u32>> = Map::default();
    // Those of a party with the same amount, if any of them has no number.
    let mut by_party: Map<(&str, i64, String), Vec<One>> = Map::default();
    let mut numbered = vec![false; list.len()];
    for (n, entry) in list.iter().enumerate() {
        if entry.amount == 0 {
            continue;
        }
        let keys = numbers(entry);
        let number = keys.iter().min().cloned();
        if let Some(has) = numbered.get_mut(n) {
            *has = number.is_some();
        }
        let n = n as u32;
        for number in keys {
            let firsts = by_number
                .entry((&entry.currency, entry.amount, number))
                .or_default();
            let known = |first: &&u32| {
                let one = list.get(**first as usize);
                one.is_some_and(|one| !are_strangers(one, entry))
            };
            // Of so many nobody knows any more: then all of them are a question.
            match firsts.iter().find(known).or(firsts.get(PARTIES - 1)) {
                Some(first) => groups.join(*first, n),
                None => firsts.push(n),
            }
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
                .push(One {
                    day: days(entry.date),
                    number: number.clone(),
                    place: n,
                });
        }
    }
    // Each without a number with the next on either side: the others follow from these.
    let mut near: Vec<(u32, &One, &One)> = Vec::new();
    for list in by_party.values_mut() {
        list.sort_unstable();
    }
    for list in by_party.values() {
        for [a, b] in list.array_windows::<2>() {
            let apart = b.day.abs_diff(a.day);
            if (a.number.is_none() || b.number.is_none()) && apart <= rules.days {
                near.push((apart, a, b));
            }
        }
    }
    // The nearest first. One without a number never brings two different numbers together.
    near.sort_unstable();
    for (n, has) in numbered.clone().into_iter().enumerate() {
        let of = groups.of(n as u32) as usize;
        if let (true, Some(of)) = (has, numbered.get_mut(of)) {
            *of = true;
        }
    }
    // From the first to the last of those that a party put together.
    let mut reach: Map<u32, (i32, i32)> = Map::default();
    for (_, one, two) in near {
        let (a, b) = (groups.of(one.place), groups.of(two.place));
        let of = |group: u32, one: &One| reach.get(&group).copied().unwrap_or((one.day, one.day));
        let (x, y) = (of(a, one), of(b, two));
        let (first, last) = (x.0.min(y.0), x.1.max(y.1));
        if last.abs_diff(first) > rules.days {
            continue;
        }
        let has = |n: u32| numbered.get(n as usize) == Some(&true);
        let either = has(a) || has(b);
        if a == b || (has(a) && has(b)) {
            continue;
        }
        groups.join(a, b);
        reach.insert(a.min(b), (first, last));
        if let Some(of) = numbered.get_mut(a.min(b) as usize) {
            *of = either;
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

/// So many parties with the same number and amount are told apart.
const PARTIES: usize = 20;

/// Whether both have a name, and all of these are clearly different.
fn are_strangers(a: &Entry, b: &Entry) -> bool {
    let same = |p: &String| b.parties.iter().any(|q| key(p) == key(q));
    if a.parties.iter().any(same) {
        return false;
    }
    let names = |entry: &Entry| -> Vec<Name> {
        let all = entry.parties.iter();
        all.filter_map(|p| Name::new(p)).collect()
    };
    let (a, b) = (names(a), names(b));
    let mut pairs = a.iter().flat_map(|x| b.iter().map(move |y| (x, y)));
    let is_other = |(x, y): (&Name, &Name)| x.can_compare(y) && x.alike(y) < STRANGE;
    !a.is_empty() && !b.is_empty() && pairs.all(is_other)
}

/// An entry as it is compared with others of the same party and amount: by day first.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct One {
    day: i32,
    number: Option<String>,
    place: u32,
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
