//! Whether two amounts agree, and if they do not, of what the difference is made.

use crate::decimal::{Decimal, round};
use crate::entry::{Kind, Terms};
use crate::keys::Map;
use crate::money::decimals;

/// Where a rule is needed so that they agree.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Level {
    /// To the last unit.
    Exact,
    /// By a discount or a fee, to the last unit.
    Usual,
    /// As near as the rules allow.
    Near,
}

/// An amount and what is known of it.
pub(crate) struct Money {
    pub amount: i64,
    pub currency: u32,
    pub day: i32,
    /// Only a few have it.
    pub more: Option<Box<More>>,
}

#[derive(Default)]
pub(crate) struct More {
    /// Until when, and how much less.
    pub discounts: Vec<(i32, i64)>,
    pub also: Vec<(u32, i64)>,
}

impl Money {
    fn discounts(&self) -> &[(i32, i64)] {
        self.more.as_ref().map_or(&[], |m| &m.discounts)
    }

    pub fn also(&self) -> &[(u32, i64)] {
        self.more.as_ref().map_or(&[], |m| &m.also)
    }

    /// The largest discount that may still be taken on this day.
    fn discount(&self, day: i32) -> i64 {
        let open = self.discounts().iter().filter(|(until, _)| day <= *until);
        open.map(|(_, less)| *less).max().unwrap_or(0)
    }
}

/// How two sides agree: the second less the first, and why.
#[derive(Clone, Default)]
pub(crate) struct Fit {
    pub difference: i64,
    pub why: Vec<(Kind, i64)>,
}

/// What makes an amount less, or more: a discount and a fee, as they count in a difference.
#[derive(Clone, Copy, Default)]
struct Net {
    discount: i64,
    fee: i64,
}

impl Net {
    fn by(&self) -> i64 {
        self.discount + self.fee
    }

    /// Of what a difference is made; `rest` is what the remainder is called.
    fn fit(&self, difference: i64, rest: Kind) -> Fit {
        let all = [
            (Kind::Discount, self.discount),
            (Kind::Fee, self.fee),
            (rest, difference - self.by()),
        ];
        Fit {
            difference,
            why: all.into_iter().filter(|(_, d)| *d != 0).collect(),
        }
    }
}

/// Which discount and fee are looked at, for each of several alike.
#[derive(Clone, Copy)]
struct Term<'a> {
    /// The largest that is open.
    discount: bool,
    /// So much for each, a share, how it is rounded, and which way it goes for money that goes the other way.
    fee: Option<(i64, &'a Decimal, Rounding, i64)>,
}

/// What the rules say about amounts.
pub(crate) struct Fits {
    /// By currency: for each payment, and the share of 100.
    fees: Vec<(u32, i64, Decimal)>,
    /// What one of the first currency is in the second, and how far off it may be.
    rates: Map<(u32, u32), (Decimal, Decimal)>,
    near: i64,
    /// Digits behind the point, by currency.
    digits: Vec<u32>,
    /// The second list takes the first back: a fee makes it more, and there are no discounts.
    back: bool,
}

type Rounding = fn(i128, i128) -> i128;

/// How a fee is rounded: always down, always up, to the nearest.
const ROUNDINGS: [Rounding; 3] = [
    |over, under| over / under,
    |over, under| (over + under - 1) / under,
    round,
];

/// So much for each, and a share.
fn fee(amount: i64, fixed: i64, share: Decimal, by: Rounding) -> i64 {
    let size = i128::from(amount.unsigned_abs());
    // A share of 100 is not more than all.
    i64::try_from(by(size * share.digits, 100 * share.under())).unwrap_or(0) + fixed
}

/// What a discount makes of a difference: less comes in, less goes out.
fn less(amount: i64, discount: i64) -> i64 {
    -amount.signum() * discount
}

impl Fits {
    /// None if there are two rates for the same currencies.
    pub fn new<'a>(
        terms: &Terms<'a>,
        near: i64,
        currencies: &mut Map<&'a str, u32>,
        back: bool,
    ) -> Option<Self> {
        let mut place = |currency: &'a str| {
            let next = currencies.len() as u32;
            *currencies.entry(currency).or_insert(next)
        };
        let fees = terms
            .fees
            .iter()
            .map(|(c, fixed, share)| (place(c), *fixed, *share));
        let fees = fees.collect();
        let mut rates = Map::default();
        for (from, to, rate, off) in &terms.rates {
            let (from, to) = (place(from), place(to));
            if rates.contains_key(&(to, from)) || rates.insert((from, to), (*rate, *off)).is_some()
            {
                return None;
            }
        }
        let mut digits: Vec<(u32, u32)> =
            currencies.iter().map(|(c, n)| (*n, decimals(c))).collect();
        digits.sort_unstable();
        Some(Self {
            fees,
            rates,
            near,
            digits: digits.into_iter().map(|(_, d)| d).collect(),
            back,
        })
    }

    pub fn has_fees(&self) -> bool {
        !self.fees.is_empty()
    }

    pub fn is_near(&self) -> bool {
        self.near > 0 || !self.rates.is_empty()
    }

    /// Whether amounts of these can be compared at all.
    pub fn comparable(&self, a: &Money, b: &Money) -> bool {
        let said = |a: &Money, b: &Money| a.also().iter().any(|(c, _)| *c == b.currency);
        a.currency == b.currency || said(a, b) || said(b, a) || {
            let (a, b) = (a.currency, b.currency);
            self.rates.contains_key(&(a, b)) || self.rates.contains_key(&(b, a))
        }
    }

    /// An amount in another currency by the rate given, and how far off it may be.
    fn worth(&self, amount: i64, from: u32, to: u32) -> Option<(i64, Decimal)> {
        let ten =
            |currency: u32| 10_i128.pow(self.digits.get(currency as usize).copied().unwrap_or(2));
        let amount = i128::from(amount);
        let (worth, off) = if let Some((rate, off)) = self.rates.get(&(from, to)) {
            let over = amount * rate.digits * ten(to);
            (round(over, rate.under() * ten(from)), off)
        } else {
            let (rate, off) = self.rates.get(&(to, from))?;
            let over = amount * rate.under() * ten(to);
            (round(over, rate.digits * ten(from)), off)
        };
        Some((i64::try_from(worth).ok()?, *off))
    }

    /// What could have been kept back from an amount of this currency, by each fee and way to round.
    fn kept(&self, amount: i64, currency: u32) -> impl Iterator<Item = i64> {
        let mine = self.fees.iter().filter(move |f| f.0 == currency);
        let all = mine.flat_map(move |(_, fixed, share)| {
            let each = ROUNDINGS.iter();
            each.map(move |by| fee(amount, *fixed, *share, *by))
        });
        all.filter(|f| *f > 0)
    }

    /// What may come instead of an amount in its own currency: it, less a discount, less a fee, less both. Discounts that are open on that day, or all.
    fn nets(&self, money: &Money, day: Option<i32>) -> Vec<Net> {
        let open = |(until, _): &&(i32, i64)| !self.back && day.is_none_or(|day| day <= *until);
        let discounts = money.discounts().iter().filter(open);
        let discounts = discounts.map(|(_, d)| less(money.amount, *d));
        let mut all: Vec<Net> = [0]
            .into_iter()
            .chain(discounts)
            .map(|discount| Net { discount, fee: 0 })
            .collect();
        for n in 0..all.len() {
            let Some(discount) = all.get(n).map(|n| n.discount) else {
                break;
            };
            let kept = self.kept(money.amount + discount, money.currency);
            all.extend(kept.map(|f| Net {
                discount,
                fee: self.cost(f),
            }));
        }
        // What needs the fewest reasons first.
        all.sort_by_key(|n| {
            (
                usize::from(n.discount != 0) + usize::from(n.fee != 0),
                n.fee != 0,
            )
        });
        all
    }

    /// Amounts that would agree with this one by a discount or a fee, whenever they were paid.
    pub fn usual(&self, left: &Money) -> Vec<i64> {
        let nets = self.nets(left, None);
        let mut all: Vec<i64> = nets.iter().skip(1).map(|n| left.amount + n.by()).collect();
        all.sort_unstable();
        all.dedup();
        all.retain(|a| *a != 0);
        all
    }

    /// What an amount is less each of its discounts, whenever they were open.
    pub fn discounted(&self, money: &Money) -> Vec<i64> {
        let all = money.discounts().iter().filter(|_| !self.back);
        all.map(|(_, d)| money.amount + less(money.amount, *d))
            .collect()
    }

    /// What it is less the largest that is open on that day.
    pub fn discounted_on(&self, money: &Money, day: i32) -> i64 {
        let discount = if self.back { 0 } else { money.discount(day) };
        money.amount + less(money.amount, discount)
    }

    /// What a fee makes of a difference: less comes in, more goes out. What takes something back takes it, too.
    fn cost(&self, fee: i64) -> i64 {
        if self.back { fee } else { -fee }
    }

    /// Two amounts, the first of what is asked for, the second of what was paid.
    pub fn pair(&self, left: &Money, right: &Money, level: Level) -> Option<Fit> {
        if left.currency != right.currency {
            return self.abroad(left, right, level);
        }
        let difference = right.amount - left.amount;
        if difference == 0 {
            return Some(Fit::default());
        }
        if level == Level::Exact {
            return None;
        }
        let nets = self.nets(left, Some(right.day));
        let apart = |net: &Net| (difference - net.by()).unsigned_abs();
        let net = if level == Level::Usual {
            nets.iter().find(|n| apart(n) == 0)?
        } else {
            nets.iter().min_by_key(|n| apart(n))?
        };
        if apart(net) > self.near.unsigned_abs() && apart(net) != 0 {
            return None;
        }
        Some(net.fit(difference, Kind::Small))
    }

    /// Whether somebody said how much an amount is in the currency of the other, and whether it is that. None if nobody did.
    fn said(a: &Money, b: &Money) -> Option<bool> {
        let of = |a: &Money, b: &Money| {
            let mut same = a.also().iter().filter(|(c, _)| *c == b.currency);
            // Several of one currency: before and after a fee.
            let any = same.clone().next().is_some();
            any.then(|| same.any(|(_, amount)| *amount == b.amount))
        };
        match (of(a, b), of(b, a)) {
            (None, None) => None,
            (one, two) => Some(one == Some(true) || two == Some(true)),
        }
    }

    /// The same if each of several says how much it is.
    fn each_said(one: &Money, many: &[&Money]) -> Option<bool> {
        let of = |money: &Money, n: usize| {
            let mut same = money.also().iter().filter(|(c, _)| *c == one.currency);
            same.nth(n).map(|(_, amount)| *amount)
        };
        // Those that are said at the same place: before a fee, behind it.
        let sum = |n: usize| {
            many.iter()
                .try_fold(0_i64, |sum, m| sum.checked_add(of(m, n)?))
        };
        let mut sums = (0..).map_while(sum).peekable();
        sums.peek()?;
        Some(sums.any(|sum| sum == one.amount))
    }

    fn abroad(&self, left: &Money, right: &Money, level: Level) -> Option<Fit> {
        // If it is known how much it is, and it is something else, no rate makes that good.
        if let Some(is) = Self::said(left, right) {
            return is.then(Fit::default);
        }
        if level < Level::Near {
            return None;
        }
        let nets = self.nets(left, Some(right.day));
        let nets = nets.into_iter().map(|n| vec![n]);
        let change = (left.currency, right.currency);
        self.changed(&[left.amount], nets, change, right.amount, 0)
    }

    /// Several of one currency for which so much came in another one: by the rate given, less a discount and a fee, which is that of the currency it is kept back in. Each may have been rounded by itself, `loose` units together.
    fn changed(
        &self,
        all: &[i64],
        nets: impl Iterator<Item = Vec<Net>>,
        (from, to): (u32, u32),
        came: i64,
        loose: i64,
    ) -> Option<Fit> {
        let asked: i64 = all.iter().sum();
        let there = |amount: i64| self.worth(amount, from, to);
        let back = |amount: i64| self.worth(amount, to, from).map(|w| w.0);
        let (_, off) = there(asked)?;
        let difference = back(came)? - asked;
        // To the last unit, or else what needs the fewest reasons: that comes first.
        let mut near: Option<Fit> = None;
        for nets in nets {
            let each: Vec<i64> = all.iter().zip(&nets).map(|(a, n)| a + n.by()).collect();
            let net: i64 = each.iter().sum();
            let discount: i64 = nets.iter().map(|n| n.discount).sum();
            let fee: i64 = nets.iter().map(|n| n.fee).sum();
            // Changed each by itself, or all at once.
            let one_by_one = each.iter().map(|a| there(*a).map(|w| w.0));
            let one_by_one: Vec<i64> = one_by_one.collect::<Option<_>>()?;
            let at_once = there(net)?.0;
            let mut kept = vec![0];
            if fee == 0 {
                kept.extend(self.kept(at_once, to));
                if all.len() > 1 {
                    for (_, fixed, share) in self.fees.iter().filter(|f| f.0 == to) {
                        let of = |by| {
                            one_by_one
                                .iter()
                                .map(move |a| self::fee(*a, *fixed, *share, by))
                        };
                        kept.extend(ROUNDINGS.iter().map(|by| of(*by).sum::<i64>()));
                    }
                }
            }
            for kept in kept {
                let gross = came - self.cost(kept);
                let sums = [at_once, one_by_one.iter().sum()];
                let apart = sums.iter().map(|s| (gross - s).unsigned_abs()).min();
                let rest = back(gross)? - net;
                // So much of 100 of what it is, rounded up.
                let share = i128::from(net.unsigned_abs()) * off.digits;
                let most = (share + 100 * off.under() - 1) / (100 * off.under());
                let is_near = i128::from(rest.unsigned_abs()) <= most;
                let is_exact = apart.is_some_and(|a| a <= loose.unsigned_abs());
                if !is_exact && (!is_near || near.is_some()) {
                    continue;
                }
                let kept = back(came)? - back(gross)?;
                let by = Net {
                    discount,
                    fee: fee + kept,
                };
                let fit = by.fit(difference, Kind::Rate);
                if is_exact {
                    return Some(fit);
                }
                near = Some(fit);
            }
        }
        near
    }

    /// One with several on the other side that are all of one currency: by a discount or a fee to the last unit, or in another currency by the rate given.
    pub fn sum(
        &self,
        one: &Money,
        many: &[&Money],
        one_is_left: bool,
        level: Level,
    ) -> Option<Fit> {
        let total: i64 = many.iter().map(|m| m.amount).sum();
        let currency = many.first()?.currency;
        let last = many.iter().map(|m| m.day).max()?;
        if currency != one.currency {
            let whole = Money {
                amount: total,
                currency,
                day: last,
                more: None,
            };
            if let Some(is) = Self::said(one, &whole).or_else(|| Self::each_said(one, many)) {
                return is.then(Fit::default);
            }
            if level < Level::Near {
                return None;
            }
            // Every one may have been rounded.
            let loose = i64::try_from(many.len()).ok()?;
            if one_is_left {
                let nets = self.nets(one, Some(last)).into_iter().map(|n| vec![n]);
                let change = (one.currency, currency);
                return self.changed(&[one.amount], nets, change, total, loose);
            }
            let all: Vec<i64> = many.iter().map(|m| m.amount).collect();
            let terms = self.terms(currency, many, total.signum());
            let nets = terms.into_iter().map(|t| self.each(many, one.day, t));
            return self.changed(&all, nets, (currency, one.currency), one.amount, loose);
        }
        let difference = if one_is_left {
            total - one.amount
        } else {
            one.amount - total
        };
        if difference == 0 {
            return Some(Fit::default());
        }
        if level == Level::Exact {
            return None;
        }
        if one_is_left {
            // The last payment has to be in time. What was kept back from each part nobody can tell.
            let mut open = one.discounts().iter().filter(|(until, _)| last <= *until);
            let is = !self.back && open.any(|(_, d)| less(one.amount, *d) == difference);
            return is.then(|| Fit {
                difference,
                why: vec![(Kind::Discount, difference)],
            });
        }
        let largest = many.iter().map(|m| less(m.amount, m.discount(one.day)));
        let largest: i64 = if self.back { 0 } else { largest.sum() };
        for discount in [0, largest] {
            // Kept back once from all.
            let mut kept = vec![0];
            kept.extend(self.kept(total + discount, one.currency));
            if let Some(kept) = kept
                .iter()
                .find(|f| discount + self.cost(**f) == difference)
            {
                let fee = self.cost(*kept);
                return Some(Net { discount, fee }.fit(difference, Kind::Small));
            }
            if largest == 0 {
                break;
            }
        }
        // Or from each.
        let mut terms = self.terms(currency, many, total.signum()).into_iter();
        terms.find_map(|term| {
            let nets = self.each(many, one.day, term);
            let net = nets.iter().fold(Net::default(), |sum, n| Net {
                discount: sum.discount + n.discount,
                fee: sum.fee + n.fee,
            });
            (net.by() == difference).then(|| net.fit(difference, Kind::Small))
        })
    }

    /// What may be taken off each of several of a currency. Of what goes the other way, money given back among sales, the fee is kept, too, or not taken, or given back.
    fn terms(&self, currency: u32, many: &[&Money], side: i64) -> Vec<Term<'_>> {
        let is_mixed = many.iter().any(|m| m.amount.signum() == -side);
        let ways: &[i64] = if is_mixed { &[1, 0, -1] } else { &[1] };
        let mut out = Vec::new();
        for discount in [false, true] {
            if discount && (self.back || many.iter().all(|m| m.discounts().is_empty())) {
                break;
            }
            out.push(Term {
                discount,
                fee: None,
            });
            for (_, fixed, share) in self.fees.iter().filter(|f| f.0 == currency) {
                for by in ROUNDINGS {
                    let of = ways.iter().map(|way| (*fixed, share, by, *way));
                    out.extend(of.map(|fee| Term {
                        discount,
                        fee: Some(fee),
                    }));
                }
            }
        }
        out
    }

    /// The same terms for each of them.
    fn each(&self, many: &[&Money], day: i32, term: Term<'_>) -> Vec<Net> {
        let side = many.iter().map(|m| m.amount).sum::<i64>().signum();
        let of = |money: &&Money| {
            let discount = if term.discount {
                less(money.amount, money.discount(day))
            } else {
                0
            };
            let fee = term.fee.map_or(0, |(fixed, share, by, way)| {
                let way = if money.amount.signum() == side {
                    1
                } else {
                    way
                };
                self.cost(fee(money.amount + discount, fixed, *share, by)) * way
            });
            Net { discount, fee }
        };
        many.iter().map(of).collect()
    }

    /// All that can be said of a difference; `sure` if it was found by the rules, else with what only people can judge.
    pub fn explain(
        &self,
        left: &[&Money],
        right: &[&Money],
        sure: bool,
    ) -> (Option<i64>, Vec<(Kind, i64)>) {
        let Some(first) = left.first() else {
            return (None, Vec::new());
        };
        let is_one = |list: &[&Money]| {
            list.windows(2)
                .all(|w| w.first().map(|m| m.currency) == w.last().map(|m| m.currency))
        };
        let all = || left.iter().chain(right);
        if !all().all(|m| m.currency == first.currency) {
            if !left.iter().all(|m| m.currency == first.currency) {
                return (None, Vec::new());
            }
            let fit = match (left, right) {
                ([left], [right]) => self.pair(left, right, Level::Near),
                ([one], many) if is_one(many) => self.sum(one, many, true, Level::Near),
                (many, [one]) => self.sum(one, many, false, Level::Near),
                _ => None,
            };
            if let Some(fit) = fit {
                return (Some(fit.difference), fit.why);
            }
            // Each of the second list in the currency of the first.
            let total = right.iter().try_fold(0_i64, |sum, m| {
                let in_first = if m.currency == first.currency {
                    m.amount
                } else if let Some((_, amount)) = m.also().iter().find(|a| a.0 == first.currency) {
                    *amount
                } else {
                    self.worth(m.amount, m.currency, first.currency)?.0
                };
                sum.checked_add(in_first)
            });
            let asked: i64 = left.iter().map(|m| m.amount).sum();
            return (total.map(|t| t - asked), Vec::new());
        }
        let total = |list: &[&Money]| list.iter().map(|m| m.amount).sum::<i64>();
        let difference = total(right) - total(left);
        if difference == 0 {
            return (Some(0), Vec::new());
        }
        let fit = match (left, right) {
            ([left], [right]) => self.pair(left, right, Level::Near),
            ([one], many) => self.sum(one, many, true, Level::Near),
            (many, [one]) => self.sum(one, many, false, Level::Near),
            _ if left.len() == right.len() => self.each_with_each(left, right),
            _ => None,
        };
        let why = match fit {
            Some(fit) => fit.why,
            None if sure => Vec::new(),
            None => self.guess(left, right, difference).into_iter().collect(),
        };
        (Some(difference), why)
    }

    /// As many on both sides, each fitting each.
    fn each_with_each(&self, left: &[&Money], right: &[&Money]) -> Option<Fit> {
        let mut all = Fit::default();
        for (left, right) in left.iter().zip(right) {
            let fit = self.pair(left, right, Level::Near)?;
            all.difference += fit.difference;
            for (kind, by) in fit.why {
                match all.why.iter_mut().find(|(k, _)| *k == kind) {
                    Some((_, sum)) => *sum += by,
                    None => all.why.push((kind, by)),
                }
            }
        }
        all.why.retain(|(_, by)| *by != 0);
        Some(all)
    }

    /// What people would think of first.
    fn guess(&self, left: &[&Money], right: &[&Money], difference: i64) -> Option<(Kind, i64)> {
        // Any of the discounts of one, or the largest of each of several.
        let late = match left {
            [one] => one
                .discounts()
                .iter()
                .any(|(_, d)| less(one.amount, *d) == difference),
            _ => {
                let largest = |m: &&Money| less(m.amount, m.discount(i32::MIN));
                left.iter().map(largest).sum::<i64>() == difference
            }
        };
        if late && !self.back {
            return Some((Kind::Late, difference));
        }
        let ([left], [right]) = (left, right) else {
            return None;
        };
        if left.amount == -right.amount {
            return Some((Kind::Sign, difference));
        }
        is_swapped(left.amount, right.amount).then_some((Kind::Swapped, difference))
    }
}

/// Whether they differ in two neighbouring digits only, which stand the other way round.
fn is_swapped(a: i64, b: i64) -> bool {
    if a.signum() != b.signum() {
        return false;
    }
    let (mut a, mut b) = (a.unsigned_abs(), b.unsigned_abs());
    while a % 10 == b % 10 && a > 0 {
        a /= 10;
        b /= 10;
    }
    let two = |n: u64| (n % 10, n / 10 % 10);
    let ((a1, a2), (b1, b2)) = (two(a), two(b));
    a / 100 == b / 100 && (a1, a2) == (b2, b1) && a >= 10 && b >= 10
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits_the_other_way_round() {
        for (a, b) in [
            (119, 191),
            (12_345, 13_245),
            (-5400, -4500),
            (10_050, 10_500),
        ] {
            assert!(is_swapped(a, b), "{a} {b}");
        }
        for (a, b) in [
            (119, 119),
            (119, 911),
            (119, -191),
            (12, 1),
            (10, 1),
            (1234, 2143),
            (0, 10),
        ] {
            assert!(!is_swapped(a, b), "{a} {b}");
        }
    }
}
