//! Puts two lists together: what is certain, what may be, what is left over.

use std::cmp::Reverse;

use jiff::civil::Date;

use crate::entry::{Doubt, Entry, Kind, Match, Outcome, Rules, Unsure, check_list, check_rules};
use crate::error::{Error, Side};
use crate::few::Few;
use crate::fit::{Fits, Level, Money, More};
use crate::groups::Groups;
use crate::keys::{Keys, Map, key, names_another};
use crate::names::Name;
use crate::search::Search;

/// What is known of an entry so far.
#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Open,
    Settled,
    Unsure,
}

/// An entry as it is reckoned with.
struct Item<'a> {
    /// Its place in the list it came in, and in which.
    from: usize,
    side: Side,
    entry: &'a Entry,
    money: Money,
    /// Numbers that are its own, then those its texts name.
    own: Few,
    named: Few,
    parties: Few,
    state: State,
}

impl Item<'_> {
    fn amount(&self) -> i64 {
        self.money.amount
    }

    fn day(&self) -> i32 {
        self.money.day
    }
}

/// Somebody, as written somewhere.
struct Party {
    written: String,
    /// The first of those whose names differ only in what does not count. None if it is no name.
    alike: Option<u32>,
}

/// Entries that go together, by their places among the items.
#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Way {
    left: Few,
    right: Few,
}

impl Way {
    /// One of a side with some of the other.
    fn new(side: Side, one: u32, others: Vec<u32>) -> Self {
        let (one, others) = (Few::from(vec![one]), others.into());
        if side == Side::Left {
            Self {
                left: one,
                right: others,
            }
        } else {
            Self {
                left: others,
                right: one,
            }
        }
    }

    fn all(&self) -> impl Iterator<Item = u32> {
        self.left.iter().chain(self.right.iter()).copied()
    }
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
    own: Both<Few>,
    named: Both<Few>,
}

/// Pairs that one number may make: more than that, and it is no number of a business but of a customer, or `2026`. A payment for a hundred thousand orders is still one.
const PAIRS: usize = 100_000;

/// Ways held at once: some 100 MB.
const WAYS: usize = 1_000_000;

/// So alike names are told as a hint.
const ALIKE: u8 = 85;

/// So many are tried whether they could be meant instead. If there are more, it is taken for possible.
const TRIED: usize = 1000;

/// Of so many times the ways that are listed those with a like name are looked for.
const STRANGERS: usize = 5;

/// What comparing two names counts for, in steps.
const NAMES: usize = 20;

struct Work<'a> {
    rules: &'a Rules,
    fits: Fits,
    /// The second list takes back what is in the first: only later ones can.
    back: bool,
    items: Vec<Item<'a>>,
    numbers: Vec<String>,
    parties: Vec<Party>,
    /// By number.
    holders: Vec<Holders>,
    steps: u64,
    /// What is certain, and whether it is only a part of what is asked for.
    settled: Vec<(Way, bool)>,
    out: Outcome,
}

/// Puts two lists together: the first is what you expect, the second what came.
///
/// The order the entries come in does not matter, and nothing uncertain is ever decided.
pub fn reconcile(left: &[Entry], right: &[Entry], rules: &Rules) -> Result<Outcome, Error> {
    let terms = check_rules(rules)?;
    check_list(Side::Left, left, rules)?;
    check_list(Side::Right, right, rules)?;
    let all = left.iter().enumerate().map(|(n, e)| (Side::Left, n, e));
    let all = all.chain(right.iter().enumerate().map(|(n, e)| (Side::Right, n, e)));
    let mut currencies = Map::default();
    let fits = Fits::new(&terms, rules.difference, &mut currencies, false);
    let mut work = Work::new(all.collect(), currencies, fits, rules)?;
    work.run();
    Ok(work.finish())
}

/// Finds what was taken back, in one list: a payment that was returned, a booking that was reversed, money given back. `left` in the outcome are the earlier ones, `right` those with [`Entry::back`] that take them back; amounts are compared with the sign turned.
///
/// It goes by the same rules as [`reconcile`], and what takes something back never comes before it. Of [`Rules::fees`] it is looked at whether they were taken on top.
pub fn returned(list: &[Entry], rules: &Rules) -> Result<Outcome, Error> {
    let terms = check_rules(rules)?;
    check_list(Side::Left, list, rules)?;
    let all = list.iter().enumerate();
    let all = all.map(|(n, e)| (if e.back { Side::Right } else { Side::Left }, n, e));
    let mut currencies = Map::default();
    let fits = Fits::new(&terms, rules.difference, &mut currencies, true);
    let mut work = Work::new(all.collect(), currencies, fits, rules)?;
    work.back = true;
    for item in &mut work.items {
        if item.side == Side::Right {
            item.money.amount = -item.money.amount;
            if let Some(more) = &mut item.money.more {
                more.also.iter_mut().for_each(|(_, a)| *a = -*a);
            }
        }
    }
    work.run();
    Ok(work.finish())
}

fn other(side: Side) -> Side {
    if side == Side::Left {
        Side::Right
    } else {
        Side::Left
    }
}

impl<'a> Work<'a> {
    fn new<'t>(
        mut order: Vec<(Side, usize, &'a Entry)>,
        mut currencies: Map<&'t str, u32>,
        fits: Option<Fits>,
        rules: &'a Rules,
    ) -> Result<Self, Error>
    where
        'a: 't,
    {
        // By what they say: so the order they came in is forgotten.
        order.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.2.cmp(b.2)));
        let mut places: Map<String, u32> = Map::default();
        let mut parties: Vec<Party> = Vec::new();
        let mut alike: Map<String, u32> = Map::default();
        let mut keys = Keys::new();
        let mut items: Vec<Item<'a>> = Vec::with_capacity(order.len());
        let mut place = |currency: &'a str| {
            let next = currencies.len() as u32;
            *currencies.entry(currency).or_insert(next)
        };
        for (side, from, entry) in order {
            let mut own: Vec<u32> = entry.numbers.iter().filter_map(|n| keys.add(n)).collect();
            own.sort_unstable();
            own.dedup();
            let mut whom = Vec::new();
            for party in &entry.parties {
                let key = key(party);
                if key.is_empty() {
                    continue;
                }
                let next = parties.len() as u32;
                let place = *places.entry(key).or_insert(next);
                if place == next {
                    let name = Name::new(party).map(|n| n.key());
                    let alike = name.map(|n| *alike.entry(n).or_insert(next));
                    parties.push(Party {
                        written: party.trim().to_owned(),
                        alike,
                    });
                }
                whom.push(place);
            }
            whom.sort_unstable();
            whom.dedup();
            let has_more = !entry.discounts.is_empty() || !entry.also.is_empty();
            let more = has_more.then(|| {
                let discounts = entry.discounts.iter().map(|d| (days(d.until), d.amount));
                let also = entry.also.iter().map(|(a, c)| (place(c), *a));
                Box::new(More {
                    discounts: discounts.collect(),
                    also: also.collect(),
                })
            });
            items.push(Item {
                from,
                side,
                entry,
                money: Money {
                    amount: entry.amount,
                    currency: place(&entry.currency),
                    day: days(entry.date),
                    more,
                },
                own: own.into(),
                named: Few::default(),
                parties: whom.into(),
                state: State::Open,
            });
        }
        for item in &mut items {
            let mut named = Vec::new();
            for text in &item.entry.texts {
                keys.find(text, rules.least, &mut named);
            }
            named.sort_unstable();
            named.dedup();
            named.retain(|n| item.own.binary_search(n).is_err());
            item.named = named.into();
        }
        let mut holders: Vec<Holders> = Vec::new();
        holders.resize_with(keys.written.len(), Holders::default);
        for (n, item) in items.iter().enumerate() {
            for number in item.own.iter() {
                if let Some(h) = holders.get_mut(*number as usize) {
                    h.own.of_mut(item.side).push(n as u32);
                }
            }
            for number in item.named.iter() {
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
        Ok(Self {
            rules,
            fits: fits.ok_or(Error::BadRules("rates"))?,
            back: false,
            items,
            numbers: keys.written,
            parties,
            holders,
            steps: rules.steps,
            settled: Vec::new(),
            out: Outcome::default(),
        })
    }

    fn run(&mut self) {
        self.certain(Level::Exact);
        let is_discount = |i: &Item<'_>| {
            i.money
                .more
                .as_ref()
                .is_some_and(|m| !m.discounts.is_empty())
        };
        if self.fits.has_fees() || self.items.iter().any(is_discount) {
            self.certain(Level::Usual);
        }
        if self.fits.is_near() {
            self.certain(Level::Near);
        }
        self.partly();
        if self.rules.partial {
            self.partial();
        }
        self.numbers_only();
        if self.rules.party {
            self.by_party();
        }
        self.no_numbers();
    }

    fn item(&self, n: u32) -> &Item<'a> {
        // Every number of an item comes from the list itself.
        #[allow(clippy::indexing_slicing, reason = "see above")]
        &self.items[n as usize]
    }

    fn amount(&self, n: u32) -> i64 {
        self.item(n).amount()
    }

    fn is_open(&self, n: u32) -> bool {
        self.item(n).state == State::Open
    }

    fn count(&self) -> u32 {
        self.items.len() as u32
    }

    /// Takes so many of the steps that are left. None if there are not so many.
    fn spend(&mut self, count: usize) -> Option<()> {
        let left = self.steps.checked_sub(count as u64);
        self.steps = left.unwrap_or(0);
        self.out.cut |= left.is_none();
        left.map(|_| ())
    }

    /// Whether one can take back the other, if it is about that.
    fn in_time(&self, a: &Item<'_>, b: &Item<'_>) -> bool {
        !self.back
            || if a.side == Side::Left {
                a.day() <= b.day()
            } else {
                b.day() <= a.day()
            }
    }

    /// Those on the other side that share a number with it, unless they are settled: with a number of its own, or one of theirs that its texts name. None if there are more than the steps that are left.
    fn linked(&mut self, n: u32) -> Option<Vec<u32>> {
        let item = self.item(n);
        let other = other(item.side);
        let mut all: Vec<u32> = Vec::new();
        let holders = |number: &u32| self.holders.get(*number as usize);
        for h in item.own.iter().filter_map(holders) {
            all.extend(h.own.of(other).iter());
            all.extend(h.named.of(other).iter());
        }
        for h in item.named.iter().filter_map(holders) {
            all.extend(h.own.of(other).iter());
        }
        all.retain(|n| {
            let one = self.item(*n);
            one.state != State::Settled
                && (one.money.currency == item.money.currency
                    || self.fits.comparable(&item.money, &one.money))
                && self.in_time(item, one)
        });
        all.sort_unstable();
        all.dedup();
        self.spend(all.len())?;
        Some(all)
    }

    /// Whether one and all of these agree together.
    fn agree(&self, one: u32, many: &[u32], level: Level) -> bool {
        let item = self.item(one);
        let currency = item.money.currency;
        if item.amount() == 0 || !many.iter().all(|o| self.is_open(*o)) {
            return false;
        }
        if many
            .iter()
            .any(|o| self.item(*o).money.currency != currency)
        {
            return false;
        }
        let whole: i64 = many.iter().map(|o| self.amount(*o)).sum();
        if level == Level::Exact {
            return whole == item.amount();
        }
        let all: Vec<&Money> = many.iter().map(|o| &self.item(*o).money).collect();
        let fit = self.fits.sum(&item.money, &all, item.side == Side::Left);
        level == Level::Usual && fit.is_some()
    }

    /// Pairs, and one with all that have its number, that agree and go no other way. What is settled may make others certain: as long as that goes on.
    fn certain(&mut self, level: Level) {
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
                            .get(n as usize)
                            .is_some_and(|i| i.state != State::Settled)
                    });
                }
            }
            let mut ways: Vec<Way> = Vec::new();
            let mut groups = Groups::new(self.items.len());
            // If they agree only by a rule, others with the number that do not fit speak against it.
            let mut against: Vec<u32> = Vec::new();
            let owed = if level == Level::Exact {
                Map::default()
            } else {
                self.by_amount(Side::Left)
            };
            for n in 0..self.count() {
                if !self.is_open(n) {
                    continue;
                }
                // Half of the ways are none: one of the others may speak against what seems certain.
                let Some(linked) = self.linked(n) else {
                    return;
                };
                let item = self.item(n);
                let mut fitting = 0;
                for other in &linked {
                    let one = self.item(*other);
                    let (left, right) = if item.side == Side::Left {
                        (item, one)
                    } else if level == Level::Exact {
                        break;
                    } else {
                        (one, item)
                    };
                    if one.state != State::Open
                        || self.fits.pair(&left.money, &right.money, level).is_none()
                    {
                        continue;
                    }
                    fitting += 1;
                    if item.side == Side::Left {
                        groups.join(n, *other);
                        ways.push(Way::new(Side::Left, n, vec![*other]));
                    }
                }
                // All together; those that somebody has to decide about are not to be counted on.
                if linked.len() > 1 && self.agree(n, &linked, level) {
                    linked.iter().for_each(|o| groups.join(n, *o));
                    ways.push(Way::new(item.side, n, linked));
                } else if level != Level::Exact && linked.len() > 1 && fitting < linked.len() {
                    against.push(n);
                }
                let item = self.item(n);
                if level != Level::Exact
                    && item.side == Side::Right
                    && self.is_elsewhere(u32::MAX, item, &owed)
                {
                    against.push(n);
                }
                if ways.len() > WAYS {
                    self.out.cut = true;
                    return;
                }
            }
            let mut against: Vec<u32> = against.iter().map(|n| groups.of(*n)).collect();
            against.sort_unstable();
            if !self.settle(ways, &mut groups, &against) {
                return;
            }
        }
    }

    /// Settles each group that goes only one way, and hands the others over; those with something against them are left as they are. Whether anything was settled.
    fn settle(&mut self, mut ways: Vec<Way>, groups: &mut Groups, against: &[u32]) -> bool {
        ways.sort_unstable();
        ways.dedup();
        let mut settled = false;
        for (group, ways) in by_group(ways, groups) {
            let against = against.binary_search(&group).is_ok();
            if ways.len() == 1 {
                for way in ways.into_iter().filter(|_| !against) {
                    self.settled(way, false);
                    settled = true;
                }
                continue;
            }
            // As many alike on both sides, each fitting each: whichever goes with which, together they are right.
            let mut left: Vec<u32> = ways.iter().flat_map(|w| w.left.iter().copied()).collect();
            let mut right: Vec<u32> = ways.iter().flat_map(|w| w.right.iter().copied()).collect();
            for list in [&mut left, &mut right] {
                list.sort_unstable();
                list.dedup();
            }
            let pairs = ways.iter().all(|w| w.left.len() == 1 && w.right.len() == 1);
            let each = pairs && left.len() == right.len() && ways.len() == left.len() * right.len();
            if each && !against {
                let (left, right) = (left.into(), right.into());
                self.settled(Way { left, right }, false);
                settled = true;
            } else {
                self.unsure(Doubt::Several, ways, false);
            }
        }
        settled
    }

    fn settled(&mut self, way: Way, in_part: bool) {
        self.mark(&way, State::Settled);
        self.settled.push((way, in_part));
    }

    /// One with some of those that have its number.
    fn partly(&mut self) {
        let mut ways: Vec<Way> = Vec::new();
        let mut groups = Groups::new(self.items.len());
        let mut cut: Vec<u32> = Vec::new();
        for n in 0..self.count() {
            if !self.is_open(n) || self.amount(n) == 0 {
                continue;
            }
            let Some(mut linked) = self.linked(n) else {
                break;
            };
            let currency = self.item(n).money.currency;
            linked.retain(|o| {
                let one = self.item(*o);
                one.state == State::Open && one.amount() != 0 && one.money.currency == currency
            });
            if linked.len() < 2 || linked.len() > self.rules.among {
                continue;
            }
            self.some_of(n, linked, &mut ways, &mut groups, &mut cut);
        }
        self.hand_over(Doubt::Part, ways, &mut groups, &cut);
    }

    /// One with those of these that make its amount, in all ways.
    fn some_of(
        &mut self,
        n: u32,
        mut from: Vec<u32>,
        ways: &mut Vec<Way>,
        groups: &mut Groups,
        cut: &mut Vec<u32>,
    ) {
        from.sort_by_key(|n| Reverse(self.amount(*n)));
        let amounts = from.iter().map(|n| self.amount(*n)).collect();
        let mut search = Search::new(amounts, self.rules.ways + 1, self.steps);
        let whole = search.from(0, self.amount(n), self.rules.parts);
        self.steps = search.steps;
        self.out.cut |= search.steps == 0;
        if !whole && !search.found.is_empty() {
            cut.push(n);
        }
        for places in &search.found {
            let parts = places.iter().filter_map(|p| from.get(*p));
            let mut parts: Vec<u32> = parts.copied().collect();
            parts.sort_unstable();
            parts.iter().for_each(|o| groups.join(n, *o));
            ways.push(Way::new(self.item(n).side, n, parts));
        }
    }

    fn hand_over(&mut self, doubt: Doubt, mut ways: Vec<Way>, groups: &mut Groups, cut: &[u32]) {
        ways.sort_unstable();
        ways.dedup();
        let mut cut: Vec<u32> = cut.iter().map(|n| groups.of(*n)).collect();
        cut.sort_unstable();
        for (group, ways) in by_group(ways, groups) {
            self.unsure(doubt, ways, cut.binary_search(&group).is_ok());
        }
    }

    /// What is paid in part, where that is certain by the rules: one of the first list, and everything that has to do with it says so and is less.
    fn partial(&mut self) {
        let owed = self.by_amount(Side::Left);
        for n in 0..self.count() {
            let item = self.item(n);
            if item.state != State::Open || item.side != Side::Left || item.amount() == 0 {
                continue;
            }
            let Some(linked) = self.linked(n) else {
                return;
            };
            let item = self.item(n);
            let fits = |o: &u32| {
                let one = self.item(*o);
                // It names nothing else, not even something that is paid already.
                let only = |list: &[u32]| {
                    list.iter().all(|number| {
                        item.own.binary_search(number).is_ok()
                            || item.named.binary_search(number).is_ok()
                    })
                };
                one.state == State::Open
                    && one.money.currency == item.money.currency
                    && one.amount().signum() == item.amount().signum()
                    && only(&one.named)
                    && !self.for_another(item, one)
                    && !self.is_somebody_else(item, one)
                    && !self.is_elsewhere(n, one, &owed)
            };
            let paid: i64 = linked.iter().map(|o| self.amount(*o)).sum();
            if linked.is_empty()
                || !linked.iter().all(fits)
                || paid.unsigned_abs() >= item.amount().unsigned_abs()
            {
                continue;
            }
            // Nor does it belong to anything else by its own numbers.
            let way = Way::new(Side::Left, n, linked);
            let theirs = way.right.clone();
            let mut alone = theirs
                .iter()
                .map(|o| self.linked(*o).is_some_and(|l| l == [n]));
            if alone.all(|a| a) {
                self.settled(way, true);
            }
        }
    }

    /// What shares a number and does not agree, or only all together.
    fn numbers_only(&mut self) {
        // Those of one currency first; then what is in another one.
        for abroad in [false, true] {
            let mut groups = Groups::new(self.items.len());
            let mut any = false;
            for h in &self.holders {
                let open = |list: &[u32]| -> Vec<u32> {
                    list.iter().copied().filter(|n| self.is_open(*n)).collect()
                };
                let (left, right) = (open(&h.own.left), open(&h.own.right));
                let (named_left, named_right) = (open(&h.named.left), open(&h.named.right));
                // Whoever it belongs to, with all on the other side.
                let mut join = |own: &[u32], others: [&[u32]; 2]| {
                    for (n, one) in own.iter().enumerate() {
                        let item = self.item(*one);
                        let is_same = |o: &&u32| {
                            let other = self.item(**o);
                            abroad || other.money.currency == item.money.currency
                        };
                        // Whatever the first of a currency has, the others of it have, too.
                        if own.iter().take(n).any(|o| is_same(&o)) {
                            continue;
                        }
                        let mut with = others.into_iter().flatten().filter(is_same).peekable();
                        if with.peek().is_some() {
                            any = true;
                            with.for_each(|o| groups.join(*one, *o));
                            own.iter()
                                .filter(is_same)
                                .for_each(|o| groups.join(*one, *o));
                        }
                    }
                };
                join(&left, [&right, &named_right]);
                join(&right, [&left, &named_left]);
            }
            if !any {
                continue;
            }
            let mut all: Map<u32, Way> = Map::default();
            for n in 0..self.count() {
                if self.is_open(n) {
                    let way = all.entry(groups.of(n)).or_default();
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
                .map(|w| self.only_in_time(w))
                .filter(|w| !w.left.is_empty() && !w.right.is_empty())
                .collect();
            all.sort_unstable();
            let doubts = all.iter().map(|way| match self.explained(way, false).0 {
                Some(0) => Doubt::Group,
                Some(_) => Doubt::Amount,
                None => Doubt::Currency,
            });
            let doubts: Vec<Doubt> = doubts.collect();
            for way in &all {
                self.mark(way, State::Unsure);
            }
            // What is left of the first list may be what was meant, if the number is wrong.
            let owed = if doubts.contains(&Doubt::Amount) {
                self.by_amount(Side::Left)
            } else {
                Map::default()
            };
            for (way, doubt) in all.into_iter().zip(doubts) {
                let (mut ways, mut more) = (vec![way.clone()], false);
                if doubt == Doubt::Amount {
                    for n in way.right.iter().copied() {
                        if ways.len() > self.rules.ways {
                            more = true;
                            break;
                        }
                        let (others, are_more) = self.elsewhere(u32::MAX, self.item(n), &owed);
                        more |= are_more;
                        let others = others.into_iter();
                        ways.extend(others.map(|o| Way::new(Side::Left, o, vec![n])));
                    }
                }
                self.unsure(doubt, ways, more);
            }
        }
    }

    /// Without what takes back something before it was there, if it is about that.
    fn only_in_time(&self, mut way: Way) -> Way {
        if self.back {
            let day = |n: &u32| self.item(*n).day();
            let first = way.left.iter().map(day).min();
            way.right.retain(|n| Some(day(&n)) >= first);
            let last = way.right.iter().map(day).max();
            way.left.retain(|n| Some(day(&n)) <= last);
        }
        way
    }

    /// Whom an entry is with: as it is written, or by a name that means the same.
    fn whom(&self, item: &Item<'_>, alike: bool) -> impl Iterator<Item = u32> {
        let all = item.parties.iter().filter_map(move |p| {
            let party = self.parties.get(*p as usize)?;
            // 0 is anybody.
            if alike {
                Some(party.alike? * 2 + 2)
            } else {
                Some(p * 2 + 1)
            }
        });
        all.collect::<Vec<_>>().into_iter()
    }

    /// The open ones of a side, by currency, whom they are with, and amount.
    fn by_amount(&self, side: Side) -> Owed {
        let mut all = Owed::default();
        for n in 0..self.count() {
            let item = self.item(n);
            if item.state != State::Open || item.amount() == 0 || item.side != side {
                continue;
            }
            let own = [(item.money.currency, item.amount())];
            for (currency, amount) in own.into_iter().chain(item.money.also().iter().copied()) {
                let whom = self
                    .whom(item, false)
                    .chain(self.whom(item, true))
                    .chain([0]);
                for party in whom {
                    let list = all.entry((currency, party, amount)).or_default();
                    // Two of its names may be alike.
                    if list.last().is_none_or(|(_, last)| *last != n) {
                        list.push((item.day(), n));
                    }
                }
            }
        }
        for list in all.values_mut() {
            list.sort_unstable();
        }
        all
    }

    /// Whether the one of the second list says that it is for something else.
    fn for_another(&self, left: &Item<'_>, right: &Item<'_>) -> bool {
        let said = || right.entry.texts.iter().chain(&right.entry.numbers);
        let mut own = left.entry.numbers.iter();
        own.any(|number| said().any(|text| names_another(number, text)))
    }

    /// Others of the first list that are of the same party and amount as this one of the second: perhaps the number is wrong. As many as are listed, and whether there may be more.
    fn elsewhere(&self, than: u32, right: &Item<'_>, owed: &Owed) -> (Vec<u32>, bool) {
        let whom = self.whom(right, false).chain(self.whom(right, true));
        let mut all = Vec::new();
        for party in whom {
            let place = (right.money.currency, party, right.amount());
            let list = owed.get(&place).into_iter().flatten();
            // In the order of the days: what comes later is never taken back.
            let list = list.take_while(|(day, _)| !self.back || *day <= right.day());
            for (tried, (_, n)) in list.enumerate() {
                if tried == TRIED || all.len() > self.rules.ways {
                    return (all, true);
                }
                if *n != than && self.is_open(*n) && !all.contains(n) {
                    all.push(*n);
                }
            }
        }
        (all, false)
    }

    /// Whether there are such.
    fn is_elsewhere(&self, than: u32, right: &Item<'_>, owed: &Owed) -> bool {
        self.elsewhere(than, right, owed) != (Vec::new(), false)
    }

    /// Whether both have names, and none is like one of the other.
    fn is_somebody_else(&self, a: &Item<'_>, b: &Item<'_>) -> bool {
        let has_name = |item: &Item<'_>| self.whom(item, true).next().is_some();
        has_name(a)
            && has_name(b)
            && !a.parties.iter().any(|p| b.parties.contains(p))
            && Names::default().best(&self.parties, &a.parties, &b.parties) < ALIKE
    }

    /// What has no number, but the same party and amount and nothing else that could be meant, where that is certain by the rules.
    fn by_party(&mut self) {
        let sides = Both {
            left: self.by_amount(Side::Left),
            right: self.by_amount(Side::Right),
        };
        // Those that wait for somebody to decide could be meant, too.
        let mut waiting: Map<(u32, u32, i64), ()> = Map::default();
        for item in self.items.iter().filter(|i| i.state == State::Unsure) {
            for party in self.whom(item, false).chain(self.whom(item, true)) {
                waiting.insert((item.money.currency, party, item.amount()), ());
            }
        }
        for n in 0..self.count() {
            let item = self.item(n);
            if item.state != State::Open || item.side != Side::Left || item.amount() == 0 {
                continue;
            }
            // Whoever it could be, written alike or nearly so, whenever it was; None if that is not one alone.
            let could = |item: &Item<'_>, side| -> Option<u32> {
                let mut only = None;
                for party in self.whom(item, false).chain(self.whom(item, true)) {
                    let place = (item.money.currency, party, item.amount());
                    if waiting.contains_key(&place) {
                        return None;
                    }
                    for (_, n) in sides.of(side).get(&place).into_iter().flatten() {
                        if *only.get_or_insert(*n) != *n {
                            return None;
                        }
                    }
                }
                only
            };
            let Some(only) = could(item, Side::Right) else {
                continue;
            };
            let Some(one) = self.items.get(only as usize) else {
                continue;
            };
            let same = item.parties.iter().any(|p| one.parties.contains(p));
            if same
                && item.money.currency == one.money.currency
                && could(one, Side::Left) == Some(n)
                && one.day().abs_diff(item.day()) <= self.rules.days
                && self.in_time(item, one)
                && !self.for_another(item, one)
            {
                self.settled(Way::new(Side::Left, n, vec![only]), false);
            }
        }
    }

    /// The same amount within some days, or one party whose entries add up.
    fn no_numbers(&mut self) {
        let right = self.by_amount(Side::Right);
        let mut whose: Map<(u32, u32, Side), Vec<(i32, u32)>> = Map::default();
        for n in 0..self.count() {
            let item = self.item(n);
            if item.state != State::Open || item.amount() == 0 {
                continue;
            }
            for party in self.whom(item, false).chain(self.whom(item, true)) {
                whose
                    .entry((item.money.currency, party, item.side))
                    .or_default()
                    .push((item.day(), n));
            }
        }
        for list in whose.values_mut() {
            list.sort_unstable();
        }
        let mut ways: Vec<Way> = Vec::new();
        let mut groups = Groups::new(self.items.len());
        let mut cut: Vec<u32> = Vec::new();
        let mut has_pair = vec![false; self.items.len()];
        let mut names = Names::default();
        let reach = i32::try_from(self.rules.days)
            .unwrap_or(i32::MAX / 4)
            .min(i32::MAX / 4);
        for n in 0..self.count() {
            let item = self.item(n);
            if item.state != State::Open || item.side != Side::Left || item.amount() == 0 {
                continue;
            }
            let (near, more) = self.near(n, &right, reach, &mut names);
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
                ways.push(Way::new(Side::Left, n, vec![other]));
            }
        }
        for n in 0..self.count() {
            let item = self.item(n);
            let alone = !has_pair.get(n as usize).copied().unwrap_or(true);
            if item.state != State::Open || item.amount() == 0 || !alone || self.steps == 0 {
                continue;
            }
            let mut from: Vec<u32> = Vec::new();
            for party in self.whom(item, false).chain(self.whom(item, true)) {
                let theirs = whose.get(&(item.money.currency, party, other(item.side)));
                from.extend(within(theirs, item.day(), reach).iter().map(|(_, n)| n));
            }
            if self.spend(from.len()).is_none() {
                break;
            }
            let item = self.item(n);
            from.retain(|o| {
                !has_pair.get(*o as usize).copied().unwrap_or(true)
                    && self.in_time(item, self.item(*o))
            });
            from.sort_unstable();
            from.dedup();
            if from.len() < 2 || from.len() > self.rules.among {
                continue;
            }
            self.some_of(n, from, &mut ways, &mut groups, &mut cut);
        }
        self.hand_over(Doubt::NoNumber, ways, &mut groups, &cut);
    }

    /// Those that could be meant by one of the first list, and whether there are more. The same party goes first, then one of nearly the same name, then a usual difference with one of these; whoever has one that fits does not go with strangers.
    fn near(
        &mut self,
        n: u32,
        right: &Map<Place, Vec<(i32, u32)>>,
        reach: i32,
        names: &mut Names,
    ) -> (Vec<u32>, bool) {
        let item = self.item(n);
        let (currency, day, most) = (item.money.currency, item.day(), self.rules.ways);
        let mut near = Vec::new();
        let mut more = false;
        let mut amounts = vec![item.amount()];
        amounts.extend(self.fits.usual(&item.money));
        for (usual, amounts) in [(false, amounts.get(..1)), (true, amounts.get(1..))] {
            for alike in [false, true] {
                for party in self.whom(item, alike) {
                    for amount in amounts.unwrap_or_default() {
                        let list = right.get(&(currency, party, *amount));
                        more |= nearest(list, day, reach, most, &mut near);
                    }
                }
                near.retain(|o| {
                    let one = self.item(*o);
                    let fits = || self.fits.pair(&item.money, &one.money, Level::Usual);
                    self.in_time(item, one) && (!usual || fits().is_some())
                });
                if !near.is_empty() {
                    near.sort_unstable();
                    near.dedup();
                    return (near, more);
                }
            }
        }
        // Strangers: those of them whose name is at least like it, if there are any.
        let list = right.get(&(currency, 0, item.amount()));
        more = nearest(list, day, reach, most.saturating_mul(STRANGERS), &mut near);
        near.retain(|o| self.in_time(item, self.item(*o)));
        if near.len() > 1 && self.spend(near.len() * NAMES).is_some() {
            let item = self.item(n);
            let like = |o: &u32| {
                let one = self.item(*o);
                names.best(&self.parties, &item.parties, &one.parties) >= ALIKE
            };
            let alike: Vec<u32> = near.iter().copied().filter(like).collect();
            if !alike.is_empty() {
                near = alike;
                more = false;
            }
        }
        more |= near.len() > most;
        near.truncate(most);
        near.sort_unstable();
        (near, more)
    }

    fn mark(&mut self, way: &Way, state: State) {
        for n in way.all() {
            if let Some(item) = self.items.get_mut(n as usize) {
                item.state = state;
            }
        }
    }

    fn explained(&self, way: &Way, sure: bool) -> (Option<i64>, Vec<(Kind, i64)>) {
        let money =
            |list: &[u32]| -> Vec<&Money> { list.iter().map(|n| &self.item(*n).money).collect() };
        self.fits
            .explain(&money(&way.left), &money(&way.right), sure)
    }

    /// What two sides have in common.
    fn common(&self, way: &Way, of: impl for<'i> Fn(&'i Item<'a>) -> [&'i [u32]; 2]) -> Vec<u32> {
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

    /// A way as it is told to others; names that are only like each other if it is not `sure`: what a number says does not need them.
    fn told(&self, way: &Way, sure: bool) -> Match {
        let from = |list: &[u32]| {
            let mut all: Vec<usize> = list.iter().map(|n| self.item(*n).from).collect();
            all.sort_unstable();
            all
        };
        let sorted = |mut all: Vec<String>| {
            all.sort_unstable();
            all
        };
        let numbers = self.common(way, |i| [&i.own, &i.named]);
        let numbers = numbers.iter().filter_map(|n| self.numbers.get(*n as usize));
        let parties = self.common(way, |i| [&i.parties, &[]]);
        let common = parties.iter().filter_map(|n| self.parties.get(*n as usize));
        let days = || way.all().map(|n| self.item(n).day());
        let (first, last) = (days().min().unwrap_or(0), days().max().unwrap_or(0));
        let (difference, why) = self.explained(way, sure);
        Match {
            left: from(&way.left),
            right: from(&way.right),
            numbers: sorted(numbers.cloned().collect()),
            names: if common.clone().any(|p| p.alike.is_some()) {
                Vec::new()
            } else {
                self.names(way, sure)
            },
            parties: sorted(common.map(|p| p.written.clone()).collect()),
            days: last.abs_diff(first),
            difference,
            why,
        }
    }

    /// Names on both sides that may mean the same.
    fn names(&self, way: &Way, sure: bool) -> Vec<(String, String)> {
        let of = |list: &[u32]| {
            let all = list.iter().flat_map(|n| self.item(*n).parties.iter());
            let mut all: Vec<&Party> = all
                .filter_map(|p| self.parties.get(*p as usize))
                .filter(|p| p.alike.is_some())
                .collect();
            all.sort_by(|a, b| (a.alike, &a.written).cmp(&(b.alike, &b.written)));
            all.dedup_by_key(|p| p.alike);
            all
        };
        let (left, right) = (of(&way.left), of(&way.right));
        let written = |a: &Party, b: &Party| (a.written.clone(), b.written.clone());
        let mut out: Vec<(String, String)> = left
            .iter()
            .filter_map(|a| {
                let place = right.binary_search_by_key(&a.alike, |b| b.alike).ok()?;
                right.get(place).map(|b| written(a, b))
            })
            .collect();
        // Every name with every other is only worth it for a few.
        if out.is_empty() && !sure && left.len() * right.len() <= 100 {
            for a in &left {
                for b in &right {
                    if crate::names::alike(&a.written, &b.written) >= ALIKE {
                        out.push(written(a, b));
                    }
                }
            }
        }
        out.sort_unstable();
        out
    }

    fn unsure(&mut self, doubt: Doubt, ways: Vec<Way>, more: bool) {
        for way in &ways {
            self.mark(way, State::Unsure);
        }
        let most = self.rules.ways;
        let mut told: Vec<(Match, bool, Way)> = Vec::new();
        // The best of very many need not all be told.
        for way in ways.iter().take(most.saturating_mul(20)) {
            let another =
                if let ([left], [right], Doubt::NoNumber) = (&*way.left, &*way.right, doubt) {
                    self.for_another(self.item(*left), self.item(*right))
                } else {
                    false
                };
            told.push((self.told(way, false), another, way.clone()));
        }
        told.sort_by(|(a, one, x), (b, two, y)| {
            let rank = |m: &Match, another: bool| {
                (
                    Reverse(m.numbers.len()),
                    another,
                    Reverse(m.parties.len()),
                    Reverse(m.names.len()),
                    m.left.len() + m.right.len(),
                    m.days,
                )
            };
            rank(a, *one).cmp(&rank(b, *two)).then_with(|| x.cmp(y))
        });
        told.truncate(most);
        self.out.unsure.push(Unsure {
            doubt,
            more: more || ways.len() > most,
            ways: told.into_iter().map(|(m, _, _)| m).collect(),
        });
    }

    fn finish(mut self) -> Outcome {
        // Only now what is told of them, with what is no longer needed out of the way.
        self.holders = Vec::new();
        let settled = std::mem::take(&mut self.settled);
        self.out.matched.reserve_exact(settled.len());
        for (way, in_part) in settled {
            let mut found = self.told(&way, true);
            if let (true, Some(rest)) = (in_part, found.difference) {
                found.why = vec![(Kind::Part, rest)];
            }
            self.out.matched.push(found);
        }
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

/// Currency, whom it is with or 0 for anybody, amount.
type Place = (u32, u32, i64);

/// By that, the day and the place of each, in the order of the days.
type Owed = Map<Place, Vec<(i32, u32)>>;

/// Names taken apart, each once.
#[derive(Default)]
struct Names(Map<u32, Option<Name>>);

impl Names {
    /// How alike the most alike names of two are.
    fn best(&mut self, parties: &[Party], a: &[u32], b: &[u32]) -> u8 {
        for p in a.iter().chain(b) {
            self.0.entry(*p).or_insert_with(|| {
                let party = parties.get(*p as usize).filter(|p| p.alike.is_some());
                party.and_then(|p| Name::new(&p.written))
            });
        }
        let of = |p: &u32| self.0.get(p).and_then(Option::as_ref);
        let all = a.iter().filter_map(of);
        let all = all.flat_map(|x| b.iter().filter_map(of).map(move |y| x.alike(y)));
        all.max().unwrap_or(0)
    }
}

/// Days since a day long ago.
pub(crate) fn days(date: Date) -> i32 {
    let since = date.since(Date::ZERO).map(|s| s.get_days());
    since.unwrap_or(0)
}

/// The ways that share entries, together, each with what stands for its group.
fn by_group(ways: Vec<Way>, groups: &mut Groups) -> Vec<(u32, Vec<Way>)> {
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
    out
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
