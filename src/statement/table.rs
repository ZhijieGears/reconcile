//! Tables, as banks and payment services give them out: CSV, each with columns of its own.

use super::{Days, Line, Statement, count_line, with_letters};
use crate::entry::is_currency;
use crate::error::Error;
use crate::money::units;

/// Where in a table what stands. Columns are counted from 0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Columns {
    /// Between the columns: `;`, `,`, a tab.
    pub separator: char,
    /// Rows before the heads, or before the first line if there are no heads.
    pub skip: usize,
    /// Rows at the end that are no lines: totals. If one of them can be read as a line, the file is damaged. They become [`Statement::notes`], as those before the heads.
    pub foot: usize,
    /// What stands over the columns. Those that are used are compared, so that a file that has changed is not read wrongly. Empty if there are none.
    pub heads: Vec<String>,
    /// How days are written.
    pub days: Days,
    /// Before the cents: `.` or `,`.
    pub point: char,
    /// The day of booking.
    pub booked: usize,
    /// The day it counts from.
    pub valued: Option<usize>,
    /// How much.
    pub amount: Amount,
    /// How much there was after it.
    pub balance: Option<usize>,
    /// The currency, for all lines or for those that do not say it.
    pub currency: String,
    /// The column that says the currency.
    pub currencies: Option<usize>,
    /// Numbers that name this one payment.
    pub numbers: Vec<usize>,
    /// What was written to it.
    pub texts: Vec<usize>,
    /// The name of the other side.
    pub name: Option<usize>,
    /// Its account.
    pub party: Option<usize>,
    /// The sort of booking.
    pub sort: Option<usize>,
}

/// How a table says how much, and which way it went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Amount {
    /// In one column: what went out is below nought.
    One(usize),
    /// In one column: what went out is above nought, as with some credit cards.
    Turned(usize),
    /// In two columns.
    Two {
        /// What came in.
        into: usize,
        /// What went out, with or without a sign.
        out: usize,
    },
    /// In one column without a sign, and another one says which way.
    Marked {
        /// How much.
        amount: usize,
        /// Which way.
        mark: usize,
        /// What stands there if it came in: `C`, `CRDT`, `Haben`.
        into: String,
        /// And if it went out.
        out: String,
    },
}

impl Amount {
    pub(super) fn columns(&self) -> [usize; 2] {
        match self {
            Self::One(n) | Self::Turned(n) => [*n, *n],
            Self::Two { into, out } => [*into, *out],
            Self::Marked { amount, mark, .. } => [*amount, *mark],
        }
    }
}

/// A row, and at which byte it begins.
pub(super) struct Row {
    pub at: usize,
    pub cells: Vec<String>,
}

impl Row {
    pub fn cell(&self, n: usize) -> &str {
        self.cells.get(n).map_or("", |c| c.trim())
    }

    fn is_empty(&self) -> bool {
        self.cells.iter().all(|c| c.trim().is_empty())
    }

    fn whole(&self) -> String {
        let cells = self.cells.iter().map(|c| c.trim());
        let cells: Vec<&str> = cells.filter(|c| !c.is_empty()).collect();
        cells.join(" ")
    }
}

/// RFC 4180: what stands in quotes may have separators, ends of lines, and quotes twice. Empty rows are left out.
pub(super) struct Rows<'a> {
    pub text: &'a str,
    pub at: usize,
    pub separator: char,
}

impl Iterator for Rows<'_> {
    type Item = Result<Row, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let at = self.at;
            let mut rest = self.text.get(at..).filter(|r| !r.is_empty())?;
            let mut cells = Vec::new();
            loop {
                let mut cell = String::new();
                if let Some(quoted) = rest.trim_start_matches(' ').strip_prefix('"') {
                    rest = quoted;
                    loop {
                        let Some((said, after)) = rest.split_once('"') else {
                            self.at = self.text.len();
                            return Some(Err(Error::Damaged(at)));
                        };
                        cell.push_str(said);
                        rest = after;
                        let Some(more) = rest.strip_prefix('"') else {
                            break;
                        };
                        cell.push('"');
                        rest = more;
                    }
                }
                let end = rest.find([self.separator, '\n']).unwrap_or(rest.len());
                let (said, after) = rest.split_at(end);
                cell.push_str(said.trim_end_matches('\r'));
                cells.push(cell);
                let mut letters = after.chars();
                let next = letters.next();
                rest = letters.as_str();
                if next != Some(self.separator) {
                    break;
                }
            }
            self.at = self.text.len() - rest.len();
            let row = Row { at, cells };
            if !row.is_empty() {
                return Some(Ok(row));
            }
        }
    }
}

/// An amount as people read it: `1.234,56`, `1 234,56 €`, `(12.00)`, `12,00-`, `CHF 1'234.50`. None if it is none, or finer than the currency.
pub(super) fn amount(text: &str, point: char, currency: &str) -> Option<i64> {
    let mut text = text.trim();
    let mut less = false;
    // The sign before or behind, the currency before or behind, in any order.
    loop {
        let bare = text
            .trim_matches(|c: char| c.is_whitespace() || "€$£¥₹₩₽₺₪฿₫₦₴".contains(c))
            .trim_start_matches('+')
            .trim_end_matches('+');
        let bare = match (bare.get(..3), bare.get(bare.len().saturating_sub(3)..)) {
            (Some(front), _) if is_currency(front) => bare.get(3..)?,
            (_, Some(back)) if is_currency(back) => bare.get(..bare.len() - 3)?,
            _ => bare,
        };
        let signs = ['-', '\u{2212}', '\u{2013}'];
        let unsigned = bare
            .strip_prefix(signs)
            .or_else(|| bare.strip_suffix(signs));
        let unsigned = unsigned.or_else(|| bare.strip_prefix('(')?.strip_suffix(')'));
        if let Some(unsigned) = unsigned {
            if less {
                return None;
            }
            less = true;
            text = unsigned;
        } else if bare.len() == text.len() {
            break;
        } else {
            text = bare;
        }
    }
    let (whole, part) = text.split_once(point).unwrap_or((text, ""));
    let between = |c: char| {
        c != point
            && matches!(
                c,
                '.' | ',' | ' ' | '\'' | '\u{2019}' | '\u{a0}' | '\u{202f}'
            )
    };
    let mut groups = whole.split(between);
    let first = groups.next().unwrap_or("");
    let mut digits = first.to_owned();
    let groups: Vec<&str> = groups.collect();
    for (n, group) in groups.iter().enumerate() {
        // The last has three digits; in India the others have two.
        let is_last = n + 1 == groups.len();
        if group.len() != 3 && (is_last || group.len() != 2) || first.is_empty() || first.len() > 3
        {
            return None;
        }
        digits.push_str(group);
    }
    if digits.is_empty() && !part.is_empty() {
        digits.push('0');
    }
    if !part.bytes().all(|b| b.is_ascii_digit()) || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let amount = units(&format!("{digits}.{part}"), currency)?;
    Some(if less { -amount } else { amount })
}

impl Columns {
    /// All that are used.
    pub(super) fn used(&self) -> impl Iterator<Item = usize> {
        let one = [
            Some(self.booked),
            self.valued,
            self.balance,
            self.currencies,
            self.name,
            self.party,
            self.sort,
        ];
        one.into_iter()
            .flatten()
            .chain(self.amount.columns())
            .chain(self.numbers.iter().copied())
            .chain(self.texts.iter().copied())
    }

    /// Without a day and an amount, only more of the text of the line above it.
    pub(super) fn is_more(&self, row: &Row) -> bool {
        let is_text = |n: &usize| self.texts.contains(n);
        let filled = |n: &usize| !row.cell(*n).is_empty();
        (0..row.cells.len()).filter(filled).all(|n| is_text(&n)) && self.texts.iter().any(filled)
    }

    fn line(&self, row: &Row) -> Option<Line> {
        let said = self.currencies.map_or("", |n| row.cell(n));
        let currency = if said.is_empty() {
            &self.currency
        } else {
            said
        };
        let of = |n: Option<usize>| n.map_or("", |n| row.cell(n)).to_owned();
        let mut line = Line {
            amount: self.amount.read(row, self.point, currency)?,
            currency: is_currency(currency).then(|| currency.to_owned())?,
            booked: Some(self.days.read(row.cell(self.booked))?),
            valued: match of(self.valued).as_str() {
                "" => None,
                said => Some(self.days.read(said)?),
            },
            name: of(self.name),
            party: of(self.party),
            sort: of(self.sort),
            ..Line::default()
        };
        self.numbers.iter().for_each(|n| line.number(row.cell(*n)));
        self.texts.iter().for_each(|n| line.text(row.cell(*n)));
        Some(line)
    }
}

impl Amount {
    pub(super) fn read(&self, row: &Row, point: char, currency: &str) -> Option<i64> {
        let of = |n: usize| amount(row.cell(n), point, currency);
        match self {
            Self::One(n) => of(*n),
            Self::Turned(n) => of(*n).map(|a| -a),
            Self::Two { into, out } => {
                let side = |n: usize| match row.cell(n) {
                    "" => Some(0),
                    _ => of(n),
                };
                let (more, less) = (side(*into)?, side(*out)?);
                // One of them only.
                let is_one = more == 0 || less == 0;
                let is_said = !row.cell(*into).is_empty() || !row.cell(*out).is_empty();
                (is_one && is_said).then(|| if less == 0 { more } else { -less.abs() })
            }
            Self::Marked {
                amount,
                mark,
                into,
                out,
            } => {
                let (amount, mark) = (of(*amount)?, row.cell(*mark));
                if amount >= 0 && mark.eq_ignore_ascii_case(into) {
                    Some(amount)
                } else if mark.eq_ignore_ascii_case(out) {
                    Some(-amount.abs())
                } else {
                    None
                }
            }
        }
    }
}

/// Reads a table whose columns are described; [`columns`](super::columns()) proposes the description. If balances are said, `adds_up` tells whether each follows from the one before it, the oldest line first or last.
pub fn table(file: &[u8], columns: &Columns, lines: usize) -> Result<Statement, Error> {
    if !matches!(columns.point, '.' | ',') || columns.separator == '"' || columns.separator == '\n'
    {
        return Err(Error::BadRules("columns"));
    }
    if !is_currency(&columns.currency) {
        return Err(Error::BadRules("currency"));
    }
    with_letters(file, false, |text| read(text, columns, lines))
}

fn read(text: &str, columns: &Columns, lines: usize) -> Result<Statement, Error> {
    let mut rows = Rows {
        text,
        at: 0,
        separator: columns.separator,
    };
    let mut out = Statement {
        currency: columns.currency.clone(),
        ..Statement::default()
    };
    for row in rows.by_ref().take(columns.skip) {
        out.note(&row?.whole());
    }
    if !columns.heads.is_empty() {
        let row = rows.next().ok_or(Error::Damaged(text.len()))??;
        let differs = |n: &usize| columns.heads.get(*n).map_or("", |h| h.trim()) != row.cell(*n);
        if let Some(n) = columns.used().find(differs) {
            return Err(Error::OtherHeads(n));
        }
    }
    let mut count = 0;
    let mut waiting = std::collections::VecDeque::new();
    let mut balances = Vec::new();
    for row in rows {
        waiting.push_back(row?);
        if waiting.len() <= columns.foot {
            continue;
        }
        let Some(row) = waiting.pop_front() else {
            continue;
        };
        if let Some(line) = out.lines.last_mut().filter(|_| columns.is_more(&row)) {
            columns.texts.iter().for_each(|n| line.text(row.cell(*n)));
            continue;
        }
        count_line(&mut count, lines)?;
        let line = columns.line(&row).ok_or(Error::Damaged(row.at))?;
        if let Some(said) = columns
            .balance
            .map(|n| row.cell(n))
            .filter(|b| !b.is_empty())
        {
            let balance = amount(said, columns.point, &line.currency);
            balances.push((out.lines.len(), balance.ok_or(Error::Damaged(row.at))?));
        }
        out.lines.push(line);
    }
    for row in waiting {
        // A line is never lost among them.
        if columns.line(&row).is_some() {
            return Err(Error::Damaged(row.at));
        }
        out.note(&row.whole());
    }
    let days = || out.lines.iter().filter_map(|l| l.booked);
    (out.from, out.to) = (days().min(), days().max());
    let amounts: Vec<i64> = out.lines.iter().map(|l| l.amount).collect();
    let is_one = out
        .lines
        .iter()
        .all(|l| Some(&l.currency) == out.lines.first().map(|l| &l.currency));
    if is_one {
        if let Some(line) = out.lines.first() {
            out.currency.clone_from(&line.currency);
        }
        if let ([(_, balance)], [_]) = (&balances[..], &amounts[..]) {
            // One proves nothing.
            out.closing = Some(*balance);
        } else if balances.len() > 1 {
            let chain = chained(&amounts, &balances);
            out.sums = Some(chain.is_some());
            out.opening = chain.as_ref().map(|c| c.opening);
            out.closing = chain.map(|c| c.closing);
        }
    }
    Ok(out)
}

pub(super) struct Chain {
    pub opening: i64,
    pub closing: i64,
}

/// Whether every balance follows from the one before it, whichever line is the oldest. None if not, or there are none. Balances stand at the place of their line.
pub(super) fn chained(amounts: &[i64], balances: &[(usize, i64)]) -> Option<Chain> {
    // How much there is after each line, counted from the first.
    let mut sum = 0_i128;
    let mut sums = vec![sum];
    for amount in amounts {
        sum += i128::from(*amount);
        sums.push(sum);
    }
    let at = |n: usize| sums.get(n).copied().unwrap_or(0);
    let whole = |opening: i128| {
        let (opening, closing) = (
            i64::try_from(opening).ok()?,
            i64::try_from(opening + sum).ok()?,
        );
        Some(Chain { opening, closing })
    };
    let (first, balance) = balances.first()?;
    // The oldest first: what there was before all of them is always the same.
    let opening = i128::from(*balance) - at(first + 1);
    if balances
        .iter()
        .all(|(n, b)| i128::from(*b) - at(n + 1) == opening)
    {
        return whole(opening);
    }
    // The oldest last.
    let opening = i128::from(*balance) - (sum - at(*first));
    let fits = |(n, b): &(usize, i64)| i128::from(*b) - (sum - at(*n)) == opening;
    balances.iter().all(fits).then(|| whole(opening))?
}
