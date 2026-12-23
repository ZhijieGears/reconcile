//! CFONB 120, of French banks: "Relevé de compte sur support informatique", July 2004, with the kinds of further information of later years.

use super::fixed::{Order, Row, minor, rows, some};
use super::{Line, Statement, count_line};
use crate::error::Error;

/// A line that is not finished: what is said about it later depends on which way it went.
#[derive(Default)]
struct Open {
    line: Line,
    /// Of who pays and who is paid: name, who is behind, account.
    payer: [String; 3],
    payee: [String; 3],
    text: String,
}

pub(super) fn read(file: &str, most: usize) -> Result<Vec<Statement>, Error> {
    let mut out: Vec<Statement> = Vec::new();
    let mut now: Option<Statement> = None;
    let mut open: Option<Open> = None;
    let mut count = 0;
    for row in rows(file, 120) {
        let damaged = || Error::Damaged(row.at);
        match (row.cut(1, 2), now.as_mut()) {
            ("01", None) => {
                let (amount, currency) = amount(&row).ok_or_else(damaged)?;
                now = Some(Statement {
                    account: account(&row),
                    currency: currency.to_owned(),
                    from: row.day(35, Order::DayFirst).ok_or_else(damaged)?,
                    opening: Some(amount),
                    ..Statement::default()
                });
            }
            (code @ ("04" | "07"), Some(statement)) => {
                if let Some(open) = open.take() {
                    statement.lines.push(open.done());
                }
                let (amount, currency) = amount(&row).ok_or_else(damaged)?;
                let number = row.said(22, 32);
                if !statement.account.ends_with(number) || currency != statement.currency {
                    return Err(damaged());
                }
                let day = row.day(35, Order::DayFirst).ok_or_else(damaged)?;
                if code == "07" {
                    statement.closing = Some(amount);
                    statement.to = day;
                    out.extend(now.take());
                    continue;
                }
                count_line(&mut count, most)?;
                let mut line = Line {
                    amount,
                    currency: currency.to_owned(),
                    booked: day,
                    valued: row.day(43, Order::DayFirst).ok_or_else(damaged)?,
                    sort: row.said(33, 34).to_owned(),
                    reason: some(row.said(41, 42)).to_owned(),
                    ..Line::default()
                };
                line.reversal = !line.reason.is_empty();
                line.number(some(row.said(82, 88)));
                line.number(some(row.said(105, 120)));
                line.text(row.said(49, 79));
                open = Some(Open {
                    line,
                    ..Open::default()
                });
            }
            ("05", Some(_)) => {
                let open = open.as_mut().ok_or_else(damaged)?;
                open.about(&row).ok_or_else(damaged)?;
            }
            _ => return Err(damaged()),
        }
    }
    if now.is_some() {
        return Err(Error::Damaged(file.len()));
    }
    Ok(out)
}

/// Bank, branch and account.
fn account(row: &Row<'_>) -> String {
    [row.said(3, 7), row.said(12, 16), row.said(22, 32)].join(" ")
}

/// The last digit says which way it went, too: `{` and `A` to `I` are 0 to 9 above nought, `}` and `J` to `R` below.
fn amount<'a>(row: &Row<'a>) -> Option<(i64, &'a str)> {
    let currency = row.cut(17, 19);
    if !crate::entry::is_currency(currency) {
        return None;
    }
    let places = u32::try_from(row.count(20, 20)?).ok()?;
    let last = row.cut(104, 104).chars().next()?;
    let signs = "{ABCDEFGHI}JKLMNOPQR";
    let digit = signs.find(last)? as u64;
    let digits = row.count(91, 103)? * 10 + digit % 10;
    let amount = minor(digits, places, currency)?;
    Some((if digit < 10 { amount } else { -amount }, currency))
}

impl Open {
    /// `05`: more about a line, of one kind each.
    fn about(&mut self, row: &Row<'_>) -> Option<()> {
        let (kind, all) = (row.cut(46, 48), row.said(49, 118));
        let (first, second) = (row.said(49, 83), row.said(84, 118));
        let is = |place: &mut String, said: &str| said.clone_into(place);
        let ([payer, before, from], [payee, behind, to]) = (&mut self.payer, &mut self.payee);
        match kind {
            "NPY" => is(payer, all),
            "NPO" => is(before, all),
            "CPY" => is(from, first),
            "NBE" => is(payee, all),
            "NBU" => is(behind, all),
            "CBE" => is(to, first),
            "LCS" => self.line.number(all),
            "RCN" | "REF" => {
                self.line.number(first);
                // What it is for by its code: `SALA`.
                if kind == "RCN" {
                    self.line.text(second);
                } else {
                    self.line.number(second);
                }
            }
            // The text goes on.
            "LC2" if !self.text.is_empty() => {
                self.text.push_str(row.cut(49, 118).trim_end());
            }
            "LCC" | "LC2" => {
                let text = std::mem::take(&mut self.text);
                self.line.words(&text);
                // Blank behind it: the next piece begins with a word.
                row.cut(49, 118).clone_into(&mut self.text);
            }
            "MMO" => {
                let currency = row.cut(49, 51);
                if !crate::entry::is_currency(currency) {
                    return None;
                }
                let places = u32::try_from(row.count(52, 52)?).ok()?;
                let amount = minor(row.count(53, 66)?, places, currency)?;
                self.line.original(amount, currency);
            }
            _ => self.line.text(all),
        }
        Some(())
    }

    fn done(mut self) -> Line {
        let text = std::mem::take(&mut self.text);
        self.line.words(&text);
        // Taken back, the money goes the other way.
        let comes = (self.line.amount > 0) != self.line.reversal;
        let (theirs, ours) = if comes {
            (self.payer, self.payee)
        } else {
            (self.payee, self.payer)
        };
        // Some banks put the other side in one place whichever way it goes, and never say both.
        let is_said = |side: &[String; 3]| side.iter().any(|s| !s.is_empty());
        let [name, behind, account] = if is_said(&theirs) { theirs } else { ours };
        self.line.name = if name.is_empty() { behind } else { name };
        self.line.party = account;
        self.line
    }
}
