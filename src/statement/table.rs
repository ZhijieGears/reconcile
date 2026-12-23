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
    fn columns(&self) -> [usize; 2] {
        match self {
            Self::One(n) | Self::Turned(n) => [*n, *n],
            Self::Two { into, out } => [*into, *out],
            Self::Marked { amount, mark, .. } => [*amount, *mark],
        }
    }
}

/// What a table probably is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proposal {
    /// For [`table`].
    pub columns: Columns,
    /// The balances behind the lines agree with every amount: which column is the amount, and which way it goes, is certain.
    pub proven: bool,
    /// What the file leaves open, to be looked at by somebody: `days` if 3/4 can be in March or April; `amount`, `booked`, `currency`, `name`, `party` if others could be it as well (a party is then left open); `texts` if it was only taken for the longest; `rows` if some between the lines are none, where [`table`] will stop.
    pub unsure: Vec<&'static str>,
    /// Columns with something in them that are not used.
    pub rest: Vec<usize>,
}

/// A row, and at which byte it begins.
struct Row {
    at: usize,
    cells: Vec<String>,
}

impl Row {
    fn cell(&self, n: usize) -> &str {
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
struct Rows<'a> {
    text: &'a str,
    at: usize,
    separator: char,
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
fn amount(text: &str, point: char, currency: &str) -> Option<i64> {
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
    fn used(&self) -> impl Iterator<Item = usize> {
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
    fn is_more(&self, row: &Row) -> bool {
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
    fn read(&self, row: &Row, point: char, currency: &str) -> Option<i64> {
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

/// Reads a table whose columns are described; [`columns`] proposes the description. If balances are said, `adds_up` tells whether each follows from the one before it, the oldest line first or last.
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

struct Chain {
    opening: i64,
    closing: i64,
}

/// Whether every balance follows from the one before it, whichever line is the oldest. None if not, or there are none. Balances stand at the place of their line.
fn chained(amounts: &[i64], balances: &[(usize, i64)]) -> Option<Chain> {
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

/// Rows that are looked at for a proposal.
const LOOKED_AT: usize = 2_000;

/// Columns a table has at most, and those of money: each is tried with each.
const WIDEST: usize = 300;
const MONEY: usize = 12;

/// Finds out how a table is made, from the table itself: by what stands in the columns, by their heads in many languages, and best of all by the balances, if there are any. `currency` is for tables that do not say it.
///
/// It is a proposal: show it to somebody with the first lines, keep what they decide, and give it to [`table`] every time.
pub fn columns(file: &[u8], currency: &str) -> Result<Proposal, Error> {
    if !is_currency(currency) {
        return Err(Error::BadRules("currency"));
    }
    with_letters(file, false, |text| found(text, currency))
}

fn found(text: &str, currency: &str) -> Result<Proposal, Error> {
    // That which makes most rows of the same width.
    let mut best: Option<(usize, usize, char, Vec<Row>)> = None;
    for separator in [';', ',', '\t', '|'] {
        let rows = Rows {
            text,
            at: 0,
            separator,
        };
        let Ok(rows) = rows.take(LOOKED_AT).collect::<Result<Vec<Row>, Error>>() else {
            continue;
        };
        let mut widths: Vec<usize> = rows
            .iter()
            .map(|r| r.cells.len())
            .filter(|w| *w > 1)
            .collect();
        widths.sort_unstable();
        let most = widths.chunk_by(|a, b| a == b).max_by_key(|c| c.len());
        let Some((count, width)) = most.map(|c| (c.len(), c.first().copied().unwrap_or(0))) else {
            continue;
        };
        if best
            .as_ref()
            .is_none_or(|(c, w, _, _)| (count, width) > (*c, *w))
        {
            best = Some((count, width, separator, rows));
        }
    }
    let (_, width, separator, rows) = best.ok_or(Error::UnknownFormat)?;
    // The first line: a day, and an amount.
    let is_line = |row: &Row| {
        let day = |c: &String| any_day(c.trim());
        let money = |c: &String| any_amount(c.trim(), currency);
        row.cells.len() + 1 >= width && row.cells.iter().any(day) && row.cells.iter().any(money)
    };
    let first = rows.iter().position(is_line).ok_or(Error::UnknownFormat)?;
    let last = rows.iter().rposition(is_line).ok_or(Error::UnknownFormat)?;
    // What stands behind the last line of all, not only of those that are looked at.
    let mut foot = Vec::new();
    let all = Rows {
        text,
        at: 0,
        separator,
    };
    for row in all.skip(first) {
        let row = row?;
        if is_line(&row) {
            foot.clear();
        } else {
            foot.push(row);
        }
    }
    // Above it, but for rows with an amount that lack a day, are the heads.
    let is_head = |r: &Row| {
        let money = |c: &String| any_amount(c.trim(), currency);
        r.cells.len() + 1 >= width
            && r.cells.iter().filter(|c| !c.trim().is_empty()).count() > 1
            && !r.cells.iter().any(money)
    };
    let lacking = |r: &&Row| {
        !is_head(r)
            && r.cells.len() + 1 >= width
            && r.cells.iter().any(|c| any_amount(c.trim(), currency))
    };
    let above = rows.get(..first).unwrap_or_default();
    let head = first - above.iter().rev().take_while(lacking).count();
    let heads = head
        .checked_sub(1)
        .and_then(|n| rows.get(n))
        .filter(|r| is_head(r));
    let first = if heads.is_some() { head } else { first };
    let (lines, others): (Vec<&Row>, Vec<&Row>) = rows
        .get(first..=last)
        .unwrap_or_default()
        .iter()
        .partition(|r| is_line(r));
    let table = Table {
        lines: &lines,
        heads: heads
            .map(|r| r.cells.iter().map(|h| h.trim().to_owned()).collect())
            .unwrap_or_default(),
        width: lines.iter().map(|r| r.cells.len()).max().unwrap_or(0),
        currency,
    };
    if table.width > WIDEST {
        return Err(Error::UnknownFormat);
    }
    let mut proposal = table.proposal()?;
    // Rows between the lines that nobody can read as one.
    if !others.iter().all(|r| proposal.columns.is_more(r)) {
        proposal.unsure.push("rows");
    }
    proposal.columns.separator = separator;
    proposal.columns.skip = first - usize::from(heads.is_some());
    let behind = foot.iter().skip_while(|r| proposal.columns.is_more(r));
    proposal.columns.foot = behind.count();
    Ok(proposal)
}

const ALL_DAYS: [Days; 3] = [Days::YearFirst, Days::DayFirst, Days::MonthFirst];

fn any_day(text: &str) -> bool {
    ALL_DAYS.iter().any(|d| d.read(text).is_some())
}

fn any_amount(text: &str, currency: &str) -> bool {
    ['.', ',']
        .iter()
        .any(|p| amount(text, *p, currency).is_some())
}

/// What a column may hold, by its head.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Role {
    Booked,
    Valued,
    Amount,
    Into,
    Out,
    Balance,
    Currency,
    Number,
    Text,
    Name,
    Party,
    /// The account the table is about.
    Own,
    Sort,
}

impl Role {
    /// What is written like this can only be one of a few.
    const DAYS: [Self; 2] = [Self::Valued, Self::Booked];
    const MONEY: [Self; 4] = [Self::Balance, Self::Into, Self::Out, Self::Amount];
    const WORDS: [Self; 7] = [
        Self::Currency,
        Self::Number,
        Self::Text,
        Self::Name,
        Self::Party,
        Self::Own,
        Self::Sort,
    ];
}

/// Parts of heads as banks have them, in English, German, French, Spanish, Italian, Dutch, Portuguese, Polish, Czech, Hungarian, Swedish, Danish, Chinese and Japanese. The first that fits counts: the closer ones stand before the wider ones.
#[rustfmt::skip]
const HEADS: &[(Role, &[&str])] = &[
    (Role::Balance, &["BALANCE", "SALDO", "SOLDE", "KONTOSTAND", "ZUSTATEK", "EGYENLEG", "余额", "残高"]),
    (Role::Valued, &["VALUE DATE", "VALUTADATUM", "WERTSTELLUNG", "VALUTA", "DATE DE VALEUR", "DATE VALEUR", "FECHA VALOR", "F. VALOR", "DATA VALOR", "RENTEDATUM", "DATA WALUTY", "ERTEKNAP", "INTEREST DATE", "VALUE"]),
    (Role::Into, &["CREDIT", "PAID IN", "MONEY IN", "DEPOSIT", "HABEN", "ABONO", "HABER", "ENTRATE", "ACCREDITI", "AVERE", "GUTSCHRIFT", "CREDITO", "BIJ", "收入", "入金", "预け入れ"]),
    (Role::Out, &["DEBIT", "PAID OUT", "MONEY OUT", "WITHDRAWAL", "SOLL", "CARGO", "DEBE", "USCITE", "ADDEBITI", "DARE", "LASTSCHRIFT", "DEBITO", "支出", "出金", "引き出し"]),
    (Role::Amount, &["BUCHUNGSBETRAG", "AMOUNT", "BETRAG", "UMSATZ", "MONTANT", "IMPORTE", "IMPORTO", "BEDRAG", "VALOR", "KWOTA", "CASTKA", "OSSZEG", "BELOPP", "BELOB", "金额", "金額"]),
    (Role::Booked, &["BOOKING DATE", "POSTING DATE", "BUCHUNGSTAG", "BUCHUNGSDATUM", "DATA KSIEGOWANIA", "DATE", "DATUM", "DATA", "FECHA", "DATO", "DAG", "日期", "交易时间", "取引日", "日付"]),
    (Role::Currency, &["BUCHUNGSWAHRUNG", "ACCOUNT CURRENCY", "CURRENCY", "WAHRUNG", "DEVISE", "DIVISA", "MONEDA", "VALUTA", "WALUTA", "MUNT", "MENA", "DEVIZANEM", "MOEDA", "币种", "通貨"]),
    (Role::Party, &["TEGENREKENING", "REKENINGNUMMER TEGENPARTIJ", "GEGENKONTO", "COUNTERPARTY ACCOUNT", "COUNTERACCOUNT NUMBER", "CISLO PROTIUCTU", "PARTNER SZAMLASZAMA", "对方账号"]),
    (Role::Own, &["AUFTRAGGEBERKONTO", "AUFTRAGSKONTO", "OWN ACCOUNT", "EIGEN", "CARD NUMBER", "KARTENNUMMER", "KREDITKARTE"]),
    (Role::Text, &["DESCRIPTION", "BESCHREIBUNG", "VERWENDUNGSZWECK", "BUCHUNGSTEXT", "PURPOSE", "MEMO", "MESSAGE", "DETAILS", "NARRATIVE", "PARTICULARS", "REMITTANCE", "LIBELLE", "CONCEPTO", "OBSERVACIONES", "DESCRIZIONE", "CAUSALE", "OMSCHRIJVING", "MEDEDELING", "DESCRICAO", "HISTORICO", "TYTUL", "OPIS", "ZPRAVA", "KOZLEMENY", "TEXT", "摘要", "备注", "用途", "摘 要"]),
    (Role::Name, &["NAAM TEGENPARTIJ", "COUNTERPARTY NAME", "COUNTERACCOUNT NAME", "NAZEV PROTIUCTU", "PARTNER NEVE", "BEGUNSTIGTER", "ZAHLUNGSPFLICHTIGER", "ZAHLUNGSEMPFANGER", "EMPFANGER", "PAYEE", "PAYER", "BENEFICIARY", "MERCHANT", "BENEFICIAIRE", "BENEFICIARIO", "AUFTRAGGEBER", "ORDENANTE", "NADAWCA", "ODBIORCA", "MOTTAGARE", "对方户名", "对方名称", "NAME", "NAAM", "NOME", "COUNTERPARTY"]),
    (Role::Party, &["ACCOUNT NUMBER", "KONTONUMMER", "IBAN", "COMPTE", "CUENTA", "RACHUN"]),
    (Role::Number, &["REFERENCE", "REFERENZ", "REFERENCIA", "RIFERIMENTO", "TRANSACTION ID", "END-TO-END", "REF", "KENMERK", "INVOICE", "ORDER", "流水号", "交易单号"]),
    (Role::Sort, &["TYPE", "TYP", "UMSATZART", "ART", "TIPO", "TIPUSA", "SOORT", "CODE", "KIND"]),
];

struct Table<'a> {
    lines: &'a [&'a Row],
    heads: Vec<String>,
    width: usize,
    currency: &'a str,
}

impl Table<'_> {
    /// What a column is by its head, if it can only be one of these, and how close that is: less is closer.
    fn role(&self, n: usize, among: &[Role]) -> Option<(Role, usize)> {
        let head = crate::names::large(self.heads.get(n)?);
        let has = |part: &str| {
            // Short ones are whole words: `REF` is not in `PREFERENCE`.
            head.match_indices(part).any(|(at, _)| {
                let before = head.get(..at).and_then(|b| b.chars().next_back());
                let behind = head.get(at + part.len()..).and_then(|b| b.chars().next());
                part.len() > 5
                    || [before, behind]
                        .iter()
                        .flatten()
                        .all(|c| !c.is_alphabetic())
            })
        };
        let all = HEADS
            .iter()
            .flat_map(|(role, parts)| parts.iter().map(|p| (*role, *p)));
        let mut all = all
            .enumerate()
            .filter(|(_, (role, _))| among.contains(role));
        let (rank, (role, _)) = all.find(|(_, (_, part))| has(part))?;
        Some((role, rank))
    }

    /// Of these the ones whose head says most closely that they are this.
    fn closest(&self, of: impl Iterator<Item = usize>, role: Role, among: &[Role]) -> Vec<usize> {
        let ranked = of.filter_map(|n| {
            let (is, rank) = self.role(n, among)?;
            (is == role).then_some((rank, n))
        });
        let ranked: Vec<(usize, usize)> = ranked.collect();
        let best = ranked.iter().map(|(rank, _)| *rank).min();
        let best = ranked.iter().filter(|(rank, _)| Some(*rank) == best);
        best.map(|(_, n)| *n).collect()
    }

    fn cells(&self, n: usize) -> impl Iterator<Item = &str> + Clone {
        self.lines
            .iter()
            .map(move |r| r.cell(n))
            .filter(|c| !c.is_empty())
    }

    /// Whether all that stands there is like this, and there is something.
    fn all(&self, n: usize, is: impl Fn(&str) -> bool) -> bool {
        self.cells(n).next().is_some() && self.cells(n).all(is)
    }

    fn proposal(&self) -> Result<Proposal, Error> {
        let mut unsure = Vec::new();
        let every = || 0..self.width;
        // A day is in every line.
        let is_full = |n: &usize| self.cells(*n).count() == self.lines.len();
        let dates: Vec<usize> = every().filter(|n| self.all(*n, any_day)).collect();
        let full: Vec<usize> = dates.iter().copied().filter(is_full).collect();
        let first = *full.first().ok_or(Error::UnknownFormat)?;
        let named = self.closest(full.iter().copied(), Role::Booked, &Role::DAYS);
        let booked = *named.first().unwrap_or(&first);
        if full.len() > 1 && named.len() != 1 {
            unsure.push("booked");
        }
        let others = dates.iter().copied().filter(|n| *n != booked);
        let valued = self
            .closest(others, Role::Valued, &Role::DAYS)
            .first()
            .copied();
        let used = [Some(booked), valued].into_iter().flatten();
        let texts: Vec<&str> = used.flat_map(|n| self.cells(n)).collect();
        let (days, is_only) = Days::found(texts.iter().copied()).ok_or(Error::UnknownFormat)?;
        if !is_only {
            unsure.push("days");
        }

        // Which point it is says what cannot be read with the other one.
        let is_money =
            |n: usize, point: char| self.all(n, |t| amount(t, point, self.currency).is_some());
        let money = |point: char| -> Vec<usize> {
            let all = every().filter(|n| !dates.contains(n) && is_money(*n, point));
            all.collect()
        };
        let (dots, commas) = (money('.'), money(','));
        let (point, mut money) = if commas.len() > dots.len() {
            (',', commas)
        } else {
            ('.', dots)
        };
        // Numbers of invoices are plain digits, too: amounts mostly have cents.
        let has_cents = |n: &usize| {
            crate::money::decimals(self.currency) == 0 || self.cells(*n).any(|t| t.contains(point))
        };
        let is_named = |n: &usize| self.role(*n, &Role::MONEY).is_some();
        if money.iter().any(|n| has_cents(n) || is_named(n)) {
            money.retain(|n| has_cents(n) || is_named(n));
        }
        money.truncate(MONEY);
        let mut columns = Columns {
            separator: ',',
            skip: 0,
            foot: 0,
            heads: self.heads.clone(),
            days,
            point,
            booked,
            valued,
            amount: Amount::One(0),
            balance: None,
            currency: self.currency.to_owned(),
            currencies: None,
            numbers: Vec::new(),
            texts: Vec::new(),
            name: None,
            party: None,
            sort: None,
        };
        let proven = self.money(&money, &mut columns, &mut unsure)?;
        let mut rest = self.others(&dates, &money, &mut columns, &mut unsure);
        let used: Vec<usize> = columns.used().collect();
        rest.retain(|n| !used.contains(n));
        Ok(Proposal {
            columns,
            proven,
            unsure,
            rest,
        })
    }

    /// Which is the amount: that from which the balances follow, else by the heads. Whether the balances prove it.
    fn money(
        &self,
        money: &[usize],
        columns: &mut Columns,
        unsure: &mut Vec<&'static str>,
    ) -> Result<bool, Error> {
        let mut ways: Vec<Amount> = money.iter().map(|n| Amount::One(*n)).collect();
        let by = |role: Role| {
            money.iter().copied().filter(move |n| {
                self.role(*n, &Role::MONEY)
                    .is_some_and(|(is, _)| is == role)
            })
        };
        // Two that are never both filled.
        for into in money {
            for out in money {
                let two = Amount::Two {
                    into: *into,
                    out: *out,
                };
                if into != out
                    && self.lines.iter().all(|r| {
                        r.cell(*into).is_empty() != r.cell(*out).is_empty()
                            || two.read(r, columns.point, self.currency).is_some()
                    })
                {
                    ways.push(two);
                }
            }
        }
        // Nothing below nought.
        let is_plain = |n: usize| {
            let read = |t| amount(t, columns.point, self.currency);
            self.cells(n).all(|t| read(t).is_some_and(|a| a >= 0))
        };
        // One without signs, and one that has only two different words.
        let mut marks = 0;
        for mark in 0..self.width {
            let mut words: Vec<&str> = self.cells(mark).collect();
            let count = words.len();
            words.sort_unstable();
            words.dedup();
            let [one, two] = words[..] else {
                continue;
            };
            let is_other = money.contains(&mark) || self.all(mark, any_day);
            if is_other || count != self.lines.len() || marks > MONEY {
                continue;
            }
            marks += 1;
            for amount in money.iter().filter(|n| is_plain(**n)) {
                for (into, out) in [(one, two), (two, one)] {
                    ways.push(Amount::Marked {
                        amount: *amount,
                        mark,
                        into: into.to_owned(),
                        out: out.to_owned(),
                    });
                }
            }
        }
        ways.extend(money.iter().map(|n| Amount::Turned(*n)));
        // Proven by the balances, with three lines at least, if they follow from nothing else.
        let mut proven: Vec<(Vec<i64>, &Amount, usize)> = Vec::new();
        for way in ways.iter().filter(|_| self.lines.len() > 2) {
            let read = |r: &&Row| way.read(r, columns.point, self.currency);
            let Some(amounts) = self.lines.iter().map(read).collect::<Option<Vec<i64>>>() else {
                continue;
            };
            if amounts.iter().filter(|a| **a != 0).count() < 2 {
                continue;
            }
            for balance in money.iter().filter(|b| !way.columns().contains(b)) {
                let said = self.lines.iter().enumerate().filter_map(|(n, r)| {
                    Some((n, amount(r.cell(*balance), columns.point, self.currency)?))
                });
                let said: Vec<(usize, i64)> = said.collect();
                if said.len() > 2 && chained(&amounts, &said).is_some() {
                    proven.push((amounts.clone(), way, *balance));
                }
            }
        }
        if let Some((amounts, way, balance)) = proven.first() {
            let is_only = proven.iter().all(|(a, _, b)| a == amounts && b == balance);
            columns.amount = (*way).clone();
            columns.balance = Some(*balance);
            if !is_only {
                unsure.push("amount");
            }
            return Ok(is_only);
        }
        columns.balance = by(Role::Balance).next();
        let two = by(Role::Into).next().zip(by(Role::Out).next());
        if let Some((into, out)) = two {
            let two = Amount::Two { into, out };
            if ways.contains(&two) {
                columns.amount = two;
                return Ok(false);
            }
        }
        let others = || {
            money
                .iter()
                .copied()
                .filter(|n| Some(*n) != columns.balance)
        };
        let named = self.closest(money.iter().copied(), Role::Amount, &Role::MONEY);
        let found = match (&named[..], others().count()) {
            ([one], _) => *one,
            (_, 1) => others().next().ok_or(Error::UnknownFormat)?,
            _ => {
                unsure.push("amount");
                named
                    .first()
                    .copied()
                    .or_else(|| others().next())
                    .ok_or(Error::UnknownFormat)?
            }
        };
        columns.amount = Amount::One(found);
        // Perhaps another column says which way it went.
        let is_plain = is_plain(found);
        let marked = |w: &&Amount| matches!(w, Amount::Marked { amount, into, out, .. } if *amount == found && is_mark(into, out));
        if let Some(way) = ways.iter().find(marked).filter(|_| is_plain) {
            columns.amount = way.clone();
        } else if is_plain && !unsure.contains(&"amount") {
            // Whether it came in or went out nobody says.
            unsure.push("amount");
        }
        Ok(false)
    }

    /// What is no day and no amount. What is left.
    fn others(
        &self,
        dates: &[usize],
        money: &[usize],
        columns: &mut Columns,
        unsure: &mut Vec<&'static str>,
    ) -> Vec<usize> {
        let used: Vec<usize> = columns.used().collect();
        let of = |n: usize| self.role(n, &Role::WORDS);
        let is = |n: usize, role: Role| of(n).is_some_and(|(is, _)| is == role);
        // Those without anything in them may have something next time, if their head says what.
        let free = |n: &usize| {
            let is_number = !money.contains(n) || is(*n, Role::Number);
            !used.contains(n)
                && !dates.contains(n)
                && is_number
                && (of(*n).is_some() || self.cells(*n).next().is_some())
        };
        let free: Vec<usize> = (0..self.width).filter(free).collect();
        let every = || free.iter().copied();

        // Two that are as good as each other: somebody has to say which.
        let mut one = |found: Vec<usize>, what: &'static str| {
            if found.len() > 1 {
                unsure.push(what);
            }
            found.first().copied()
        };
        // Whatever stands at the amount counts more than a column that may be about another one.
        let heads = columns.amount.columns().into_iter().chain(columns.balance);
        let words = heads
            .filter_map(|n| self.heads.get(n))
            .flat_map(|h| h.split(|c: char| !c.is_alphabetic()));
        let mut said: Vec<&str> = words.filter(|w| super::fixed::is_known(w)).collect();
        said.dedup();
        if let [code] = said[..] {
            code.clone_into(&mut columns.currency);
        } else {
            let all: Vec<usize> = every().filter(|n| self.all(*n, is_currency)).collect();
            let named = self.closest(all.iter().copied(), Role::Currency, &Role::WORDS);
            columns.currencies = one(if named.is_empty() { all } else { named }, "currency");
        }
        // The own account is always the same.
        let ibans =
            every().filter(|n| self.all(*n, super::mt940::is_iban_written) && !is(*n, Role::Own));
        let named = every().filter(|n| self.changes(*n));
        let named = self.closest(named, Role::Party, &Role::WORDS);
        let party = if named.is_empty() {
            ibans.filter(|n| self.changes(*n)).collect()
        } else {
            named
        };
        let is_open = party.len() > 1;
        // Who pays and who is paid: one of them is the owner of the account.
        columns.party = one(party, "party").filter(|_| !is_open);
        columns.name = one(self.closest(every(), Role::Name, &Role::WORDS), "name");
        columns.sort = self
            .closest(every(), Role::Sort, &Role::WORDS)
            .first()
            .copied();
        let taken = [columns.party, columns.currencies];
        let left = |n: &usize| !taken.contains(&Some(*n));
        columns.numbers = every()
            .filter(left)
            .filter(|n| is(*n, Role::Number))
            .collect();
        columns.texts = every()
            .filter(left)
            .filter(|n| is(*n, Role::Text))
            .collect();
        let used: Vec<usize> = columns.used().collect();
        let filled = |n: &usize| !used.contains(n) && self.cells(*n).next().is_some();
        let rest: Vec<usize> = (0..self.width).filter(filled).collect();
        // Whatever is written longest is what was written to it.
        if columns.texts.is_empty() {
            let long =
                |n: &usize| self.cells(*n).map(str::len).sum::<usize>() / self.lines.len().max(1);
            let words = rest
                .iter()
                .copied()
                .filter(|n| free.contains(n) && !is(*n, Role::Own));
            if let Some(n) = words.max_by_key(long).filter(|n| long(n) > 10) {
                columns.texts.push(n);
                unsure.push("texts");
            }
        }
        rest
    }

    /// Not always the same: the own account is.
    fn changes(&self, n: usize) -> bool {
        let mut all = self.cells(n);
        let first = all.next();
        self.lines.len() == 1 || all.any(|c| Some(c) != first)
    }
}

/// Words that say which way it went: in, then out.
fn is_mark(into: &str, out: &str) -> bool {
    const MARKS: [(&str, &str); 16] = [
        ("C", "D"),
        ("CR", "DR"),
        ("CR", "DB"),
        ("CRDT", "DBIT"),
        ("CREDIT", "DEBIT"),
        ("H", "S"),
        ("HABEN", "SOLL"),
        ("+", "-"),
        ("BIJ", "AF"),
        ("IN", "OUT"),
        ("I", "O"),
        ("INFLOW", "OUTFLOW"),
        ("CREDITO", "DEBITO"),
        ("收入", "支出"),
        ("贷", "借"),
        ("入金", "出金"),
    ];
    let (into, out) = (crate::names::large(into), crate::names::large(out));
    MARKS.iter().any(|(a, b)| *a == into && *b == out)
}
