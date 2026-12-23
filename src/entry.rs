//! What goes in, and what comes out.

use jiff::civil::Date;

use crate::decimal::Decimal;
use crate::error::{Error, Limit, Side};

/// One payment, order, invoice, or line of a bank statement.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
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
    /// Who it is with: account number, customer number, name.
    pub parties: Vec<String>,
    /// So much less is enough if it is paid early. Only in the first list.
    pub discounts: Vec<Discount>,
    /// The same amount in other currencies, to the last unit, if it is known: what a card was charged abroad, what the bank changed.
    pub also: Vec<(i64, String)>,
    /// It takes back an earlier one: for [`returned`](crate::returned()).
    pub back: bool,
}

/// So much less is enough, up to a day.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Discount {
    /// The last day on which it may be paid so.
    pub until: Date,
    /// How much less, above nought, in the smallest unit.
    pub amount: i64,
}

/// What is kept back from a payment: by a card company, a marketplace, a bank.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Fee {
    /// The currency it is reckoned in. If something is sold in one and paid out in another by a [`Rate`], a fee in that of the sale is taken before it is changed, one in that of the payout behind it.
    pub currency: String,
    /// So much for each payment, in the smallest unit.
    pub fixed: i64,
    /// And so much of 100: `1.4`. Empty for nothing.
    pub percent: String,
}

/// What one currency is worth in another.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Rate {
    /// One of this currency,
    pub from: String,
    /// in this one
    pub to: String,
    /// is so much: `1.0825`. It is used in both directions.
    pub rate: String,
    /// So much of 100 it may have been another one: `1.5`. Empty for nothing.
    pub percent: String,
}

/// What counts as the same, and how far to look.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Rules {
    /// So much two amounts may differ if a number says they belong together, in the smallest unit: for cents rounded another way. For discounts and fees there are better rules.
    pub difference: i64,
    /// What may have been kept back from the amounts of the first list, each by itself: any of these.
    pub fees: Vec<Fee>,
    /// What other currencies are worth.
    pub rates: Vec<Rate>,
    /// Whether less than what is asked for is certain, too, if the number says for what it is, it is a twentieth at least, and nothing else explains it: the rest stays open.
    pub partial: bool,
    /// Whether the same party with the same amount is certain without a number, if there is no other such.
    pub party: bool,
    /// Whether somebody else may pay: number and amount are certain, too, if both sides have a name and these are clearly not the same.
    pub strangers: bool,
    /// Days between two entries that no number puts together, at most. If a number does, the days do not matter.
    pub days: u32,
    /// The same for two of the same party with the same amount, which are only proposed: as long as an invoice may stay open.
    pub party_days: u32,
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
            fees: Vec::new(),
            rates: Vec::new(),
            partial: false,
            party: false,
            strangers: false,
            days: 5,
            party_days: 60,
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

/// Of what a difference is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum Kind {
    /// A discount, paid in time.
    Discount,
    /// Kept back, by one of [`Rules::fees`].
    Fee,
    /// Within [`Rules::difference`].
    Small,
    /// Another rate of exchange than the one given, within what it may differ.
    Rate,
    /// Not all is paid yet: the rest stays open.
    Part,
    /// A discount, but paid too late for it. Never certain.
    Late,
    /// Two digits the other way round: 191 for 119. Never certain.
    Swapped,
    /// The same amount, but one comes in and the other goes out. Never certain.
    Sign,
}

impl Kind {
    /// Its name in small letters.
    pub fn code(self) -> &'static str {
        match self {
            Self::Discount => "discount",
            Self::Fee => "fee",
            Self::Small => "small",
            Self::Rate => "rate",
            Self::Part => "part",
            Self::Late => "late",
            Self::Swapped => "swapped",
            Self::Sign => "sign",
        }
    }
}

/// Entries that belong together, or may, by their places in the lists, from 0.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Match {
    /// Of the first list.
    pub left: Vec<usize>,
    /// Of the second.
    pub right: Vec<usize>,
    /// The numbers they have in common, as they are written.
    pub numbers: Vec<String>,
    /// Who they have in common, written alike.
    pub parties: Vec<String>,
    /// Names that are written differently and may mean the same: of the first list and of the second. A hint, no proof.
    pub names: Vec<(String, String)>,
    /// Both sides have a name, and none is like one of the other: somebody else paid, or the number is wrong.
    pub strangers: bool,
    /// Days from the first to the last.
    pub days: u32,
    /// The total of the second list less that of the first, in the currency of the first; for [`returned`](crate::returned()) with the sign of the second list turned: so much more was taken back. None if they are in different currencies of which nobody said what they are worth.
    pub difference: Option<i64>,
    /// Of what the difference is made: together they are the difference. Empty if there is none, or nobody knows why.
    pub why: Vec<(Kind, i64)>,
}

/// Why it is not certain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum Doubt {
    /// Numbers and amounts agree, in several ways.
    Several,
    /// They agree in one way, but both sides have a name, and these are clearly not the same.
    Party,
    /// The amounts agree, but what stands in the text may be no such number: a day, a post code, an amount, the number of something else that goes on behind it.
    Number,
    /// They agree, but with the same number something went back, too.
    Back,
    /// Some of the entries with the number add up, others are left.
    Part,
    /// Several on both sides, which only all together agree.
    Group,
    /// The numbers agree, the amounts do not.
    Amount,
    /// The numbers agree, but the currencies are different, and nobody said what they are worth.
    Currency,
    /// No number: only amount and day agree.
    NoNumber,
}

impl Doubt {
    /// Its name in small letters.
    pub fn code(self) -> &'static str {
        match self {
            Self::Several => "several",
            Self::Party => "party",
            Self::Number => "number",
            Self::Back => "back",
            Self::Part => "part",
            Self::Group => "group",
            Self::Amount => "amount",
            Self::Currency => "currency",
            Self::NoNumber => "no_number",
        }
    }
}

/// Something for people to decide.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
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
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Outcome {
    /// Certain, by the rules given, and there is no other way.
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

pub(crate) fn is_currency(text: &str) -> bool {
    text.len() == 3 && text.bytes().all(|b| b.is_ascii_uppercase())
}

/// Money is reckoned with up to here: whatever is added up fits.
const MONEY: u64 = i64::MAX as u64 / 4;

/// A share of 100 that can be.
fn percent(text: &str) -> Option<Decimal> {
    if text.is_empty() {
        return Decimal::read("0");
    }
    Decimal::read(text).filter(|p| p.digits >= 0 && p.digits <= 100 * p.under())
}

/// Fees and rates as they are reckoned with.
#[derive(Default)]
pub(crate) struct Terms<'a> {
    pub fees: Vec<(&'a str, i64, Decimal)>,
    /// From, to, rate, and how far off it may be.
    pub rates: Vec<(&'a str, &'a str, Decimal, Decimal)>,
}

pub(crate) fn check_rules(rules: &Rules) -> Result<Terms<'_>, Error> {
    let bad = |field| Err(Error::BadRules(field));
    if rules.difference < 0 {
        return bad("difference");
    }
    if rules.least == 0 {
        return bad("least");
    }
    if rules.parts > 12 {
        return bad("parts");
    }
    if rules.among > 1000 {
        return bad("among");
    }
    if rules.ways == 0 {
        return bad("ways");
    }
    let mut terms = Terms::default();
    if rules.fees.len() > 20 {
        return bad("fees");
    }
    for fee in &rules.fees {
        let share = percent(&fee.percent).ok_or(Error::BadRules("fees"))?;
        if !is_currency(&fee.currency) || !(0..=MONEY as i64).contains(&fee.fixed) {
            return bad("fees");
        }
        terms.fees.push((&fee.currency, fee.fixed, share));
    }
    if rules.rates.len() > 1000 {
        return bad("rates");
    }
    for rate in &rules.rates {
        let off = percent(&rate.percent).ok_or(Error::BadRules("rates"))?;
        let worth = Decimal::read(&rate.rate).filter(|r| r.digits > 0);
        let worth = worth.ok_or(Error::BadRules("rates"))?;
        if !is_currency(&rate.from) || !is_currency(&rate.to) || rate.from == rate.to {
            return bad("rates");
        }
        terms.rates.push((&rate.from, &rate.to, worth, off));
    }
    Ok(terms)
}

pub(crate) fn check_list(side: Side, list: &[Entry], rules: &Rules) -> Result<(), Error> {
    if list.len() > rules.entries.min(u32::MAX as usize / 4) {
        return Err(Error::TooLarge(Limit::Entries));
    }
    let mut all = 0_u64;
    for (n, entry) in list.iter().enumerate() {
        let also = entry.also.iter().map(|(_, currency)| currency);
        if !also.chain([&entry.currency]).all(|c| is_currency(c)) {
            return Err(Error::BadCurrency(side, n));
        }
        let texts = [&entry.numbers, &entry.texts, &entry.parties];
        if texts.into_iter().flatten().map(String::len).sum::<usize>() > rules.letters
            || entry.also.len() + entry.discounts.len() > 100
        {
            return Err(Error::TooLarge(Limit::Letters));
        }
        let size = entry.amount.unsigned_abs();
        // On the second list nobody would look at them.
        let fits =
            |d: &Discount| side == Side::Left && d.amount > 0 && d.amount.unsigned_abs() < size;
        if !entry.discounts.iter().all(fits) {
            return Err(Error::BadDiscount(side, n));
        }
        let most = entry.also.iter().map(|(a, _)| a.unsigned_abs()).max();
        all = all.saturating_add(size.max(most.unwrap_or(0)));
    }
    // Whatever is added up from here on fits.
    if all > MONEY {
        return Err(Error::TooLarge(Limit::Amount));
    }
    Ok(())
}
