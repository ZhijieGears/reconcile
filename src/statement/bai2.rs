//! BAI2, of banks in the United States: "Cash Management Balance Reporting Specifications Version 2", BAI 2005.

use jiff::civil::Date;

use super::{Line, Statement, count_line};
use crate::error::Error;

/// A record with those that go on with it, and where it begins. `/` ends a record, not a text.
struct Record<'a> {
    code: &'a str,
    lines: Vec<&'a str>,
    at: usize,
}

/// Field by field, over the ends of the lines.
struct Fields<'a, 'r> {
    lines: std::slice::Iter<'r, &'a str>,
    rest: Option<&'a str>,
}

impl<'a> Iterator for Fields<'a, '_> {
    type Item = &'a str;

    fn next(&mut self) -> Option<&'a str> {
        let now = match self.rest.take() {
            Some(rest) => rest,
            None => self.lines.next()?,
        };
        let now = now.trim_end().strip_suffix('/').unwrap_or(now);
        let Some((field, rest)) = now.split_once(',') else {
            return Some(now.trim());
        };
        self.rest = Some(rest);
        Some(field.trim())
    }
}

impl<'a> Fields<'a, '_> {
    /// All that is left, commas and all.
    fn text(self) -> String {
        let all = self.rest.into_iter().chain(self.lines.copied());
        let all: Vec<&str> = all
            .map(|t| {
                let t = t.trim();
                t.strip_suffix('/').unwrap_or(t).trim_end()
            })
            .filter(|t| !t.is_empty())
            .collect();
        all.join(" ")
    }

    /// A number the bank counted; None in it if it does not say.
    fn whole(&mut self) -> Option<Option<i64>> {
        let said = self.next()?;
        if said.is_empty() {
            return Some(None);
        }
        said.parse().ok().map(Some)
    }
}

impl<'a> Record<'a> {
    fn fields(&self) -> Fields<'a, '_> {
        Fields {
            lines: self.lines.iter(),
            rest: None,
        }
    }
}

/// A group of accounts of one day.
struct Group {
    day: Date,
    currency: String,
    note: &'static str,
    /// Sums of the accounts, how many there are, and records.
    sum: i128,
    accounts: i64,
    records: i64,
    /// Its first account in the list of all.
    first: usize,
}

pub(super) fn read(file: &str, most: usize) -> Result<Vec<Statement>, Error> {
    let mut out: Vec<Statement> = Vec::new();
    let mut group: Option<Group> = None;
    let mut now: Option<(Statement, i128, i64)> = None;
    let (mut count, mut all, mut groups, mut physical) = (0, 0_i128, 0_i64, 0_i64);
    let (mut begun, mut ended) = (false, false);
    let mut end = 0;
    for record in records(file) {
        let damaged = || Error::Damaged(record.at);
        end = record.at;
        let lines = record.lines.len() as i64;
        physical += lines;
        if let Some(group) = &mut group {
            group.records += lines;
        }
        if let Some((_, _, records)) = &mut now {
            *records += lines;
        }
        let mut fields = record.fields();
        match (record.code, group.as_mut(), now.as_mut()) {
            ("01", None, None) if !begun => begun = true,
            ("02", None, None) if begun => {
                let mut fields = fields.skip(2);
                let status = fields.next().ok_or_else(damaged)?;
                let day = fields.next().and_then(day).ok_or_else(damaged)?;
                let currency = fields.nth(1).filter(|c| !c.is_empty()).unwrap_or("USD");
                group = Some(Group {
                    day,
                    currency: known(currency).ok_or_else(damaged)?,
                    note: match status {
                        "1" => "",
                        "2" => "deletion",
                        "3" => "correction",
                        "4" => "test only",
                        _ => return Err(damaged()),
                    },
                    sum: 0,
                    accounts: 0,
                    records: lines,
                    first: out.len(),
                });
            }
            ("03", Some(group), None) => {
                let (statement, sum) = account(&mut fields, group).ok_or_else(damaged)?;
                now = Some((statement, sum, lines));
            }
            ("16", Some(group), Some((statement, sum, _))) => {
                count_line(&mut count, most)?;
                let (line, amount) = line(fields, statement, group.day).ok_or_else(damaged)?;
                *sum += i128::from(amount);
                match line {
                    Ok(line) => statement.lines.push(line),
                    Err(note) => statement.note(&note),
                }
            }
            ("49", Some(group), Some((statement, sum, records))) => {
                let said = (fields.whole(), fields.whole());
                let (Some(total), Some(lines)) = said else {
                    return Err(damaged());
                };
                statement.sums = Some(is(total, *sum) && is(lines, *records));
                group.sum += total.map_or(*sum, i128::from);
                group.accounts += 1;
                out.extend(now.take().map(|(statement, _, _)| statement));
            }
            ("98", Some(of), None) => {
                let said = [fields.whole(), fields.whole(), fields.whole()];
                let [Some(total), Some(accounts), Some(lines)] = said else {
                    return Err(damaged());
                };
                all += total.map_or(of.sum, i128::from);
                if !is(total, of.sum) || !is(accounts, of.accounts) || !is(lines, of.records) {
                    let of = out.get_mut(of.first..).unwrap_or_default();
                    of.iter_mut().for_each(|s| s.sums = Some(false));
                }
                groups += 1;
                group = None;
            }
            ("99", None, None) if begun => {
                let said = [fields.whole(), fields.whole(), fields.whole()];
                let [Some(total), Some(count), Some(lines)] = said else {
                    return Err(damaged());
                };
                if !is(total, all) || !is(count, groups) || !is(lines, physical) {
                    out.iter_mut().for_each(|s| s.sums = Some(false));
                }
                (begun, ended) = (false, true);
                (all, groups, physical) = (0, 0, 0);
            }
            _ => return Err(damaged()),
        }
    }
    if begun || !ended {
        return Err(Error::Damaged(end.max(file.len())));
    }
    Ok(out)
}

/// Whether the bank counted the same, if it did.
fn is(said: Option<i64>, counted: impl Into<i128>) -> bool {
    said.is_none_or(|said| i128::from(said) == counted.into())
}

/// The records of a file, each with its `88`.
fn records(file: &str) -> impl Iterator<Item = Record<'_>> {
    let mut lines = file
        .split_inclusive('\n')
        .scan(0, |at, line| {
            let from = *at;
            *at += line.len();
            Some((from, line.trim_end_matches(['\r', '\n', '\u{1a}'])))
        })
        .filter(|(_, line)| !line.trim().is_empty())
        .peekable();
    std::iter::from_fn(move || {
        let (at, line) = lines.next()?;
        let (code, rest) = line.split_once(',').unwrap_or((line, ""));
        let mut record = Record {
            code: code.trim(),
            lines: vec![rest],
            at,
        };
        while let Some((_, more)) = lines.next_if(|(_, l)| l.trim_start().starts_with("88,")) {
            record.lines.push(more.trim_start().get(3..).unwrap_or(""));
        }
        Some(record)
    })
}

fn known(currency: &str) -> Option<String> {
    crate::entry::is_currency(currency).then(|| currency.to_owned())
}

/// `251231`
fn day(text: &str) -> Option<Date> {
    if text.len() != 6 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let two = |from: usize| text.get(from..from + 2)?.parse::<i8>().ok();
    let year = i16::from(two(0)?);
    let year = if year < 80 { 2000 + year } else { 1900 + year };
    Date::new(year, two(2)?, two(4)?).ok()
}

/// What funds are free when: 0, 1, 2 and Z say it themselves, the others with more fields. The day, if there is one.
fn funds(fields: &mut Fields<'_, '_>) -> Option<Option<Date>> {
    match fields.next().unwrap_or("") {
        "" | "0" | "1" | "2" | "Z" => {}
        "S" => {
            fields.nth(2)?;
        }
        "V" => {
            let on = fields.next()?;
            // The time of day.
            fields.next()?;
            return if on.is_empty() {
                Some(None)
            } else {
                day(on).map(Some)
            };
        }
        "D" => {
            let count: usize = fields.next()?.parse().ok()?;
            if count > 0 {
                fields.nth(count.checked_mul(2)?.checked_sub(1)?)?;
            }
        }
        _ => return None,
    }
    Some(None)
}

/// An account with its balances, and the sum of all amounts that are said there.
fn account(fields: &mut Fields<'_, '_>, group: &Group) -> Option<(Statement, i128)> {
    let number = fields.next().filter(|n| !n.is_empty())?;
    let currency = match fields.next().unwrap_or("") {
        "" => group.currency.clone(),
        currency => known(currency)?,
    };
    let mut statement = Statement {
        account: number.to_owned(),
        currency,
        from: Some(group.day),
        to: Some(group.day),
        ..Statement::default()
    };
    statement.note(group.note);
    let mut sum = 0;
    // Kind, amount, how many, funds; again and again.
    while let Some(kind) = fields.next() {
        // One comma too many before the end of a line; or no kind, and then nothing that belongs to it.
        if kind.is_empty() {
            continue;
        }
        let amount = fields.next().unwrap_or("");
        fields.next();
        funds(fields)?;
        if amount.is_empty() {
            continue;
        }
        let amount: i64 = amount.parse().ok()?;
        sum += i128::from(amount);
        match kind {
            "010" => statement.opening = Some(amount),
            "015" => statement.closing = Some(amount),
            _ => {}
        }
    }
    Some((statement, sum))
}

/// A line, or a message that is none; and its amount as it is counted.
type Told = (Result<Line, String>, i64);

fn line(mut fields: Fields<'_, '_>, statement: &Statement, day: Date) -> Option<Told> {
    let kind = fields.next()?;
    let number: u16 = kind.parse().ok()?;
    let said = fields.next().unwrap_or("");
    let amount: i64 = if said.is_empty() {
        0
    } else {
        said.parse().ok()?
    };
    let valued = funds(&mut fields)?;
    let comes = match number {
        // Told and no payment.
        890 => {
            fields.nth(1);
            return Some((Err(fields.text()), amount));
        }
        100..=399 | 720..=728 | 920..=959 => true,
        400..=699 | 760 | 960..=999 => false,
        _ => return None,
    };
    let mut line = Line {
        amount: if comes { amount } else { -amount },
        currency: statement.currency.clone(),
        booked: Some(day),
        valued,
        sort: kind.to_owned(),
        ..Line::default()
    };
    // Of the bank, of the customer.
    for _ in 0..2 {
        line.number(super::fixed::some(fields.next().unwrap_or("")));
    }
    line.text(&fields.text());
    Some((Ok(line), amount))
}
