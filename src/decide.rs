//! Rules for what comes again and again, found in what people decided. Nothing is learnt in here: what is found is given out, looked at, kept by the caller, and given back in.

use std::cmp::Reverse;

use crate::entry::{Entry, Rules, check_list};
use crate::error::{Error, Limit, Side};
use crate::keys::Map;
use crate::names::{Name, large};

/// What is like this goes there. What is empty or None does not matter; a rule with neither party nor words fits nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Assign {
    /// Where it goes: an account, a customer, a kind of cost. Whatever the caller wants to read here again.
    pub to: String,
    /// One of its parties is this one, or has a name that means the same.
    pub party: String,
    /// All of these stand in its texts or parties, as whole words, large or small.
    pub words: Vec<String>,
    /// None of these does.
    pub without: Vec<String>,
    /// It comes in, or it goes out.
    pub comes: Option<bool>,
    /// In this currency.
    pub currency: String,
    /// So much at least, without its sign, in the smallest unit.
    pub from: Option<i64>,
    /// So much at most.
    pub until: Option<i64>,
}

/// How much has to speak for a rule.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Learn {
    /// So often it was decided so, at least.
    pub times: usize,
    /// And so many of 100 of all that are like it.
    pub percent: u8,
    /// Decisions in all at most.
    pub entries: usize,
}

impl Default for Learn {
    fn default() -> Self {
        Self {
            times: 3,
            percent: 100,
            entries: 200_000,
        }
    }
}

/// A rule, and what speaks for it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Learnt {
    /// The rule.
    pub rule: Assign,
    /// The decisions it agrees with, by their places from 0.
    pub agree: Vec<usize>,
    /// Those that are like it and went somewhere else.
    pub against: Vec<usize>,
    /// The least and the most of those that agree, without a sign.
    pub amounts: (i64, i64),
}

/// An entry as rules look at it.
struct Seen {
    parties: Vec<String>,
    /// In the order of the alphabet, each once.
    words: Vec<String>,
}

/// A name, else a number or account, so that all ways to write it are one.
fn whom(party: &str) -> String {
    let name = Name::new(party).map(|n| n.key());
    name.unwrap_or_else(|| crate::keys::key(party))
}

fn words(text: &str) -> impl Iterator<Item = String> {
    let large = large(text);
    let words = large.split(|c: char| !c.is_alphanumeric());
    let words: Vec<String> = words.filter(|w| !w.is_empty()).map(str::to_owned).collect();
    words.into_iter()
}

impl Seen {
    fn new(entry: &Entry) -> Self {
        let parties = entry.parties.iter().map(|p| whom(p));
        let all = entry.texts.iter().chain(&entry.parties);
        let mut words: Vec<String> = all.flat_map(|t| words(t)).collect();
        words.sort_unstable();
        words.dedup();
        Self {
            parties: parties.filter(|p| !p.is_empty()).collect(),
            words,
        }
    }

    fn has(&self, word: &str) -> bool {
        self.words
            .binary_search_by(|w| w.as_str().cmp(word))
            .is_ok()
    }
}

/// Bytes of the texts and parties of a decision at most.
const LETTERS: usize = 10_000;

/// Whether it is a party or a word, which one, and whether it came in.
type Sign = (bool, String, bool);

/// A rule as it is compared.
struct Made<'a> {
    rule: &'a Assign,
    party: String,
    words: Vec<String>,
    without: Vec<String>,
}

impl<'a> Made<'a> {
    fn new(rule: &'a Assign) -> Self {
        let all = |list: &[String]| list.iter().flat_map(|w| words(w)).collect();
        Self {
            rule,
            party: whom(&rule.party),
            words: all(&rule.words),
            without: all(&rule.without),
        }
    }

    fn fits(&self, entry: &Entry, seen: &Seen) -> bool {
        let rule = self.rule;
        let size = i64::try_from(entry.amount.unsigned_abs()).unwrap_or(i64::MAX);
        !(self.party.is_empty() && self.words.is_empty())
            && (self.party.is_empty() || seen.parties.contains(&self.party))
            && self.words.iter().all(|w| seen.has(w))
            && !self.without.iter().any(|w| seen.has(w))
            && rule.comes.is_none_or(|comes| comes == (entry.amount > 0))
            && (rule.currency.is_empty() || rule.currency == entry.currency)
            && rule.from.is_none_or(|from| size >= from)
            && rule.until.is_none_or(|until| size <= until)
    }
}

/// Which rules fit each entry, by their places from 0, in the order of the rules. If they all go to the same place that is a proposal; if not, somebody has to decide, or to make a rule closer.
///
/// Rules that name a party are found directly, those with words only are tried one by one.
pub fn assigned(
    entries: &[Entry],
    rules: &[Assign],
    limits: &Rules,
) -> Result<Vec<Vec<usize>>, Error> {
    check_list(Side::Left, entries, limits)?;
    let made: Vec<Made<'_>> = rules.iter().map(Made::new).collect();
    let mut by_party: Map<&str, Vec<usize>> = Map::default();
    let mut others = Vec::new();
    for (n, rule) in made.iter().enumerate() {
        if rule.party.is_empty() {
            others.push(n);
        } else {
            by_party.entry(&rule.party).or_default().push(n);
        }
    }
    if (others.len() as u64).saturating_mul(entries.len() as u64) > limits.steps {
        return Err(Error::TooLarge(Limit::Steps));
    }
    let fitting = entries.iter().map(|entry| {
        let seen = Seen::new(entry);
        let theirs = seen.parties.iter().filter_map(|p| by_party.get(p.as_str()));
        let mut all: Vec<usize> = theirs.flatten().chain(&others).copied().collect();
        all.sort_unstable();
        all.dedup();
        all.retain(|n| made.get(*n).is_some_and(|m| m.fits(entry, &seen)));
        all
    });
    Ok(fitting.collect())
}

/// Proposes rules from what was decided before: entries, and where each of them went. A party that always goes to one place, else a word that does; and whether it comes in or goes out, if all did the same.
///
/// An entry may have 10,000 bytes of texts and parties. The strongest rules come first, and those that say nothing new are left out. They are proposals: a rule becomes one when somebody says so, and is given to [`assigned`].
pub fn learnt(decided: &[(Entry, String)], learn: &Learn) -> Result<Vec<Learnt>, Error> {
    if learn.times == 0 {
        return Err(Error::BadRules("times"));
    }
    if learn.percent <= 50 || learn.percent > 100 {
        return Err(Error::BadRules("percent"));
    }
    if decided.len() > learn.entries.min(u32::MAX as usize / 4) {
        return Err(Error::TooLarge(Limit::Entries));
    }
    let letters = |(e, _): &(Entry, String)| {
        let texts = e.texts.iter().chain(&e.parties);
        texts.map(String::len).sum::<usize>()
    };
    if decided.iter().any(|d| letters(d) > LETTERS) {
        return Err(Error::TooLarge(Limit::Letters));
    }
    // The decisions that have it.
    let mut all: Map<Sign, Vec<u32>> = Map::default();
    let mut written: Map<String, &str> = Map::default();
    for (n, (entry, _)) in decided.iter().enumerate() {
        let comes = entry.amount > 0;
        let seen = Seen::new(entry);
        for party in &entry.parties {
            written.entry(whom(party)).or_insert(party.trim());
        }
        for party in seen.parties {
            let list = all.entry((true, party, comes)).or_default();
            if list.last() != Some(&(n as u32)) {
                list.push(n as u32);
            }
        }
        // Numbers do not come again, and short words are everywhere.
        for word in seen.words {
            let letters = word.chars().filter(|c| c.is_alphabetic()).count();
            if letters == word.chars().count() && letters > 2 {
                all.entry((false, word, comes)).or_default().push(n as u32);
            }
        }
    }
    let to = |n: u32| decided.get(n as usize).map_or("", |(_, to)| to.as_str());
    let mut found: Vec<(Sign, Vec<u32>, Vec<u32>)> = Vec::new();
    for (what, list) in all {
        if list.len() < learn.times {
            continue;
        }
        let mut count: Map<&str, usize> = Map::default();
        list.iter()
            .for_each(|n| *count.entry(to(*n)).or_default() += 1);
        // More than half go there: there is only one such.
        let Some((most, times)) = count
            .into_iter()
            .max_by_key(|(to, count)| (*count, Reverse(*to)))
        else {
            continue;
        };
        if times < learn.times || times * 100 < list.len() * usize::from(learn.percent) {
            continue;
        }
        let (agree, against) = list.into_iter().partition(|n| to(*n) == most);
        found.push((what, agree, against));
    }
    // Few against, many for, whom rather than what; then only so that it is always the same.
    found.sort_by(|(a, for_a, no_a), (b, for_b, no_b)| {
        let rank = |what: &Sign, agree: &[u32], against: &[u32]| {
            (
                against.len() * 100 / (agree.len() + against.len()),
                !what.0,
                Reverse(agree.len()),
                Reverse(what.1.len()),
            )
        };
        rank(a, for_a, no_a)
            .cmp(&rank(b, for_b, no_b))
            .then_with(|| a.cmp(b))
    });
    let mut covered = vec![false; decided.len()];
    let mut out: Vec<Learnt> = Vec::new();
    for ((is_party, what, comes), agree, against) in found {
        let is_new = |n: &&u32| covered.get(**n as usize) == Some(&false);
        // As many new ones as a rule needs by itself.
        if agree.iter().filter(is_new).count() < learn.times {
            continue;
        }
        for n in &agree {
            if let Some(place) = covered.get_mut(*n as usize) {
                *place = true;
            }
        }
        let sizes = agree.iter().filter_map(|n| decided.get(*n as usize));
        let sizes = sizes.map(|(e, _)| i64::try_from(e.amount.unsigned_abs()).unwrap_or(i64::MAX));
        let amounts = (sizes.clone().min().unwrap_or(0), sizes.max().unwrap_or(0));
        let first = agree.first().map_or("", |n| to(*n)).to_owned();
        let party = written.get(&what).copied().unwrap_or_default();
        out.push(Learnt {
            rule: Assign {
                to: first,
                party: if is_party {
                    party.to_owned()
                } else {
                    String::new()
                },
                words: if is_party { Vec::new() } else { vec![what] },
                comes: Some(comes),
                ..Assign::default()
            },
            agree: agree.into_iter().map(|n| n as usize).collect(),
            against: against.into_iter().map(|n| n as usize).collect(),
            amounts,
        });
    }
    Ok(out)
}
