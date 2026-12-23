//! CODA, of Belgian banks: "Standard for account statements in coded form", Febelfin, version 2.3.

use super::fixed::{Order, Row, minor, rows, some};
use super::{Line, Statement, count_line};
use crate::error::Error;

/// A movement, or a part of one, as it is put together from its records.
#[derive(Default)]
struct Move {
    /// Its number, and that of the part.
    place: String,
    line: Line,
    /// 0 for a whole one.
    detail: u64,
    /// What sort of whole or part it is.
    kind: char,
    /// What is said in the record itself, and in those for further information.
    said: Said,
    more: Vec<Said>,
}

/// What was written, in pieces.
#[derive(Default)]
struct Said {
    is_coded: bool,
    text: String,
}

pub(super) fn read(file: &str, most: usize) -> Result<Vec<Statement>, Error> {
    let mut out: Vec<Statement> = Vec::new();
    let mut now: Option<Statement> = None;
    let mut moves: Vec<Move> = Vec::new();
    let (mut count, mut records) = (0, 0);
    let mut sums = (0_i128, 0_i128);
    for row in rows(file, 128) {
        let damaged = || Error::Damaged(row.at);
        let code = row.cut(1, 1);
        records += u64::from(matches!(code, "1" | "2" | "3" | "8"));
        match (row.cut(1, 2), now.as_mut()) {
            ("00", None) => {
                now = Some(Statement::default());
                (records, sums) = (0, (0, 0));
            }
            (_, Some(statement)) if code == "1" && statement.opening.is_none() => {
                (statement.account, statement.currency) =
                    account(&row, 2, 6).ok_or_else(damaged)?;
                let amount = amount(&row, 43, 44, &statement.currency);
                statement.opening = Some(amount.ok_or_else(damaged)?);
                statement.from = row.day(59, Order::DayFirst).ok_or_else(damaged)?;
                row.said(126, 128).clone_into(&mut statement.number);
            }
            (_, Some(statement)) if statement.opening.is_none() => return Err(damaged()),
            ("21", Some(statement)) => {
                count_line(&mut count, most)?;
                let one = begun(&row, &statement.currency).ok_or_else(damaged)?;
                if one.detail == 0 {
                    let side = if one.line.amount < 0 {
                        &mut sums.0
                    } else {
                        &mut sums.1
                    };
                    *side += i128::from(one.line.amount).abs();
                    finish(statement, &mut moves).ok_or_else(damaged)?;
                }
                moves.push(one);
            }
            ("22", Some(_)) => {
                let one = moves.last_mut().ok_or_else(damaged)?;
                one.said.text.push_str(&filled(&row, 11, 63));
                one.line.number(row.said(64, 98));
                // What it is for by its code, `SALA`, and places that are blank in this version.
                one.line.words(row.said(110, 117));
                one.line.words(row.said(118, 125));
            }
            ("23", Some(_)) => {
                let one = moves.last_mut().ok_or_else(damaged)?;
                let account = row.cut(11, 47);
                // The currency stands behind it.
                let account = account.trim_end();
                let bare = account
                    .rsplit_once(' ')
                    .map_or(account, |(a, _)| a.trim_end());
                bare.clone_into(&mut one.line.party);
                row.said(48, 82).clone_into(&mut one.line.name);
                one.said.text.push_str(&filled(&row, 83, 125));
            }
            (code @ ("31" | "32" | "33"), Some(statement)) => {
                let (from, to) = match code {
                    "31" => (41, 113),
                    "32" => (11, 115),
                    _ => (11, 100),
                };
                let last = moves.last_mut().filter(|m| m.place == row.cut(3, 10));
                let Some(one) = last else {
                    // About nothing that is there.
                    statement.note(row.said(from, to));
                    continue;
                };
                let text = filled(&row, from, to);
                if code == "31" {
                    let is_coded = row.cut(40, 40) == "1";
                    one.more.push(Said { is_coded, text });
                } else {
                    let more = one.more.last_mut().ok_or_else(damaged)?;
                    more.text.push_str(&text);
                }
            }
            (_, Some(statement)) if code == "4" => {
                statement.note(row.said(33, 112));
            }
            (_, Some(statement)) if code == "8" => {
                finish(statement, &mut moves).ok_or_else(damaged)?;
                let amount = amount(&row, 42, 43, &statement.currency);
                statement.closing = Some(amount.ok_or_else(damaged)?);
                statement.to = row.day(58, Order::DayFirst).ok_or_else(damaged)?;
            }
            (_, Some(statement)) if code == "9" => {
                if statement.closing.is_none() {
                    return Err(damaged());
                }
                let sum = |from| row.money(from, from + 14, 3, &statement.currency);
                let (less, more) = (sum(23).ok_or_else(damaged)?, sum(38).ok_or_else(damaged)?);
                let is_whole = row.count(17, 22) == Some(records);
                statement.sums = Some(is_whole && sums == (less.into(), more.into()));
                out.extend(now.take());
            }
            _ => return Err(damaged()),
        }
    }
    if now.is_some() {
        return Err(Error::Damaged(file.len()));
    }
    Ok(out)
}

/// With the blanks at the end: the next piece follows directly.
fn filled(row: &Row<'_>, from: usize, to: usize) -> String {
    let text = row.cut(from, to);
    let missing = (to + 1 - from).saturating_sub(text.chars().count());
    format!("{text}{}", " ".repeat(missing))
}

/// The account and its currency: how it is written says a digit before it.
fn account(row: &Row<'_>, how: usize, from: usize) -> Option<(String, String)> {
    let (long, currency) = match row.cut(how, how) {
        "0" => (12, from + 13),
        "1" | "3" => (34, from + 34),
        "2" => (31, from + 34),
        _ => return None,
    };
    let currency = row.cut(currency, currency + 2);
    crate::entry::is_currency(currency).then(|| {
        (
            row.said(from, from + long - 1).to_owned(),
            currency.to_owned(),
        )
    })
}

/// 0 comes in, 1 goes out; three digits behind the point.
fn amount(row: &Row<'_>, sign: usize, from: usize, currency: &str) -> Option<i64> {
    let amount = minor(row.count(from, from + 14)?, 3, currency)?;
    match row.cut(sign, sign) {
        "0" => Some(amount),
        "1" => Some(-amount),
        _ => None,
    }
}

fn begun(row: &Row<'_>, currency: &str) -> Option<Move> {
    let mut line = Line {
        amount: amount(row, 32, 33, currency)?,
        currency: currency.to_owned(),
        booked: row.day(116, Order::DayFirst)?,
        valued: row.day(48, Order::DayFirst)?,
        // Without the digit for whole or part: family, transaction, category.
        sort: row.said(55, 61).to_owned(),
        ..Line::default()
    };
    line.number(some(row.said(11, 31)));
    Some(Move {
        place: row.cut(3, 10).to_owned(),
        line,
        detail: row.count(7, 10)?,
        kind: row.cut(54, 54).chars().next()?,
        said: Said {
            is_coded: row.cut(62, 62) == "1",
            text: filled(row, 63, 115),
        },
        more: Vec::new(),
    })
}

/// A whole movement with its parts, into the statement. None if there are parts without a whole.
fn finish(statement: &mut Statement, moves: &mut Vec<Move>) -> Option<()> {
    let mut all = std::mem::take(moves).into_iter();
    let Some(whole) = all.next() else {
        return Some(());
    };
    if whole.detail != 0 {
        return None;
    }
    let mut line = whole.done();
    // 1 and 2 are totals of payments, 5 to 7 these payments, 9 the parts of a 7. An 8 says of what one payment is made.
    let mut parts: Vec<Line> = Vec::new();
    let mut inner: Vec<Line> = Vec::new();
    let mut others: Vec<Line> = Vec::new();
    for one in all {
        let kind = one.kind;
        let part = one.done();
        match kind {
            '5'..='7' => {
                replace(&mut parts, &mut inner);
                parts.push(part);
            }
            '9' => inner.push(part),
            _ => others.push(part),
        }
    }
    replace(&mut parts, &mut inner);
    let sum = |list: &[Line]| list.iter().map(|l| i128::from(l.amount)).sum::<i128>();
    if !parts.is_empty() && sum(&parts) == i128::from(line.amount) {
        line.parts = parts;
    } else {
        others.append(&mut parts);
    }
    for other in others {
        other.numbers.iter().for_each(|n| line.number(n));
        other.texts.iter().for_each(|t| line.words(t));
        for (place, said) in [(&mut line.name, other.name), (&mut line.party, other.party)] {
            if place.is_empty() {
                *place = said;
            }
        }
    }
    statement.lines.push(line);
    Some(())
}

/// The parts of the last one instead of it, if they make it whole; else what they say is said by it.
fn replace(parts: &mut Vec<Line>, inner: &mut Vec<Line>) {
    let whole = inner.iter().map(|l| i128::from(l.amount)).sum::<i128>();
    let Some(last) = parts.last_mut().filter(|_| !inner.is_empty()) else {
        return;
    };
    if whole == i128::from(last.amount) {
        parts.pop();
        parts.append(inner);
    } else {
        for one in inner.drain(..) {
            one.numbers.iter().for_each(|n| last.number(n));
            one.texts.iter().for_each(|t| last.text(t));
        }
    }
}

impl Move {
    fn done(mut self) -> Line {
        let line = &mut self.line;
        if self.said.is_coded {
            movement(line, &self.said.text);
        } else {
            line.words(&self.said.text);
        }
        for more in &self.more {
            if more.is_coded {
                information(line, &more.text);
            } else {
                line.words(&more.text);
            }
        }
        self.line
    }
}

/// So many letters from this place on, counted from 0.
fn piece(text: &str, from: usize, count: usize) -> String {
    let piece: String = text.chars().skip(from).take(count).collect();
    piece.trim().to_owned()
}

/// What is said in a movement, each kind in its own places.
fn movement(line: &mut Line, text: &str) {
    let of = |from: usize, count| piece(text, from + 3, count);
    match piece(text, 0, 3).as_str() {
        // The number of an invoice as the payee wanted it.
        "100" => line.number(&of(0, 25)),
        "101" | "102" => line.number(&of(0, 12)),
        "103" => line.number(some(&of(0, 12))),
        "105" => {
            let currency = of(42, 3);
            let amount = of(15, 15).parse().ok();
            if crate::entry::is_currency(&currency)
                && let Some(amount) = amount.and_then(|a| minor(a, 3, &currency))
            {
                line.original(amount, &currency);
            }
            line.number(some(&of(45, 12)));
        }
        "127" => {
            // Creditor, mandate, what was written, and why it was refused.
            line.words(&of(9, 35));
            line.words(&of(44, 35));
            line.words(&of(79, 62));
            if matches!(of(141, 1).as_str(), "1" | "2" | "3" | "4" | "5") {
                line.reversal = true;
                line.reason = of(142, 4);
            }
        }
        _ => line.words(text),
    }
}

/// What is said in further information.
fn information(line: &mut Line, text: &str) {
    let of = |from: usize, count| piece(text, from + 3, count);
    match piece(text, 0, 3).as_str() {
        "001" => {
            // The same as before, but longer.
            let name = of(0, 70);
            if name.starts_with(&line.name) {
                line.name = name;
            } else {
                line.words(&name);
            }
            line.words(&[of(70, 35), of(105, 35)].join(" "));
            line.number(&of(140, 35));
        }
        "008" | "009" if line.name.is_empty() => line.name = of(0, 70),
        _ => line.words(text.get(3..).unwrap_or("")),
    }
}
