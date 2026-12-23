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

/// How a fee is rounded: always down, always up, to the nearest.
const ROUNDINGS: [fn(i128, i128) -> i128; 3] = [
    |over, under| over / under,
    |over, under| (over + under - 1) / under,
    round,
];

/// So much for each, and a share.
fn fee(amount: i64, fixed: i64, share: Decimal, by: fn(i128, i128) -> i128) -> i64 {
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

    /// What could have been kept back from an amount, by each fee and way to round.
    fn kept(&self, money: &Money) -> impl Iterator<Item = i64> {
        let (amount, currency) = (money.amount, money.currency);
        let mine = self.fees.iter().filter(move |f| f.0 == currency);
        let all = mine.flat_map(move |(_, fixed, share)| {
            let each = ROUNDINGS.iter();
            each.map(move |by| fee(amount, *fixed, *share, *by))
        });
        all.filter(|f| *f > 0)
    }

    /// Amounts that would agree with this one by a discount or a fee, whenever they were paid.
    pub fn usual(&self, left: &Money) -> Vec<i64> {
        let discounts = left.discounts().iter().filter(|_| !self.back);
        let discounts = discounts.map(|(_, d)| less(left.amount, *d));
        let all = discounts.chain(self.kept(left).map(|f| self.cost(f)));
        let mut all: Vec<i64> = all.map(|by| left.amount + by).collect();
        all.sort_unstable();
        all.dedup();
        all.retain(|a| *a != 0);
        all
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
        let open = left
            .discounts()
            .iter()
            .filter(|(until, _)| right.day <= *until);
        let discounts = open
            .filter(|_| !self.back)
            .map(|(_, d)| (Kind::Discount, less(left.amount, *d)));
        let fees = self.kept(left).map(|f| (Kind::Fee, self.cost(f)));
        let usual = discounts.chain(fees);
        if level == Level::Usual {
            let mut usual = usual;
            let why = usual.find(|(_, d)| *d == difference)?;
            return Some(Fit {
                difference,
                why: vec![why],
            });
        }
        let nothing = [(Kind::Small, 0)];
        let near = nothing.into_iter().chain(usual);
        let (kind, by) = near.min_by_key(|(_, d)| (difference - d).unsigned_abs())?;
        let rest = difference - by;
        if rest.unsigned_abs() > self.near.unsigned_abs() {
            return None;
        }
        let why = [(kind, by), (Kind::Small, rest)];
        Some(Fit {
            difference,
            why: why.into_iter().filter(|(_, d)| *d != 0).collect(),
        })
    }

    fn abroad(&self, left: &Money, right: &Money, level: Level) -> Option<Fit> {
        let said = |a: &Money, b: &Money| {
            let mut same = a.also().iter().filter(|(c, _)| *c == b.currency);
            // Several of one currency: before and after a fee.
            let any = same.clone().next().is_some();
            any.then(|| same.any(|(_, amount)| *amount == b.amount))
        };
        match (said(left, right), said(right, left)) {
            (None, None) => {}
            (Some(true), _) | (_, Some(true)) => return Some(Fit::default()),
            // It is known how much it is, and it is something else: no rate makes that good.
            _ => return None,
        }
        if level < Level::Near {
            return None;
        }
        let (worth, off) = self.worth(right.amount, right.currency, left.currency)?;
        let difference = worth - left.amount;
        let share = i128::from(left.amount.unsigned_abs()) * off.digits;
        let most = (share + 100 * off.under() - 1) / (100 * off.under());
        if i128::from(difference.unsigned_abs()) > most {
            return None;
        }
        let why = [(Kind::Rate, difference)];
        Some(Fit {
            difference,
            why: why.into_iter().filter(|(_, d)| *d != 0).collect(),
        })
    }

    /// One with several on the other side, all of one currency, by a discount or a fee.
    pub fn sum(&self, one: &Money, many: &[&Money], one_is_left: bool) -> Option<Fit> {
        let total: i64 = many.iter().map(|m| m.amount).sum();
        let difference = if one_is_left {
            total - one.amount
        } else {
            one.amount - total
        };
        if difference == 0 {
            return Some(Fit::default());
        }
        let is = |kind| {
            Some(Fit {
                difference,
                why: vec![(kind, difference)],
            })
        };
        if one_is_left {
            // The last payment has to be in time.
            let last = many.iter().map(|m| m.day).max()?;
            let mut open = one.discounts().iter().filter(|(until, _)| last <= *until);
            return if !self.back && open.any(|(_, d)| less(one.amount, *d) == difference) {
                is(Kind::Discount)
            } else {
                None
            };
        }
        let discounts = many.iter().map(|m| less(m.amount, m.discount(one.day)));
        if !self.back && discounts.sum::<i64>() == difference {
            return is(Kind::Discount);
        }
        // Kept back from each, or once from all.
        let all = Money {
            amount: total,
            currency: one.currency,
            day: one.day,
            more: None,
        };
        if self.kept(&all).any(|f| self.cost(f) == difference) {
            return is(Kind::Fee);
        }
        // Of what goes the other way, money given back among sales, it is kept, too, or not taken, or given back.
        let ways: &[i64] = if many.iter().all(|m| m.amount.signum() == total.signum()) {
            &[1]
        } else {
            &[1, 0, -1]
        };
        for (_, fixed, share) in self.fees.iter().filter(|f| f.0 == one.currency) {
            for by in ROUNDINGS {
                let of = |side: i64| -> i64 {
                    let of = many.iter().filter(|m| m.amount.signum() == side);
                    of.map(|m| fee(m.amount, *fixed, *share, by)).sum()
                };
                let (with, against) = (of(total.signum()), of(-total.signum()));
                if ways
                    .iter()
                    .any(|way| self.cost(with + way * against) == difference)
                {
                    return is(Kind::Fee);
                }
            }
        }
        None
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
        let all = || left.iter().chain(right);
        if !all().all(|m| m.currency == first.currency) {
            if !left.iter().all(|m| m.currency == first.currency) {
                return (None, Vec::new());
            }
            if let ([left], [right]) = (left, right)
                && let Some(fit) = self.pair(left, right, Level::Near)
            {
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
            ([one], many) => self.sum(one, many, true),
            (many, [one]) => self.sum(one, many, false),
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
