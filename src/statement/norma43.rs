//! Cuaderno 43 of Spanish banks: "Información normalizada de cuenta corriente", June 2012.

use super::fixed::{Order, Row, currency, minor, rows, some};
use super::{Line, Statement, count_line};
use crate::error::Error;

/// What the bank counted, to be compared with record 33: lines and sums that go out and come in.
#[derive(Default)]
struct Sums {
    out: (u64, i128),
    into: (u64, i128),
}

pub(super) fn read(file: &str, most: usize) -> Result<Vec<Statement>, Error> {
    let mut out: Vec<Statement> = Vec::new();
    let mut now: Option<(Statement, Sums)> = None;
    let (mut count, mut records) = (0, 0);
    // The text goes on in the next piece if a word fills this one.
    let mut text = String::new();
    for row in rows(file, 80) {
        let damaged = || Error::Damaged(row.at);
        records += 1;
        let code = row.cut(1, 2);
        if code != "23"
            && let Some((statement, _)) = &mut now
            && let Some(line) = statement.lines.last_mut()
        {
            line.words(&std::mem::take(&mut text));
        }
        match (code, now.as_mut()) {
            ("11", None) => {
                let currency = currency(row.cut(48, 50)).ok_or_else(damaged)?;
                now = Some((
                    Statement {
                        account: account(&row),
                        currency: currency.to_owned(),
                        from: row.day(21, Order::YearFirst).ok_or_else(damaged)?,
                        to: row.day(27, Order::YearFirst).ok_or_else(damaged)?,
                        opening: Some(amount(&row, 33, 34, currency).ok_or_else(damaged)?),
                        ..Statement::default()
                    },
                    Sums::default(),
                ));
            }
            ("22", Some((statement, sums))) => {
                count_line(&mut count, most)?;
                let line = line(&row, &statement.currency).ok_or_else(damaged)?;
                let side = if row.cut(28, 28) == "1" {
                    &mut sums.out
                } else {
                    &mut sums.into
                };
                side.0 += 1;
                side.1 += i128::from(line.amount).abs();
                statement.lines.push(line);
            }
            ("23", Some((statement, _))) if !statement.lines.is_empty() => {
                for (from, to) in [(5, 42), (43, 80)] {
                    let piece = row.cut(from, to);
                    text.push_str(piece);
                    if piece.chars().count() < 38 {
                        text.push(' ');
                    }
                }
            }
            ("24", Some((statement, _))) => {
                let line = statement.lines.last_mut().ok_or_else(damaged)?;
                let currency = currency(row.cut(5, 7)).ok_or_else(damaged)?;
                let amount = row.money(8, 21, 2, currency).ok_or_else(damaged)?;
                line.original(amount, currency);
            }
            ("33", Some((statement, sums))) => {
                let currency = statement.currency.as_str();
                let sum = |from| row.money(from, from + 13, 2, currency).map(i128::from);
                let said = Sums {
                    out: (
                        row.count(21, 25).ok_or_else(damaged)?,
                        sum(26).ok_or_else(damaged)?,
                    ),
                    into: (
                        row.count(40, 44).ok_or_else(damaged)?,
                        sum(45).ok_or_else(damaged)?,
                    ),
                };
                statement.sums = Some(said.out == sums.out && said.into == sums.into);
                statement.closing = Some(amount(&row, 59, 60, currency).ok_or_else(damaged)?);
                if account(&row) != statement.account {
                    return Err(damaged());
                }
                out.extend(now.take().map(|(statement, _)| statement));
            }
            // How many records there are, without this one.
            ("88", None) => {
                let said = row.count(21, 26).ok_or_else(damaged)?;
                if said != records - 1 {
                    out.iter_mut().for_each(|s| s.sums = Some(false));
                }
            }
            _ => return Err(damaged()),
        }
    }
    if now.is_some() {
        return Err(Error::Damaged(file.len()));
    }
    Ok(out)
}

/// Bank, office and account.
fn account(row: &Row<'_>) -> String {
    [row.said(3, 6), row.said(7, 10), row.said(11, 20)].join(" ")
}

/// 1 goes out, 2 comes in; two digits behind the point.
fn amount(row: &Row<'_>, sign: usize, from: usize, currency: &str) -> Option<i64> {
    let amount = minor(row.count(from, from + 13)?, 2, currency)?;
    match row.cut(sign, sign) {
        "1" => Some(-amount),
        "2" => Some(amount),
        _ => None,
    }
}

fn line(row: &Row<'_>, currency: &str) -> Option<Line> {
    let common = row.cut(23, 24);
    let mut line = Line {
        amount: amount(row, 28, 29, currency)?,
        currency: currency.to_owned(),
        booked: row.day(11, Order::YearFirst)?,
        valued: row.day(17, Order::YearFirst)?,
        // 14 is what was returned or not paid, 98 what is put right.
        reversal: matches!(common, "14" | "98"),
        sort: [common, row.said(25, 27)].join("/"),
        ..Line::default()
    };
    if line.reversal {
        common.clone_into(&mut line.reason);
    }
    for (from, to) in [(43, 52), (53, 64), (65, 80)] {
        line.number(some(row.said(from, to)));
    }
    Some(line)
}
