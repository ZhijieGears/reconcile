//! QIF of Quicken: a letter for each field, `^` at the end of each entry.

use jiff::civil::Date;

use super::{Line, Statement, count_line};
use crate::error::Error;
use crate::money::units;

/// How a day of numbers is written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum Days {
    /// `2026-12-31`
    #[default]
    YearFirst,
    /// `31.12.2026`
    DayFirst,
    /// `12/31/2026`
    MonthFirst,
}

impl Days {
    /// Its name in small letters.
    pub fn code(self) -> &'static str {
        match self {
            Self::YearFirst => "year_first",
            Self::DayFirst => "day_first",
            Self::MonthFirst => "month_first",
        }
    }

    /// `6/ 1/94`, `1/ 1'00`, `31.12.2026`, `2026-12-31 10:00`, `20261231`, `31 Dec 2026`. None if it is no such day. A year of two digits is one from 1980 to 2079, none is before 1900.
    pub(super) fn read(self, text: &str) -> Option<Date> {
        let text = text.trim();
        if text.contains(|c: char| c.is_ascii_alphabetic())
            && let Some(day) = named(text)
        {
            return Some(day);
        }
        let mut parts = [0_i16; 3];
        let digits = |text: &str| -> Option<i16> {
            let text = text.trim();
            let is_number =
                (1..=4).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit());
            is_number.then(|| text.parse().ok())?
        };
        let plain = text
            .get(..8)
            .filter(|t| t.bytes().all(|b| b.is_ascii_digit()));
        let mut short = false;
        if let Some(plain) = plain {
            // Without anything between: four of them are the year.
            let cuts = match self {
                Self::YearFirst => [(0, 4), (4, 6), (6, 8)],
                _ => [(0, 2), (2, 4), (4, 8)],
            };
            let after = text.get(8..)?;
            if after.starts_with(|c: char| c.is_ascii_digit()) {
                return None;
            }
            for (part, (from, to)) in parts.iter_mut().zip(cuts) {
                *part = digits(plain.get(from..to)?)?;
            }
        } else {
            let marks = ['/', '-', '.', '\''];
            // What follows the day is the time of day.
            let mut all = text.splitn(3, marks);
            for (n, part) in parts.iter_mut().enumerate() {
                let piece = all.next()?;
                let piece = if n == 2 {
                    let piece = piece.trim_start();
                    let end = piece
                        .find(|c: char| !c.is_ascii_digit())
                        .unwrap_or(piece.len());
                    let (piece, after) = piece.split_at(end);
                    // In some countries there is a point at the end.
                    if !matches!(after, "" | ".") && !after.starts_with([' ', 'T', ',']) {
                        return None;
                    }
                    piece
                } else {
                    piece
                };
                *part = digits(piece)?;
                let is_year = n == if self == Self::YearFirst { 0 } else { 2 };
                match piece.trim().len() {
                    4 if is_year => {}
                    1 | 2 if is_year => short = true,
                    1 | 2 => {}
                    _ => return None,
                }
            }
        }
        let [a, b, c] = parts;
        let (year, month, day) = match self {
            Self::YearFirst => (a, b, c),
            Self::DayFirst => (c, b, a),
            Self::MonthFirst => (c, a, b),
        };
        let year = if short { whole(year) } else { year };
        let day = Date::new(year, month as i8, day as i8).ok();
        day.filter(|_| year >= 1900)
    }

    /// The way in which all of these are days, and whether it is the only one: if others read them, too, they read the same days. None if there is none.
    pub(super) fn found<'a>(all: impl Iterator<Item = &'a str> + Clone) -> Option<(Self, bool)> {
        let fits = |way: Self| all.clone().all(|text| way.read(text).is_some());
        // With points between them nobody writes the month first.
        let is_dotted = |text: &str| {
            let mark = text.find(|c: char| !c.is_ascii_digit() && c != ' ');
            mark.is_some_and(|at| text.get(at..).is_some_and(|t| t.starts_with('.')))
        };
        let is_dotted = all.clone().all(is_dotted) && fits(Self::DayFirst);
        // The likeliest first.
        let ways = [Self::DayFirst, Self::MonthFirst, Self::YearFirst];
        let ways = ways.into_iter();
        let mut ways = ways.filter(|w| fits(*w) && !(is_dotted && *w == Self::MonthFirst));
        let first = ways.next()?;
        let same = |way: Self| all.clone().all(|text| way.read(text) == first.read(text));
        Some((first, ways.all(same)))
    }
}

/// A year of two digits.
fn whole(year: i16) -> i16 {
    if year < 80 { 2000 + year } else { 1900 + year }
}

/// A day with the English name of its month: `31 Dec 2026`, `31-DEC-26`, `December 31, 2026`.
fn named(text: &str) -> Option<Date> {
    const MONTHS: [&str; 12] = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ];
    let mut parts = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|p| !p.is_empty());
    let (a, b, c) = (parts.next()?, parts.next()?, parts.next()?);
    // What follows can only be the time of day.
    if !parts
        .all(|p| p.starts_with(|c: char| c.is_ascii_digit()) || matches!(p, "AM" | "PM" | "UTC"))
    {
        return None;
    }
    let month = |text: &str| {
        let text = text.to_ascii_lowercase();
        let is = |m: &&str| text.len() > 2 && m.starts_with(&text);
        Some(MONTHS.iter().position(is)? as i8 + 1)
    };
    let (day, month, year) = match (month(a), month(b)) {
        (Some(month), _) => (b, month, c),
        (_, Some(month)) if a.len() == 4 => (c, month, a),
        (_, Some(month)) => (a, month, c),
        _ => return None,
    };
    let is_short = year.len() == 2;
    if !(is_short || year.len() == 4) || day.len() > 2 {
        return None;
    }
    let year = year.parse::<i16>().ok()?;
    let year = if is_short { whole(year) } else { year };
    Date::new(year, month, day.parse().ok()?).ok()
}

/// An entry: at which byte it begins, and its fields.
type Record<'a> = (usize, Vec<(char, &'a str)>);

/// What stands under one `!` line.
struct Block<'a> {
    kind: &'a str,
    records: Vec<Record<'a>>,
}

/// Reads the file of Quicken and others, `.qif`. It says neither in which currency it is nor whether 3/4 is in March or April: `days` None is for finding that out, and an error if both can be, as [`Error::Unclear`].
///
/// There is a [`Statement`] for each list of an account; shares, categories and the like are left out.
pub fn qif(
    file: &[u8],
    currency: &str,
    days: Option<Days>,
    lines: usize,
) -> Result<Vec<Statement>, Error> {
    if !crate::entry::is_currency(currency) {
        return Err(Error::BadRules("currency"));
    }
    super::with_letters(file, false, |text| read(text, currency, days, lines))
}

fn read(
    text: &str,
    currency: &str,
    days: Option<Days>,
    lines: usize,
) -> Result<Vec<Statement>, Error> {
    if !text.lines().any(|l| is_head(l.trim())) {
        return Err(Error::UnknownFormat);
    }
    let blocks = blocks(text)?;
    let of = |kind: &str| {
        let kind = kind.to_ascii_lowercase();
        matches!(
            kind.as_str(),
            "type:bank" | "type:cash" | "type:ccard" | "type:oth a" | "type:oth l"
        )
    };
    let mut entries = blocks
        .iter()
        .filter(|b| of(b.kind))
        .flat_map(|b| &b.records);
    let mut dates = entries.clone().flat_map(|(at, r)| {
        let day = r.iter().filter(|(code, _)| *code == 'D');
        day.map(move |(_, said)| (*at, *said))
    });
    let days = match days {
        Some(days) => days,
        None => {
            let all = dates.clone().map(|(_, said)| said);
            match Days::found(all) {
                Some((days, true)) => days,
                _ => {
                    // Whether each can be a day at all.
                    let is_none = |said: &str| {
                        let ways = [Days::YearFirst, Days::DayFirst, Days::MonthFirst];
                        ways.iter().all(|w| w.read(said).is_none())
                    };
                    let bad = dates.find(|(_, said)| is_none(said));
                    return Err(bad.map_or(Error::Unclear("days"), |(at, _)| Error::Damaged(at)));
                }
            }
        }
    };
    let mut count = 0;
    entries.try_for_each(|_| count_line(&mut count, lines))?;
    let mut out = Vec::new();
    let mut account = String::new();
    for block in &blocks {
        if block.kind.eq_ignore_ascii_case("account") {
            // The last one said is that of the next list.
            let said = |r: &Record<'_>| {
                let name = r.1.iter().find(|(code, _)| *code == 'N');
                name.map(|(_, said)| (*said).to_owned())
            };
            account = block
                .records
                .iter()
                .rev()
                .find_map(said)
                .unwrap_or_default();
            continue;
        }
        if !of(block.kind) {
            continue;
        }
        let mut statement = Statement {
            account: account.clone(),
            currency: currency.to_owned(),
            ..Statement::default()
        };
        for (at, record) in &block.records {
            let line = line(record, currency, days).ok_or(Error::Damaged(*at))?;
            // The first one of an account says how much there was, and its name.
            let is_first = statement.lines.is_empty() && statement.opening.is_none();
            if is_first && line.name.eq_ignore_ascii_case("opening balance") {
                statement.opening = Some(line.amount);
                statement.from = line.booked;
                if let ("", Some(name)) = (account.as_str(), line.sort.strip_prefix('[')) {
                    name.trim_end_matches(']')
                        .clone_into(&mut statement.account);
                }
            } else {
                statement.lines.push(line);
            }
        }
        out.push(statement);
    }
    Ok(out)
}

fn is_head(line: &str) -> bool {
    let line = line.to_ascii_lowercase();
    line.starts_with("!type:") || line.starts_with("!account")
}

fn blocks(text: &str) -> Result<Vec<Block<'_>>, Error> {
    let mut out: Vec<Block<'_>> = Vec::new();
    let mut now: Record<'_> = (0, Vec::new());
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let from = at;
        at += line.len();
        let line = line.trim_end();
        let mut letters = line.chars();
        let Some(code) = letters.next() else {
            continue;
        };
        if let Some(kind) = line.strip_prefix('!') {
            if !now.1.is_empty()
                && let Some(block) = out.last_mut()
            {
                block.records.push(std::mem::take(&mut now));
            }
            let kind = kind.trim();
            // Whether lists of accounts follow one another says nothing here.
            if !kind.to_ascii_lowercase().starts_with("option")
                && !kind.to_ascii_lowercase().starts_with("clear")
            {
                out.push(Block {
                    kind,
                    records: Vec::new(),
                });
            }
        } else if code == '^' {
            let record = std::mem::take(&mut now);
            if let (false, Some(block)) = (record.1.is_empty(), out.last_mut()) {
                block.records.push(record);
            }
        } else if code != '#' {
            if out.is_empty() {
                return Err(Error::Damaged(from));
            }
            if now.1.is_empty() {
                now.0 = from;
            }
            now.1.push((code, letters.as_str()));
        }
    }
    if let (false, Some(block)) = (now.1.is_empty(), out.last_mut()) {
        block.records.push(now);
    }
    Ok(out)
}

/// `-1,234.56`: with commas between thousands, as Quicken writes them.
fn amount(text: &str, currency: &str) -> Option<i64> {
    let text = text.trim();
    let is_grouped = text.split_once(',').is_some_and(|(_, after)| {
        let whole = after.split('.').next().unwrap_or("");
        whole.split(',').all(|g| g.len() == 3)
    });
    if is_grouped && crate::money::decimals(currency) == 3 && !text.contains('.') {
        // 1,234 can be both.
        None
    } else if is_grouped {
        units(&text.replace(',', ""), currency)
    } else {
        units(text, currency)
    }
}

fn line(record: &[(char, &str)], currency: &str, days: Days) -> Option<Line> {
    let of = |code: char| {
        record
            .iter()
            .find(|(c, _)| *c == code)
            .map_or("", |(_, s)| s.trim())
    };
    let said = Some(of('T'))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| of('U'));
    let mut line = Line {
        amount: amount(said, currency)?,
        currency: currency.to_owned(),
        booked: Some(days.read(of('D'))?),
        name: of('P').to_owned(),
        sort: of('L').to_owned(),
        ..Line::default()
    };
    line.number(of('N'));
    line.text(of('M'));
    let address: Vec<&str> = record
        .iter()
        .filter(|(c, _)| *c == 'A')
        .map(|(_, s)| s.trim())
        .collect();
    line.text(address.join(" ").trim());
    // What it is split into: what for, text, how much.
    for (code, said) in record {
        if matches!(code, 'S' | 'E') {
            line.text(said);
        }
    }
    Some(line)
}
