//! How a table is made, found out from the table itself.

use super::Days;
use super::table::{Amount, Columns, Row, Rows, amount, chained};
use super::with_letters;
use crate::entry::is_currency;
use crate::error::Error;

/// What a table probably is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proposal {
    /// For [`table`](super::table()).
    pub columns: Columns,
    /// The balances behind the lines agree with every amount: which column is the amount, and which way it goes, is certain.
    pub proven: bool,
    /// What the file leaves open, to be looked at by somebody: `days` if 3/4 can be in March or April; `point` if 1.234 can be a thousand; `amount`, `booked`, `currency`, `name`, `party` if others could be it as well (a party is then left open); `texts` if it was only taken for the longest; `heads` if there are fewer than columns with something in them; `rows` if some between the lines are none, where [`table`](super::table()) will stop, or the last row looks as if it broke off.
    pub unsure: Vec<&'static str>,
    /// Columns with something in them that are not used.
    pub rest: Vec<usize>,
}

/// Rows that are looked at for a proposal.
const LOOKED_AT: usize = 2_000;

/// Columns a table has at most, and those of money: each is tried with each.
const WIDEST: usize = 300;
const MONEY: usize = 12;

/// Finds out how a table is made, from the table itself: by what stands in the columns, by their heads in many languages, and best of all by the balances, if there are any. `currency` is for tables that do not say it.
///
/// It is a proposal: show it to somebody with the first lines, keep what they decide, and give it to [`table`](super::table()) every time.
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
    // One for each column, so that a row that lacks something is noticed.
    let named = proposal.columns.heads.len();
    if heads.is_some() && named < table.width {
        // Something under no head: one of them may be missing, and the others stand over the wrong columns.
        if (named..table.width).any(|n| table.cells(n).next().is_some()) {
            proposal.unsure.push("heads");
        }
        proposal.columns.heads.resize(table.width, String::new());
    }
    // Rows between the lines that nobody can read as one, or the last of them, which breaks off.
    let is_cut = |r: &Row| {
        let is_full = r.cells.len() >= width && r.cells.last().is_some_and(|c| !c.is_empty());
        !text.ends_with('\n') && !is_full && !proposal.columns.is_more(r)
    };
    if !others.iter().all(|r| proposal.columns.is_more(r))
        || foot.iter().any(|r| proposal.columns.has_day(r, width))
        || foot.last().is_some_and(is_cut)
    {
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
    (Role::Number, &["REFERENCE", "REFERENZ", "REFERENCIA", "RIFERIMENTO", "REFERENCYJNY", "TRANSACTION ID", "END-TO-END", "REF", "KENMERK", "INVOICE", "ORDER", "流水号", "交易单号"]),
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
                part.len() > 4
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
        // `1.234` in a currency with three places can be either.
        let with = |point: char| {
            money
                .iter()
                .flat_map(move |n| self.cells(*n))
                .map(move |t| amount(t, point, self.currency))
        };
        if with('.')
            .zip(with(','))
            .any(|(a, b)| a.is_some() && b.is_some() && a != b)
        {
            unsure.push("point");
        }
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
        // One of the two may be empty this time.
        let maybe = |n: &usize| money.contains(n) || self.cells(*n).next().is_none();
        let half = |role: Role| {
            let all = (0..self.width).filter(maybe);
            self.closest(all, role, &Role::MONEY).first().copied()
        };
        let is_whole = |way: &Amount| {
            let read = |r: &&Row| way.read(r, columns.point, self.currency).is_some();
            self.lines.iter().all(read)
        };
        if let Some((into, out)) = half(Role::Into).zip(half(Role::Out)) {
            let two = Amount::Two { into, out };
            if is_whole(&two) {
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
                let one = named.first().copied().or_else(|| others().next());
                let one = one.ok_or(Error::UnknownFormat)?;
                // Where it is empty another one may be filled.
                let two = |w: &&Amount| matches!(w, Amount::Two { .. }) && is_whole(w);
                if !is_whole(&Amount::One(one))
                    && let Some(two) = ways.iter().find(two)
                {
                    columns.amount = two.clone();
                    return Ok(false);
                }
                one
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

    /// Not always the same, as the own account is; or not said often enough to know.
    fn changes(&self, n: usize) -> bool {
        let mut all = self.cells(n);
        let first = all.next();
        all.clone().next().is_none() || all.any(|c| Some(c) != first)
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
