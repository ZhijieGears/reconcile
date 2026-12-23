//! What was ordered, what came, and what is billed.

use crate::decimal::Decimal;
use crate::entry::is_currency;
use crate::error::{Error, Limit};
use crate::keys::Map;
use crate::money::decimals;

/// A line of an order, of a delivery, or of an invoice.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Item {
    /// What it is, alike on all three: the line of the order (`4500012345/10`), else order and article.
    pub key: String,
    /// How many, `12.5`, in the same unit on all three. Below nought is sent back or credited.
    pub quantity: String,
    /// What one costs, `0.0125`. Empty if it is not said, as on deliveries.
    pub price: String,
}

/// How far off it may be.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Tolerance {
    /// So much of 100 more may come than was ordered, and be billed than came or, whatever came, than was ordered: it is allowed once, not twice. Empty for nothing.
    pub quantity: String,
    /// So much of 100 a price may be higher than ordered. Empty for nothing.
    pub price: String,
}

/// What is not as it should be, and by how much.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum Finding {
    /// It came or is billed, and nobody ordered it: how many are billed, or came if none are.
    NotOrdered,
    /// More is billed than came: how many.
    MoreBilled,
    /// A price is higher than ordered: by how much for one, the highest.
    PriceHigher,
    /// It is billed, but the order or the invoice says no price: nothing to compare.
    NoPrice,
    /// More came than was ordered: how many.
    MoreCame,
    /// Less came than was ordered: how many are still to come. No reason not to pay.
    ToCome,
    /// Less is billed than came: for how many an invoice is still to come. No reason not to pay.
    ToBill,
    /// A price is lower than ordered: by how much for one, the lowest. No reason not to pay.
    PriceLower,
    /// More is billed than came, as much as is allowed: how many. No reason not to pay.
    MoreBilledWithin,
    /// A price is higher than ordered, as much as is allowed: by how much for one, the highest. No reason not to pay.
    PriceHigherWithin,
    /// More came than was ordered, as much as is allowed: how many. No reason not to pay.
    MoreCameWithin,
}

impl Finding {
    /// Its name in small letters.
    pub fn code(self) -> &'static str {
        match self {
            Self::NotOrdered => "not_ordered",
            Self::MoreBilled => "more_billed",
            Self::PriceHigher => "price_higher",
            Self::NoPrice => "no_price",
            Self::MoreCame => "more_came",
            Self::ToCome => "to_come",
            Self::ToBill => "to_bill",
            Self::PriceLower => "price_lower",
            Self::MoreBilledWithin => "more_billed_within",
            Self::PriceHigherWithin => "price_higher_within",
            Self::MoreCameWithin => "more_came_within",
        }
    }

    /// Whether the invoice should not be paid as it is before somebody has looked at it.
    pub fn stops(self) -> bool {
        matches!(
            self,
            Self::NotOrdered
                | Self::MoreBilled
                | Self::PriceHigher
                | Self::NoPrice
                | Self::MoreCame
        )
    }
}

/// All that is known of one key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Position {
    /// The key, as it is written first.
    pub key: String,
    /// Its lines in the order, in the deliveries, and in the invoices, by their places from 0.
    pub ordered: Vec<usize>,
    /// Of the deliveries.
    pub came: Vec<usize>,
    /// Of the invoices.
    pub billed: Vec<usize>,
    /// What is not as it should be, those that stop first; empty if all is.
    pub findings: Vec<(Finding, String)>,
    /// So much is billed too much, beyond what is allowed, in the smallest unit: what is billed for more than came, at the price ordered, and what the higher price makes. 0 if a price is missing.
    pub too_much: i64,
}

/// Lines of each list at most.
const LINES: usize = 1_000_000;

/// The lines of one key.
#[derive(Default)]
struct Lines {
    position: Position,
    /// Quantity and price of each.
    lists: [Vec<(Decimal, Option<Decimal>)>; 3],
}

/// Compares what was ordered, what came, and what is billed: may the invoice be paid? `came` is None for what nobody receives, as services: then what is billed is compared with the order.
///
/// Several deliveries and invoices for one line are added up, so give all there are of an order. The positions come in the order of the keys as they appear.
pub fn three_way(
    ordered: &[Item],
    came: Option<&[Item]>,
    billed: &[Item],
    currency: &str,
    tolerance: &Tolerance,
) -> Result<Vec<Position>, Error> {
    if !is_currency(currency) {
        return Err(Error::BadRules("currency"));
    }
    let percent = |text: &str, name| {
        let text = if text.is_empty() { "0" } else { text };
        let read = Decimal::read(text).filter(|d| d.digits >= 0 && !d.is_above(HUNDRED));
        read.ok_or(Error::BadRules(name))
    };
    let (off_quantity, off_price) = (
        percent(&tolerance.quantity, "quantity")?,
        percent(&tolerance.price, "price")?,
    );
    let lists = [ordered, came.unwrap_or_default(), billed];
    if lists.iter().any(|l| l.len() > LINES) {
        return Err(Error::TooLarge(Limit::Entries));
    }
    let mut places: Map<String, usize> = Map::default();
    let mut all: Vec<Lines> = Vec::new();
    for (which, (name, list)) in ["ordered", "came", "billed"]
        .into_iter()
        .zip(lists)
        .enumerate()
    {
        for (n, item) in list.iter().enumerate() {
            let bad = || Error::BadLine(name, n);
            let key = crate::keys::key(&item.key);
            let quantity = Decimal::read(&item.quantity).ok_or_else(bad)?;
            let price = match item.price.as_str() {
                "" => None,
                said => Some(
                    Decimal::read(said)
                        .filter(|p| p.digits >= 0)
                        .ok_or_else(bad)?,
                ),
            };
            if key.is_empty() {
                return Err(bad());
            }
            let next = all.len();
            let place = *places.entry(key).or_insert(next);
            if place == next {
                let mut lines = Lines::default();
                item.key.trim().clone_into(&mut lines.position.key);
                all.push(lines);
            }
            let Some(lines) = all.get_mut(place) else {
                continue;
            };
            let position = &mut lines.position;
            let at = [
                &mut position.ordered,
                &mut position.came,
                &mut position.billed,
            ];
            if let (Some(at), Some(list)) = (at.into_iter().nth(which), lines.lists.get_mut(which))
            {
                at.push(n);
                list.push((quantity, price));
            }
        }
    }
    let compared = |lines| judged(lines, came.is_some(), currency, off_quantity, off_price);
    let out: Option<Vec<Position>> = all.into_iter().map(compared).collect();
    out.ok_or(Error::TooLarge(Limit::Amount))
}

const HUNDRED: Decimal = Decimal {
    digits: 100,
    places: 0,
};

/// So much more, of 100.
fn more(than: Decimal, percent: Decimal) -> Option<Decimal> {
    let share = than.times(percent)?;
    // Two places further are a hundredth.
    let share = Decimal {
        places: share.places + 2,
        ..share
    };
    Some(than.add(share))
}

/// None if it does not fit.
fn judged(
    lines: Lines,
    is_received: bool,
    currency: &str,
    off_quantity: Decimal,
    off_price: Decimal,
) -> Option<Position> {
    let Lines {
        mut position,
        lists: [ordered, came, billed],
    } = lines;
    let nought = Decimal {
        digits: 0,
        places: 0,
    };
    let sum = |list: &[(Decimal, Option<Decimal>)]| list.iter().fold(nought, |s, (q, _)| s.add(*q));
    let (wanted, came_in_all, on_bills) = (sum(&ordered), sum(&came), sum(&billed));
    let there = if is_received { came_in_all } else { wanted };
    let mut findings = Vec::new();
    let mut found = |finding, by: Decimal| findings.push((finding, by.to_string()));

    if ordered.is_empty() {
        found(
            Finding::NotOrdered,
            if billed.is_empty() { there } else { on_bills },
        );
    }
    let excess = on_bills.less(there);
    let is_more = on_bills.is_above(there);
    let allowed = more(wanted, off_quantity)?;
    // What came too much is a tolerance already used up.
    let is_too_much = is_more
        && (on_bills.is_above(more(there, off_quantity)?)
            || !ordered.is_empty() && on_bills.is_above(allowed));
    if is_too_much {
        found(Finding::MoreBilled, excess);
    } else if is_more {
        found(Finding::MoreBilledWithin, excess);
    }
    if is_received && !ordered.is_empty() {
        if came_in_all.is_above(allowed) {
            found(Finding::MoreCame, came_in_all.less(wanted));
        } else if came_in_all.is_above(wanted) {
            found(Finding::MoreCameWithin, came_in_all.less(wanted));
        } else if wanted.is_above(came_in_all) {
            found(Finding::ToCome, wanted.less(came_in_all));
        }
    }
    if there.is_above(on_bills) {
        found(Finding::ToBill, there.less(on_bills));
    }

    // Ordered at several prices, the highest is still as ordered.
    let highest = |list: &[(Decimal, Option<Decimal>)]| {
        let all = list.iter().filter_map(|(_, p)| *p);
        all.reduce(|a, b| if b.is_above(a) { b } else { a })
    };
    let price = highest(&ordered);
    let mut too_much = nought;
    if let Some(price) = price {
        let most = more(price, off_price)?;
        let (mut higher, mut within, mut lower) = (nought, nought, nought);
        for (quantity, billed) in &billed {
            let Some(billed) = billed else {
                continue;
            };
            let by = billed.less(price);
            if billed.is_above(most) {
                too_much = too_much.add(by.times(*quantity)?);
                if by.is_above(higher) {
                    higher = by;
                }
            } else if by.is_above(within) {
                within = by;
            } else if lower.is_above(by) {
                lower = by;
            }
        }
        if higher.digits != 0 {
            found(Finding::PriceHigher, higher);
        }
        if within.digits != 0 {
            found(Finding::PriceHigherWithin, within);
        }
        if lower.digits != 0 {
            found(Finding::PriceLower, lower);
        }
    }
    let is_said = billed.iter().all(|(_, p)| p.is_some());
    if !billed.is_empty() && !ordered.is_empty() && (price.is_none() || !is_said) {
        found(Finding::NoPrice, nought);
    }
    if is_too_much && let Some(price) = price.or_else(|| highest(&billed)) {
        too_much = too_much.add(excess.times(price)?);
    }
    findings.sort_by_key(|(f, _)| *f);
    position.findings = findings;
    position.too_much = if is_said {
        too_much.minor(decimals(currency))?.max(0)
    } else {
        0
    };
    Some(position)
}
