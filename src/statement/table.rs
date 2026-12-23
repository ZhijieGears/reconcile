//! Tables, as banks and payment services give them out: CSV, each with columns of its own.

use super::{Days, Line, Statement, count_line, with_letters};
use crate::decimal::grouped;
use crate::entry::is_currency;
use crate::error::Error;
use crate::money::units;

/// Where in a table what stands. Columns are counted from 0.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Columns {
    /// Between the columns: `;`, `,`, a tab.
    pub separator: char,
    /// Rows before the heads, or before the first line if there are no heads.
    pub skip: usize,
    /// Rows at the end that are no lines: totals. If one of them has a day as lines have, the file is damaged; also if the days are not in the first column and the last of these rows has no end, as it could be half a line. They become [`Statement::notes`], as those before the heads.
    pub foot: usize,
    /// What stands over the columns, one for each. Those that are used are compared, so that a file that has changed is not read wrongly; and no line has more cells or fewer. Empty if there are none.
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
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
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
    let digits = grouped(text, point)?;
    let amount = units(&digits, currency)?;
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
        // It goes as far as the day would stand, or something may be missing.
        row.cells.len() > self.booked
            && (0..row.cells.len()).filter(filled).all(|n| is_text(&n))
            && self.texts.iter().any(filled)
    }

    /// Whether it has a day as lines do, or what may be left of one; also where it would stand if one cell of so many was lost.
    pub(super) fn has_day(&self, row: &Row, width: usize) -> bool {
        let said = row.cell(self.booked);
        let is_piece = |c: char| c.is_ascii_digit() || matches!(c, '-' | '/' | '.');
        // Run together with the cell behind it, too.
        let is_run = |(n, c): (usize, char)| {
            c.is_alphanumeric() && said.get(..n).is_some_and(|d| self.days.read(d).is_some())
        };
        // Totals leave gaps.
        let is_less = row.cells.len() + 1 == width;
        let is_day = |n: usize| self.days.read(row.cell(n)).is_some();
        is_day(self.booked)
            || is_less && self.booked > 0 && is_day(self.booked - 1)
            || is_less && width > 3 && row.cells.iter().all(|c| !c.trim().is_empty())
            || said.char_indices().skip(6).take(6).any(is_run)
            || !said.is_empty() && said.chars().all(is_piece)
    }

    /// Whether the last cell of the last row says less than those above it: `3.108` of `3.108,41`, or half a day.
    fn is_short(&self, row: &Row, text: &str) -> bool {
        let n = row.cells.len() - 1;
        let money = self.amount.columns().into_iter().chain(self.balance);
        let mut money = money.filter(|c| *c == n).peekable();
        let is_day = n == self.booked || Some(n) == self.valued;
        // How many digits stand behind the point, or how long it is.
        let size = |cell: &str| {
            let digits = |t: &str| t.bytes().filter(u8::is_ascii_digit).count();
            if is_day {
                cell.len()
            } else {
                cell.split_once(self.point)
                    .map_or(0, |(_, part)| digits(part))
            }
        };
        if row.cell(n).is_empty() || money.peek().is_none() && !is_day {
            return false;
        }
        let rows = Rows {
            text: text.get(..row.at).unwrap_or(""),
            at: 0,
            separator: self.separator,
        };
        let head = self.skip + usize::from(!self.heads.is_empty());
        let above = rows.skip(head).filter_map(Result::ok);
        let mut above = above
            .filter(|r| !r.cell(n).is_empty() && !self.is_more(r))
            .map(|r| size(r.cell(n)));
        // As all of them have; if there are none, as many as the currency has.
        let is = size(row.cell(n));
        match above.next() {
            Some(first) => is < first && above.all(|s| s == first),
            // A day with a short year may be one that breaks off.
            None if is_day => is < 9,
            None => is < crate::money::decimals(&self.currency) as usize,
        }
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

/// Reads a table whose columns are described; [`columns`](super::columns()) proposes the description.
///
/// Every row has as many cells as the others, or something is missing in it: then the file is [`Error::Damaged`]. If balances are said, `adds_up` tells whether each follows from the one before it, the oldest line first or last.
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
        if let Some(n) = columns.used().filter(differs).min() {
            return Err(Error::OtherHeads(n, row.cell(n).to_owned()));
        }
    }
    let mut widths = Widths::new(columns);
    let mut last: Option<Row> = None;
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
        widths.check(&row)?;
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
        if columns.foot == 0 {
            last = Some(row);
        }
    }
    widths.only(&out.lines, columns)?;
    // Without an end of its line it may break off.
    if let Some(row) = last.filter(|_| !text.ends_with('\n')) {
        let is_last = |(n, _): &(usize, i64)| n + 1 == out.lines.len();
        let has_balance = balances.iter().any(is_last);
        if columns.is_short(&row, text)
            || !has_balance && balances.len() > 1 && balances.len() + 1 == out.lines.len()
        {
            return Err(Error::Damaged(row.at));
        }
    }
    let mut rest = waiting.len();
    let width = widths.is.map_or(0, |(width, _)| width);
    for row in waiting {
        // A line is never lost among them, nor half of one: without an end nobody knows whether a day would follow.
        rest -= 1;
        let is_open = columns.booked > 0 && rest == 0 && !text.ends_with('\n');
        if columns.has_day(&row, width) || is_open {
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

/// How many cells a row has: as many as the first line, and that is no more than there are heads.
struct Widths {
    heads: usize,
    /// With that of the first line it is known; where that begins.
    is: Option<(usize, usize)>,
}

impl Widths {
    fn new(columns: &Columns) -> Self {
        Self {
            heads: columns.heads.len(),
            is: None,
        }
    }

    /// Empty cells behind the last one do no harm.
    fn check(&mut self, row: &Row) -> Result<(), Error> {
        let count = row.cells.len();
        let first = || {
            let most = if self.heads == 0 { count } else { self.heads };
            (count.min(most), row.at)
        };
        let (width, _) = *self.is.get_or_insert_with(first);
        if count < width || (width..count).any(|n| !row.cell(n).is_empty()) {
            return Err(Error::Damaged(row.at));
        }
        Ok(())
    }

    /// With one line only the heads can say how many there have to be.
    fn only(&self, lines: &[Line], columns: &Columns) -> Result<(), Error> {
        let named = columns.heads.iter().rposition(|h| !h.trim().is_empty());
        match (self.is, lines) {
            (Some((width, at)), [_]) if width < named.map_or(0, |n| n + 1) => {
                Err(Error::Damaged(at))
            }
            _ => Ok(()),
        }
    }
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
