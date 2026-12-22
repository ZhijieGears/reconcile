//! Puts two lists together: what is certain, what may be, what is left over.

use std::cmp::Reverse;

use jiff::civil::Date;

use crate::error::{Error, Limit, Side};
use crate::groups::Groups;
use crate::keys::{Keys, Map, key};

/// One payment, order, invoice, or line of a bank statement.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Entry {
    /// In the smallest unit of the currency: 1250 are 12.50 EUR. Both lists have to say in the same way what comes in and what goes out: what an invoice asks for and what is paid for it are both above nought, what is given back is below on both.
    pub amount: i64,
    /// Three capital letters: `EUR`.
    pub currency: String,
    /// The day.
    pub date: Date,
    /// Its own numbers: each names this one business in both lists. Order, invoice, delivery, reference of a payment. Not the number of a customer or a contract, which come back every month: these are `parties`.
    pub numbers: Vec<String>,
    /// What somebody wrote, in which numbers of the other list may be: the purpose of a payment.
    pub texts: Vec<String>,
    /// Who it is with, in ways that are written the same in both lists: account number, customer number, name.
    pub parties: Vec<String>,
}

/// What counts as the same, and how far to look.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rules {
    /// So much two amounts may differ if a number says they belong together, in the smallest unit. For fees and discounts take what they are at most.
    pub difference: i64,
    /// Days between two entries that no number puts together, at most. If a number does, the days do not matter.
    pub days: u32,
    /// Letters and digits a number needs so that it is looked for in texts.
    pub least: usize,
    /// How many entries at most are tried together for one, if not all that have its number add up.
    pub parts: usize,
    /// Out of how many at most.
    pub among: usize,
    /// How many ways to list at most for what is unsure.
    pub ways: usize,
    /// Steps of trying in all. When they are used up what is left is not tried any more, never guessed.
    pub steps: u64,
    /// Entries in a list at most.
    pub entries: usize,
    /// Letters of all numbers, texts and parties of an entry at most.
    pub letters: usize,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            difference: 0,
            days: 5,
            least: 4,
            parts: 5,
            among: 40,
            ways: 10,
            steps: 50_000_000,
            entries: 200_000,
            letters: 10_000,
        }
    }
}

/// Entries that belong together, or may, by their places in the lists, from 0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    /// Of the first list.
    pub left: Vec<usize>,
    /// Of the second.
    pub right: Vec<usize>,
    /// The numbers they have in common, as they are written.
    pub numbers: Vec<String>,
    /// Who they have in common.
    pub parties: Vec<String>,
    /// Days from the first to the last.
    pub days: u32,
    /// The total of the second list less that of the first.
    pub difference: i64,
}

/// Why it is not certain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Doubt {
    /// Numbers and amounts agree, in several ways.
    Several,
    /// Some of the entries with the number add up, others are left.
    Part,
    /// Several on both sides, which only all together agree.
    Group,
    /// The numbers agree, the amounts do not.
    Amount,
    /// No number: only amount and day agree.
    NoNumber,
}

impl Doubt {
    /// Its name in small letters.
    pub fn code(self) -> &'static str {
        match self {
            Self::Several => "several",
            Self::Part => "part",
            Self::Group => "group",
            Self::Amount => "amount",
            Self::NoNumber => "no_number",
        }
    }
}

/// Something for people to decide.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsure {
    /// Why.
    pub doubt: Doubt,
    /// The ways it can be, the likeliest first: at most one of those that share an entry is right.
    pub ways: Vec<Match>,
    /// There are more ways, or not all were tried.
    pub more: bool,
}

/// How two lists go together. Every entry is in one place only.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// Certain: a number and the amount agree, and there is no other way.
    pub matched: Vec<Match>,
    /// To be decided.
    pub unsure: Vec<Unsure>,
    /// Entries of the first list that go with nothing.
    pub left: Vec<usize>,
    /// Entries of the second list that go with nothing.
    pub right: Vec<usize>,
    /// [`Rules::steps`] were used up: what is matched is as certain as ever, but some of the rest was not looked at.
    pub cut: bool,
}

/// What is known of an entry so far.
#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Open,
    Settled,
    Unsure,
}

/// An entry as it is reckoned with.
struct Item {
    /// Its place in the list it came in, and in which.
    from: usize,
    side: Side,
    amount: i64,
    currency: u32,
    day: i32,
    /// Numbers that are its own, then those its texts name.
    own: Vec<u32>,
    named: Vec<u32>,
    parties: Vec<u32>,
    state: State,
}

/// Entries that go together, by their places among the items.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Way {
    left: Vec<u32>,
    right: Vec<u32>,
}

/// Something for each side.
#[derive(Default)]
struct Both<T> {
    left: T,
    right: T,
}

impl<T> Both<T> {
    fn of(&self, side: Side) -> &T {
        if side == Side::Left {
            &self.left
        } else {
            &self.right
        }
    }

    fn of_mut(&mut self, side: Side) -> &mut T {
        if side == Side::Left {
            &mut self.left
        } else {
            &mut self.right
        }
    }
}

/// Which items a number belongs to, and which name it in their texts.
#[derive(Default)]
struct Holders {
    own: Both<Vec<u32>>,
    named: Both<Vec<u32>>,
}

/// Pairs that one number may make: more than that, and it is no number of a business but of a customer, or `2026`. A payment for a hundred thousand orders is still one.
const PAIRS: usize = 100_000;

/// Ways held at once: some 100 MB.
const WAYS: usize = 1_000_000;

struct Work<'a> {
    rules: &'a Rules,
    items: Vec<Item>,
    numbers: Vec<String>,
    parties: Vec<String>,
    /// By number.
    holders: Vec<Holders>,
    steps: u64,
    out: Outcome,
}

/// Puts two lists together.
///
/// The order the entries come in does not matter, and nothing uncertain is ever decided.
pub fn reconcile(left: &[Entry], right: &[Entry], rules: &Rules) -> Result<Outcome, Error> {
    check(left, right, rules)?;
    let mut work = Work::new(left, right, rules);
    work.certain(0);
    if rules.difference > 0 {
        work.certain(rules.difference);
    }
    work.partly();
    work.numbers_only();
    work.no_numbers();
    Ok(work.finish())
}

fn check(left: &[Entry], right: &[Entry], rules: &Rules) -> Result<(), Error> {
    if rules.difference < 0 {
        return Err(Error::BadRules("difference"));
    }
    if rules.least == 0 {
        return Err(Error::BadRules("least"));
    }
    if rules.parts > 12 {
        return Err(Error::BadRules("parts"));
    }
    if rules.among > 1000 {
        return Err(Error::BadRules("among"));
    }
    if rules.ways == 0 {
        return Err(Error::BadRules("ways"));
    }
    check_list(Side::Left, left, rules)?;
    check_list(Side::Right, right, rules)
}

pub(crate) fn check_list(side: Side, list: &[Entry], rules: &Rules) -> Result<(), Error> {
    if list.len() > rules.entries.min(u32::MAX as usize / 4) {
        return Err(Error::TooLarge(Limit::Entries));
    }
    let mut all = 0_u64;
    for (n, entry) in list.iter().enumerate() {
        if entry.currency.len() != 3 || !entry.currency.bytes().all(|b| b.is_ascii_uppercase()) {
            return Err(Error::BadCurrency(side, n));
        }
        let texts = [&entry.numbers, &entry.texts, &entry.parties];
        if texts.into_iter().flatten().map(String::len).sum::<usize>() > rules.letters {
            return Err(Error::TooLarge(Limit::Letters));
        }
        all = all.saturating_add(entry.amount.unsigned_abs());
    }
    // Whatever is added up from here on fits.
    if all > i64::MAX as u64 / 4 {
        return Err(Error::TooLarge(Limit::Amount));
    }
    Ok(())
}

fn other(side: Side) -> Side {
    if side == Side::Left {
        Side::Right
    } else {
        Side::Left
    }
}

impl<'a> Work<'a> {
    fn new(left: &[Entry], right: &[Entry], rules: &'a Rules) -> Self {
        // By what they say: so the order they came in is forgotten.
        let mut order: Vec<(Side, usize, &Entry)> = Vec::with_capacity(left.len() + right.len());
        order.extend(left.iter().enumerate().map(|(n, e)| (Side::Left, n, e)));
        order.extend(right.iter().enumerate().map(|(n, e)| (Side::Right, n, e)));
        order.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.2.cmp(b.2)));

        let mut currencies: Map<&str, u32> = Map::default();
        let mut parties: Map<(u32, String), u32> = Map::default();
        let mut names = Vec::new();
        let mut keys = Keys::new();
        let mut items: Vec<Item> = Vec::with_capacity(order.len());
        for (side, from, entry) in &order {
            let next = currencies.len() as u32;
            let currency = *currencies.entry(&entry.currency).or_insert(next);
            let mut own: Vec<u32> = entry
                .numbers
                .iter()
                .filter_map(|n| keys.add(currency, n))
                .collect();
            own.sort_unstable();
            own.dedup();
            let mut whom = Vec::new();
            for party in &entry.parties {
                let key = key(party);
                if key.is_empty() {
                    continue;
                }
                let next = names.len() as u32;
                let place = *parties.entry((currency, key)).or_insert(next);
                if place == next {
                    names.push(party.trim().to_owned());
                }
                whom.push(place);
            }
            whom.sort_unstable();
            whom.dedup();
            items.push(Item {
                from: *from,
                side: *side,
                amount: entry.amount,
                currency,
                day: days(entry.date),
                own,
                named: Vec::new(),
                parties: whom,
                state: State::Open,
            });
        }
        for (item, (_, _, entry)) in items.iter_mut().zip(&order) {
            for text in &entry.texts {
                keys.find(item.currency, text, rules.least, &mut item.named);
            }
            item.named.sort_unstable();
            item.named.dedup();
            let own = &item.own;
            item.named.retain(|n| own.binary_search(n).is_err());
        }
        let mut holders: Vec<Holders> = Vec::new();
        holders.resize_with(keys.written.len(), Holders::default);
        for (n, item) in items.iter().enumerate() {
            for number in &item.own {
                if let Some(h) = holders.get_mut(*number as usize) {
                    h.own.of_mut(item.side).push(n as u32);
                }
            }
            for number in &item.named {
                if let Some(h) = holders.get_mut(*number as usize) {
                    h.named.of_mut(item.side).push(n as u32);
                }
            }
        }
        for h in &mut holders {
            let left = h.own.left.len() + h.named.left.len();
            let right = h.own.right.len() + h.named.right.len();
            if left.saturating_mul(right) > PAIRS {
                *h = Holders::default();
            }
        }
        Self {
            rules,
            items,
            numbers: keys.written,
            parties: names,
            holders,
            steps: rules.steps,
            out: Outcome::default(),
        }
    }

    fn item(&self, n: u32) -> &Item {
        // Every number of an item comes from the list itself.
        #[allow(clippy::indexing_slicing, reason = "see above")]
        &self.items[n as usize]
    }

    fn amount(&self, n: u32) -> i64 {
        self.item(n).amount
    }

    fn is_open(&self, n: u32) -> bool {
        self.item(n).state == State::Open
    }

    /// Takes so many of the steps that are left. None if there are not so many.
    fn spend(&mut self, count: usize) -> Option<()> {
        let left = self.steps.checked_sub(count as u64);
        self.steps = left.unwrap_or(0);
        self.out.cut |= left.is_none();
        left.map(|_| ())
    }

    /// Those on the other side that share a number with it, unless they are settled: with a number of its own, or one of theirs that its texts name. None if there are more than the steps that are left.
    fn linked(&mut self, n: u32) -> Option<Vec<u32>> {
        let item = self.item(n);
        let other = other(item.side);
        let mut all: Vec<u32> = Vec::new();
        let holders = |number: &u32| self.holders.get(*number as usize);
        for h in item.own.iter().filter_map(holders) {
            all.extend(h.own.of(other));
            all.extend(h.named.of(other));
        }
        for h in item.named.iter().filter_map(holders) {
            all.extend(h.own.of(other));
        }
        all.retain(|n| self.item(*n).state != State::Settled);
        all.sort_unstable();
        all.dedup();
        self.spend(all.len())?;
        Some(all)
    }

    /// Pairs, and one with all that have its number, that agree and go no other way. What is settled may make others certain: as long as that goes on.
    fn certain(&mut self, difference: i64) {
        loop {
            // Settled ones are out of the way.
            for h in &mut self.holders {
                for list in [
                    &mut h.own.left,
                    &mut h.own.right,
                    &mut h.named.left,
                    &mut h.named.right,
                ] {
                    list.retain(|n| {
                        self.items
                            .get(*n as usize)
                            .is_some_and(|i| i.state != State::Settled)
                    });
                }
            }
            let mut ways: Vec<Way> = Vec::new();
            let mut groups = Groups::new(self.items.len());
            for n in 0..self.items.len() as u32 {
                if !self.is_open(n) {
                    continue;
                }
                // Half of the ways are none: one of the others may speak against what seems certain.
                let Some(linked) = self.linked(n) else {
                    return;
                };
                let item = self.item(n);
                if item.side == Side::Left {
                    for other in &linked {
                        let fits =
                            (self.amount(*other) - item.amount).unsigned_abs() <= difference as u64;
                        if fits && self.is_open(*other) {
                            groups.join(n, *other);
                            ways.push(Way {
                                left: vec![n],
                                right: vec![*other],
                            });
                        }
                    }
                }
                // All together; those that somebody has to decide about are not to be counted on.
                let whole: i64 = linked.iter().map(|o| self.amount(*o)).sum();
                if linked.len() > 1
                    && whole == item.amount
                    && item.amount != 0
                    && linked.iter().all(|o| self.is_open(*o))
                {
                    linked.iter().for_each(|o| groups.join(n, *o));
                    ways.push(if item.side == Side::Left {
                        Way {
                            left: vec![n],
                            right: linked,
                        }
                    } else {
                        Way {
                            left: linked,
                            right: vec![n],
                        }
                    });
                }
                if ways.len() > WAYS {
                    self.out.cut = true;
                    return;
                }
            }
            if !self.settle(ways, &mut groups) {
                return;
            }
        }
    }

    /// Settles each group that goes only one way, and hands the others over. Whether anything was settled.
    fn settle(&mut self, mut ways: Vec<Way>, groups: &mut Groups) -> bool {
        ways.sort_unstable();
        ways.dedup();
        let mut settled = false;
        for ways in by_group(ways, groups) {
            if let [way] = ways.as_slice() {
                self.mark(way, State::Settled);
                let found = self.told(way);
                self.out.matched.push(found);
                settled = true;
                continue;
            }
            // As many alike on both sides, each fitting each: whichever goes with which, together they are right.
            let mut left: Vec<u32> = ways.iter().flat_map(|w| w.left.clone()).collect();
            let mut right: Vec<u32> = ways.iter().flat_map(|w| w.right.clone()).collect();
            for list in [&mut left, &mut right] {
                list.sort_unstable();
                list.dedup();
            }
            let pairs = ways.iter().all(|w| w.left.len() == 1 && w.right.len() == 1);
            if pairs && left.len() == right.len() && ways.len() == left.len() * right.len() {
                let all = Way { left, right };
                self.mark(&all, State::Settled);
                let found = self.told(&all);
                self.out.matched.push(found);
                settled = true;
            } else {
                self.unsure(Doubt::Several, ways, false);
            }
        }
        settled
    }

    /// One with some of those that have its number.
    fn partly(&mut self) {
        let mut ways: Vec<Way> = Vec::new();
        let mut groups = Groups::new(self.items.len());
        let mut cut: Vec<u32> = Vec::new();
        for n in 0..self.items.len() as u32 {
            if !self.is_open(n) || self.amount(n) == 0 {
                continue;
            }
            let Some(mut linked) = self.linked(n) else {
                break;
            };
            linked.retain(|o| self.is_open(*o) && self.amount(*o) != 0);
            if linked.len() < 2 || linked.len() > self.rules.among {
                continue;
            }
            let (found, whole) = self.add_up(self.amount(n), linked);
            for parts in found {
                parts.iter().for_each(|o| groups.join(n, *o));
                if !whole {
                    cut.push(n);
                }
                ways.push(if self.item(n).side == Side::Left {
                    Way {
                        left: vec![n],
                        right: parts,
                    }
                } else {
                    Way {
                        left: parts,
                        right: vec![n],
                    }
                });
            }
        }
        self.hand_over(Doubt::Part, ways, &mut groups, &cut);
    }

    fn hand_over(&mut self, doubt: Doubt, mut ways: Vec<Way>, groups: &mut Groups, cut: &[u32]) {
        ways.sort_unstable();
        ways.dedup();
        let mut cut: Vec<u32> = cut.iter().map(|n| groups.of(*n)).collect();
        cut.sort_unstable();
        for ways in by_group(ways, groups) {
            let group = ways
                .first()
                .and_then(|w| w.left.first())
                .map(|n| groups.of(*n));
            let more = group.is_some_and(|g| cut.binary_search(&g).is_ok());
            self.unsure(doubt, ways, more);
        }
    }

    /// Which of these make this amount together, at least two and at most `parts`; and whether all ways were tried.
    fn add_up(&mut self, amount: i64, mut from: Vec<u32>) -> (Vec<Vec<u32>>, bool) {
        from.sort_by_key(|n| Reverse(self.amount(*n)));
        let amounts: Vec<i64> = from.iter().map(|n| self.amount(*n)).collect();
        // The largest first: how much the next few make at most, and the last few at least.
        let mut totals = vec![0];
        for amount in &amounts {
            totals.push(totals.last().copied().unwrap_or(0) + amount);
        }
        let mut search = Search {
            above: amounts.iter().filter(|a| **a > 0).count(),
            amounts,
            totals,
            chosen: Vec::new(),
            found: Vec::new(),
            most: self.rules.ways + 1,
            steps: self.steps,
        };
        let whole = search.from(0, amount, self.rules.parts);
        self.steps = search.steps;
        self.out.cut |= search.steps == 0;
        let list = |places: &Vec<usize>| {
            let mut all: Vec<u32> = places
                .iter()
                .filter_map(|p| from.get(*p))
                .copied()
                .collect();
            all.sort_unstable();
            all
        };
        (search.found.iter().map(list).collect(), whole)
    }

    /// What shares a number and does not agree, or only all together.
    fn numbers_only(&mut self) {
        let mut groups = Groups::new(self.items.len());
        for h in &self.holders {
            let open = |list: &Vec<u32>| -> Vec<u32> {
                list.iter().copied().filter(|n| self.is_open(*n)).collect()
            };
            let (left, right) = (open(&h.own.left), open(&h.own.right));
            let (named_left, named_right) = (open(&h.named.left), open(&h.named.right));
            // Whoever it belongs to, with all on the other side.
            let mut join = |own: &[u32], others: [&[u32]; 2]| {
                let Some(first) = own.first() else { return };
                let mut any = false;
                for other in others.into_iter().flatten() {
                    groups.join(*first, *other);
                    any = true;
                }
                if any {
                    own.iter().for_each(|o| groups.join(*first, *o));
                }
            };
            join(&left, [&right, &named_right]);
            join(&right, [&left, &named_left]);
        }
        let mut all: Map<u32, Way> = Map::default();
        for n in 0..self.items.len() as u32 {
            if self.is_open(n) {
                let way = all.entry(groups.of(n)).or_insert_with(|| Way {
                    left: Vec::new(),
                    right: Vec::new(),
                });
                let side = if self.item(n).side == Side::Left {
                    &mut way.left
                } else {
                    &mut way.right
                };
                side.push(n);
            }
        }
        let mut all: Vec<Way> = all
            .into_values()
            .filter(|w| !w.left.is_empty() && !w.right.is_empty())
            .collect();
        all.sort_unstable();
        for way in all {
            let doubt = if self.difference(&way) == 0 {
                Doubt::Group
            } else {
                Doubt::Amount
            };
            self.unsure(doubt, vec![way], false);
        }
    }

    /// The same amount within some days, or one party whose entries add up.
    fn no_numbers(&mut self) {
        // By amount and day, on the right; and the same again for each party.
        type Place = (u32, u32, i64);
        let mut days: Map<Place, Vec<(i32, u32)>> = Map::default();
        let mut whose: Map<(u32, Side), Vec<(i32, u32)>> = Map::default();
        for n in 0..self.items.len() as u32 {
            let item = self.item(n);
            if item.state != State::Open || item.amount == 0 {
                continue;
            }
            for party in &item.parties {
                whose
                    .entry((*party, item.side))
                    .or_default()
                    .push((item.day, n));
            }
            if item.side == Side::Right {
                let parties = item.parties.iter().map(|p| p + 1).chain([0]);
                for party in parties {
                    days.entry((item.currency, party, item.amount))
                        .or_default()
                        .push((item.day, n));
                }
            }
        }
        for list in days.values_mut().chain(whose.values_mut()) {
            list.sort_unstable();
        }
        let mut ways: Vec<Way> = Vec::new();
        let mut groups = Groups::new(self.items.len());
        let mut cut: Vec<u32> = Vec::new();
        let mut has_pair = vec![false; self.items.len()];
        let reach = i32::try_from(self.rules.days)
            .unwrap_or(i32::MAX / 4)
            .min(i32::MAX / 4);
        for n in 0..self.items.len() as u32 {
            let item = self.item(n);
            if item.state != State::Open || item.side != Side::Left || item.amount == 0 {
                continue;
            }
            // The same party goes first; whoever has one that fits does not go with strangers.
            let mut near = Vec::new();
            let mut more = false;
            for party in item.parties.iter().map(|p| p + 1) {
                let list = days.get(&(item.currency, party, item.amount));
                more |= nearest(list, item.day, reach, self.rules.ways, &mut near);
            }
            if near.is_empty() {
                let list = days.get(&(item.currency, 0, item.amount));
                more |= nearest(list, item.day, reach, self.rules.ways, &mut near);
            }
            near.sort_unstable();
            near.dedup();
            if more {
                cut.push(n);
            }
            for other in near {
                groups.join(n, other);
                for n in [n, other] {
                    if let Some(has) = has_pair.get_mut(n as usize) {
                        *has = true;
                    }
                }
                ways.push(Way {
                    left: vec![n],
                    right: vec![other],
                });
            }
        }
        for n in 0..self.items.len() as u32 {
            let item = self.item(n);
            let alone = !has_pair.get(n as usize).copied().unwrap_or(true);
            if item.state != State::Open || item.amount == 0 || !alone || self.steps == 0 {
                continue;
            }
            let other = if item.side == Side::Left {
                Side::Right
            } else {
                Side::Left
            };
            let mut near: Vec<u32> = Vec::new();
            for party in &item.parties {
                near.extend(
                    within(whose.get(&(*party, other)), item.day, reach)
                        .iter()
                        .map(|(_, n)| n),
                );
            }
            if self.spend(near.len()).is_none() {
                break;
            }
            let mut from = near;
            from.retain(|o| !has_pair.get(*o as usize).copied().unwrap_or(true));
            from.sort_unstable();
            from.dedup();
            if from.len() < 2 || from.len() > self.rules.among {
                continue;
            }
            let (found, whole) = self.add_up(self.amount(n), from);
            for parts in found {
                parts.iter().for_each(|o| groups.join(n, *o));
                if !whole {
                    cut.push(n);
                }
                ways.push(if self.item(n).side == Side::Left {
                    Way {
                        left: vec![n],
                        right: parts,
                    }
                } else {
                    Way {
                        left: parts,
                        right: vec![n],
                    }
                });
            }
        }
        self.hand_over(Doubt::NoNumber, ways, &mut groups, &cut);
    }

    fn mark(&mut self, way: &Way, state: State) {
        for n in way.left.iter().chain(&way.right) {
            if let Some(item) = self.items.get_mut(*n as usize) {
                item.state = state;
            }
        }
    }

    fn difference(&self, way: &Way) -> i64 {
        let total = |list: &[u32]| list.iter().map(|n| self.amount(*n)).sum::<i64>();
        total(&way.right) - total(&way.left)
    }

    /// What two sides have in common.
    fn common(&self, way: &Way, of: impl Fn(&Item) -> [&[u32]; 2]) -> Vec<u32> {
        let all = |list: &[u32], owned: bool| {
            let lists = list.iter().flat_map(|n| {
                let [own, named] = of(self.item(*n));
                own.iter().chain(if owned { &[] } else { named })
            });
            let mut all: Vec<u32> = lists.copied().collect();
            all.sort_unstable();
            all.dedup();
            all
        };
        let (left, right) = (all(&way.left, false), all(&way.right, false));
        let (left_own, right_own) = (all(&way.left, true), all(&way.right, true));
        let has = |list: &[u32], n: &u32| list.binary_search(n).is_ok();
        // It has to belong to one of them.
        let both = |n: &u32| has(&right, n) && (has(&left_own, n) || has(&right_own, n));
        left.into_iter().filter(both).collect()
    }

    /// A way as it is told to others.
    fn told(&self, way: &Way) -> Match {
        let from = |list: &[u32]| {
            let mut all: Vec<usize> = list.iter().map(|n| self.item(*n).from).collect();
            all.sort_unstable();
            all
        };
        let said = |all: Vec<u32>, names: &[String]| -> Vec<String> {
            let mut all: Vec<String> = all
                .iter()
                .filter_map(|n| names.get(*n as usize))
                .cloned()
                .collect();
            all.sort_unstable();
            all
        };
        let days = || way.left.iter().chain(&way.right).map(|n| self.item(*n).day);
        let (first, last) = (days().min().unwrap_or(0), days().max().unwrap_or(0));
        Match {
            left: from(&way.left),
            right: from(&way.right),
            numbers: said(self.common(way, |i| [&i.own, &i.named]), &self.numbers),
            parties: said(self.common(way, |i| [&i.parties, &[]]), &self.parties),
            days: last.abs_diff(first),
            difference: self.difference(way),
        }
    }

    fn unsure(&mut self, doubt: Doubt, ways: Vec<Way>, more: bool) {
        for way in &ways {
            self.mark(way, State::Unsure);
        }
        let most = self.rules.ways;
        let mut told: Vec<(Match, Way)> = Vec::new();
        // The best of very many need not all be told.
        for way in ways.iter().take(most * 20) {
            told.push((self.told(way), way.clone()));
        }
        told.sort_by(|(a, x), (b, y)| {
            let rank = |m: &Match| {
                (
                    Reverse(m.numbers.len()),
                    Reverse(m.parties.len()),
                    m.left.len() + m.right.len(),
                    m.days,
                )
            };
            rank(a).cmp(&rank(b)).then_with(|| x.cmp(y))
        });
        told.truncate(most);
        self.out.unsure.push(Unsure {
            doubt,
            more: more || ways.len() > most,
            ways: told.into_iter().map(|(m, _)| m).collect(),
        });
    }

    fn finish(mut self) -> Outcome {
        for item in self.items.iter().filter(|i| i.state == State::Open) {
            let list = if item.side == Side::Left {
                &mut self.out.left
            } else {
                &mut self.out.right
            };
            list.push(item.from);
        }
        self.out.left.sort_unstable();
        self.out.right.sort_unstable();
        self.out
            .matched
            .sort_by(|a, b| (&a.left, &a.right).cmp(&(&b.left, &b.right)));
        let first = |u: &Unsure| u.ways.iter().filter_map(|w| w.left.first()).min().copied();
        self.out.unsure.sort_by_key(|u| (u.doubt, first(u)));
        self.out
    }
}

/// Days since a day long ago.
pub(crate) fn days(date: Date) -> i32 {
    let since = date.since(Date::ZERO).map(|s| s.get_days());
    since.unwrap_or(0)
}

/// The ways that share entries, together.
fn by_group(ways: Vec<Way>, groups: &mut Groups) -> Vec<Vec<Way>> {
    let mut all: Vec<(u32, Way)> = ways
        .into_iter()
        .map(|w| (w.left.first().map_or(0, |n| groups.of(*n)), w))
        .collect();
    all.sort();
    let mut out: Vec<(u32, Vec<Way>)> = Vec::new();
    for (group, way) in all {
        match out.last_mut() {
            Some((last, ways)) if *last == group => ways.push(way),
            _ => out.push((group, vec![way])),
        }
    }
    out.into_iter().map(|(_, ways)| ways).collect()
}

/// Those that are so many days away at most, of a list in the order of days.
fn within(list: Option<&Vec<(i32, u32)>>, day: i32, reach: i32) -> &[(i32, u32)] {
    let list = list.map_or(&[][..], Vec::as_slice);
    let from = list.partition_point(|(d, _)| *d < day - reach);
    let to = list.partition_point(|(d, _)| *d <= day + reach);
    list.get(from..to).unwrap_or_default()
}

/// Takes those that are the fewest days away. Whether there are more.
fn nearest(
    list: Option<&Vec<(i32, u32)>>,
    day: i32,
    reach: i32,
    most: usize,
    out: &mut Vec<u32>,
) -> bool {
    let there = within(list, day, reach);
    // Outwards from the day itself.
    let (before, after) = there.split_at(there.partition_point(|(d, _)| *d < day));
    let (mut before, mut after) = (before.iter().rev().peekable(), after.iter().peekable());
    for _ in 0..most {
        let far = |one: Option<&&(i32, u32)>| one.map_or(u32::MAX, |(d, _)| d.abs_diff(day));
        let next = if far(before.peek()) < far(after.peek()) {
            before.next()
        } else {
            after.next()
        };
        let Some((_, n)) = next else {
            return false;
        };
        out.push(*n);
    }
    there.len() > most
}

/// Looks for amounts that make a total.
struct Search {
    /// The largest first.
    amounts: Vec<i64>,
    /// How many of them are above nought.
    above: usize,
    /// Of the first so many.
    totals: Vec<i64>,
    chosen: Vec<usize>,
    found: Vec<Vec<usize>>,
    most: usize,
    steps: u64,
}

impl Search {
    fn total(&self, from: usize, to: usize) -> i64 {
        let at = |n: usize| self.totals.get(n).copied().unwrap_or(0);
        at(to) - at(from)
    }

    /// Goes through all from this place on. False if it was cut short.
    fn from(&mut self, place: usize, rest: i64, parts: usize) -> bool {
        if rest == 0 && self.chosen.len() > 1 && !self.idle() {
            self.found.push(self.chosen.clone());
            if self.found.len() >= self.most {
                return false;
            }
        }
        if parts == 0 {
            return true;
        }
        let count = self.amounts.len();
        for n in place..count {
            let Some(left) = self.steps.checked_sub(1) else {
                return false;
            };
            self.steps = left;
            // What so many of these make at most, and at least.
            let high = self.total(n, (n + parts).min(self.above.max(n)));
            let low = self.total((count - parts.min(count)).max(self.above).max(n), count);
            if rest > high {
                return true;
            }
            if rest < low {
                continue;
            }
            let Some(amount) = self.amounts.get(n).copied() else {
                return true;
            };
            self.chosen.push(n);
            let whole = self.from(n + 1, rest - amount, parts - 1);
            self.chosen.pop();
            if !whole {
                return false;
            }
        }
        true
    }

    /// Whether some of the chosen ones make nought: they could as well be left out.
    fn idle(&self) -> bool {
        let chosen: Vec<i64> = self
            .chosen
            .iter()
            .filter_map(|n| self.amounts.get(*n))
            .copied()
            .collect();
        if chosen.iter().all(|a| *a > 0) {
            return false;
        }
        (1_u32..(1 << chosen.len()) - 1).any(|set| {
            let picked = chosen.iter().enumerate().filter(|(n, _)| set >> n & 1 == 1);
            picked.map(|(_, a)| a).sum::<i64>() == 0
        })
    }
}
