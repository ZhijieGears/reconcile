//! SWIFT: MT940 of the end of the day, MT942 of the day.

use jiff::civil::Date;

use super::{Line, Statement};
use crate::error::{Error, Limit};
use crate::money::units;

/// A field: its tag, what it says, where it begins.
struct Field<'a> {
    tag: &'a str,
    lines: Vec<&'a str>,
    at: usize,
}

impl Field<'_> {
    fn first(&self) -> &str {
        self.lines.first().copied().unwrap_or("").trim()
    }
}

pub(super) fn read(file: &str, most: usize) -> Result<Vec<Statement>, Error> {
    let mut out: Vec<Statement> = Vec::new();
    let mut count = 0;
    // Whether the last statement goes on with the next message.
    let mut goes_on = false;
    let mut message: Vec<Field<'_>> = Vec::new();
    let mut all = fields(file).peekable();
    while let Some(field) = all.next() {
        count += usize::from(field.tag == "61");
        if count > most {
            return Err(Error::TooLarge(Limit::Entries));
        }
        message.push(field);
        if all.peek().is_none_or(|f| f.tag == "20") {
            let end = all.peek().map_or(file.len(), |f| f.at);
            let (statement, begins, ends) = one(&message, end)?;
            message.clear();
            match out.last_mut() {
                Some(last)
                    if goes_on
                        && !begins
                        && last.account == statement.account
                        && last.closing == statement.opening =>
                {
                    last.closing = statement.closing;
                    last.to = statement.to;
                    last.lines.extend(statement.lines);
                    last.notes.extend(statement.notes);
                    last.sums = match (last.sums, statement.sums) {
                        (Some(one), Some(two)) => Some(one && two),
                        (one, two) => one.or(two),
                    };
                }
                _ => out.push(statement),
            }
            goes_on = !ends;
        }
    }
    Ok(out)
}

/// The fields in the texts of all messages.
fn fields(file: &str) -> impl Iterator<Item = Field<'_>> {
    let mut lines = file.split_inclusive('\n').scan(0, |at, line| {
        let from = *at;
        *at += line.len();
        Some((from, line.trim_end_matches(['\r', '\n'])))
    });
    let mut next: Option<Field<'_>> = None;
    std::iter::from_fn(move || {
        for (at, line) in lines.by_ref() {
            // `{4:` before the first field, `-}` after the last.
            if let Some((tag, text)) = tagged(line.rsplit_once("{4:").map_or(line, |(_, l)| l)) {
                let field = Field {
                    tag,
                    lines: vec![text],
                    at,
                };
                if let Some(done) = next.replace(field) {
                    return Some(done);
                }
            } else if line == "-" || line.starts_with("-}") || line.starts_with("{1:") {
                if let Some(done) = next.take() {
                    return Some(done);
                }
            } else if let Some(field) = &mut next {
                field.lines.push(line);
            }
        }
        next.take()
    })
}

/// `:60F:C2512...`: the tag, and what follows.
fn tagged(line: &str) -> Option<(&str, &str)> {
    let (tag, text) = line.strip_prefix(':')?.split_once(':')?;
    // Not any two digits: texts are broken in the middle of a time of day.
    const TAGS: [&str; 20] = [
        "20", "21", "25", "25P", "28", "28C", "NS", "13", "13D", "34F", "60F", "60M", "61", "86",
        "62F", "62M", "64", "65", "90C", "90D",
    ];
    TAGS.contains(&tag).then_some((tag, text))
}

/// One message, and where it ends; whether a statement begins and whether it ends with it.
fn one(fields: &[Field<'_>], end: usize) -> Result<(Statement, bool, bool), Error> {
    let mut statement = Statement::default();
    let (mut begins, mut ends) = (true, true);
    let mut before = "";
    let mut counts = Vec::new();
    for field in fields {
        let damaged = || Error::Damaged(field.at);
        match field.tag {
            "20" => statement.number = field.first().to_owned(),
            "25" | "25P" => statement.account = field.first().to_owned(),
            "28C" | "28" => {
                // The number of the statement, and that of the message in it.
                let number = field.first();
                number
                    .split_once('/')
                    .map_or(number, |n| n.0)
                    .clone_into(&mut statement.number);
            }
            "60F" | "60M" => {
                let (amount, currency, day) = balance(field.first()).ok_or_else(damaged)?;
                statement.from = Some(day);
                statement.opening = Some(amount);
                statement.currency = currency;
                begins = field.tag == "60F";
            }
            "62F" | "62M" => {
                let (amount, _, day) = balance(field.first()).ok_or_else(damaged)?;
                statement.to = Some(day);
                statement.closing = Some(amount);
                ends = field.tag == "62F";
            }
            // The least amount that is told: MT942 says its currency nowhere else.
            "34F" if statement.currency.is_empty() => {
                field
                    .first()
                    .get(..3)
                    .ok_or_else(damaged)?
                    .clone_into(&mut statement.currency);
            }
            "61" => statement
                .lines
                .push(booked(field, &statement.currency).ok_or_else(damaged)?),
            // Behind a line it belongs to it, else to the whole.
            "86" if matches!(before, "61") => {
                if let Some(line) = statement.lines.last_mut() {
                    about(line, field);
                }
            }
            "86" => statement.note(&field.lines.join(" ")),
            // What the bank counted of what goes out, and of what comes in.
            "90D" | "90C" => {
                let comes = field.tag == "90C";
                let is = counted(field.first(), comes, &statement).ok_or_else(damaged)?;
                statement.sums = Some(statement.sums.unwrap_or(true) && is);
                counts.push(comes);
            }
            _ => {}
        }
        before = field.tag;
    }
    // Counted on one side only: of the other one nothing is known.
    let is_known = |l: &Line| l.pending || counts.contains(&(l.amount > 0));
    if statement.sums == Some(true) && !statement.lines.iter().all(is_known) {
        statement.sums = None;
    }
    // What says how much there was says how much there is: else the rest is missing.
    if statement.opening.is_some() && statement.closing.is_none() {
        return Err(Error::Damaged(end));
    }
    if statement.currency.is_empty() || !statement.currency.bytes().all(|b| b.is_ascii_uppercase())
    {
        return Err(Error::Damaged(fields.first().map_or(0, |f| f.at)));
    }
    Ok((statement, begins, ends))
}

/// `12EUR1234,56`: whether there are so many lines with so much.
fn counted(text: &str, comes: bool, statement: &Statement) -> Option<bool> {
    let end = text.find(|c: char| !c.is_ascii_digit())?;
    let (count, rest) = text.split_at_checked(end)?;
    let amount = units(rest.get(3..)?.trim(), rest.get(..3)?)?;
    let lines = statement.lines.iter().filter(|l| (l.amount > 0) == comes);
    let sum: i128 = lines.clone().map(|l| i128::from(l.amount).abs()).sum();
    Some(count.parse() == Ok(lines.count()) && sum == i128::from(amount))
}

/// `C251231EUR1234,56`
fn balance(text: &str) -> Option<(i64, String, Date)> {
    let currency = text.get(7..10)?;
    let day = day(text.get(1..7)?)?;
    let amount = text.get(10..)?.trim();
    // There always is a comma: without one it breaks off.
    if !amount.contains(',') || amount.contains(['.', '-', '+']) {
        return None;
    }
    let amount = units(amount, currency)?;
    match text.get(..1)? {
        "C" => Some((amount, currency.to_owned(), day)),
        "D" => Some((-amount, currency.to_owned(), day)),
        _ => None,
    }
}

/// `251231`
fn day(text: &str) -> Option<Date> {
    if text.len() != 6 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let year = text.get(..2)?.parse::<i16>().ok()?;
    // No bank has files from before 1980.
    let year = if year < 80 { 2000 + year } else { 1900 + year };
    dated(
        year,
        text.get(2..4)?.parse().ok()?,
        text.get(4..6)?.parse().ok()?,
    )
}

/// Banks count every month as 30 days, and have a 30th of February.
fn dated(year: i16, month: i8, day: i8) -> Option<Date> {
    let last = Date::new(year, month, 1).ok()?.days_in_month();
    Date::new(year, month, if day <= 31 { day.min(last) } else { day }).ok()
}

/// `2512311231RCR1234,56NTRFNONREF//B4711`, and what else is on the next line.
fn booked(field: &Field<'_>, currency: &str) -> Option<Line> {
    let text = field.first();
    let valued = day(text.get(..6)?)?;
    let mut rest = text.get(6..)?;
    let mut booked = None;
    if let Some(short) = rest
        .get(..4)
        .filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
    {
        // Without a year: the one that is nearest.
        let (month, date) = (short.get(..2)?.parse().ok()?, short.get(2..)?.parse().ok()?);
        let years = [valued.year(), valued.year() - 1, valued.year() + 1];
        let near = |d: &Date| crate::matching::days(*d).abs_diff(crate::matching::days(valued));
        let all = years.into_iter().filter_map(|y| dated(y, month, date));
        booked = Some(all.min_by_key(near)?);
        rest = rest.get(4..)?;
    }
    // Taken back: what came in goes out. Expected: E.
    let marks = [
        ("RC", false, true, false),
        ("RD", true, true, false),
        ("EC", true, false, true),
        ("ED", false, false, true),
        ("C", true, false, false),
        ("D", false, false, false),
    ];
    let (mark, comes, reversal, pending) = marks.into_iter().find(|m| rest.starts_with(m.0))?;
    rest = rest.get(mark.len()..)?;
    // The last letter of the currency may follow.
    rest = rest
        .strip_prefix(|c: char| c.is_ascii_uppercase())
        .unwrap_or(rest);
    let end = rest.find(|c: char| !c.is_ascii_digit() && c != ',')?;
    let (amount, rest) = rest.split_at_checked(end)?;
    // The sort of booking follows directly.
    if !rest.starts_with(|c: char| c.is_ascii_uppercase()) {
        return None;
    }
    let amount = units(amount, currency)?;
    let sort = rest.get(..4)?.trim().to_owned();
    let mut line = Line {
        amount: if comes { amount } else { -amount },
        currency: currency.to_owned(),
        booked: booked.or(Some(valued)),
        valued: Some(valued),
        pending,
        // SWIFT's code for what comes back.
        reversal: reversal || sort.get(1..) == Some("RTI"),
        sort,
        ..Line::default()
    };
    let numbers = rest.get(4..)?;
    let (theirs, bank) = numbers.split_once("//").unwrap_or((numbers, ""));
    // 16 letters have room there; some banks go on with the name.
    let (number, more) = theirs
        .char_indices()
        .nth(16)
        .map_or((theirs, ""), |(n, _)| theirs.split_at(n));
    if number.trim() != "EREF" {
        line.number(number);
    }
    line.text(more);
    line.number(bank);
    for more in field.lines.iter().skip(1) {
        if line.party.is_empty() && is_iban(more.trim()) {
            more.trim().clone_into(&mut line.party);
        } else {
            line.text(more);
        }
    }
    Some(line)
}

/// Whether it is the number of an account, by its check digits: ISO 13616.
fn is_iban(text: &str) -> bool {
    let front = text.bytes().take(4).enumerate().all(|(n, b)| {
        if n < 2 {
            b.is_ascii_uppercase()
        } else {
            b.is_ascii_digit()
        }
    });
    if !(15..=34).contains(&text.len()) || !front {
        return false;
    }
    let turned = text.bytes().cycle().skip(4).take(text.len());
    let rest = turned
        .map(|b| char::from(b).to_digit(36))
        .try_fold(0, |rest, value| {
            let value = value?;
            Some((rest * if value < 10 { 10 } else { 100 } + value) % 97)
        });
    rest == Some(1)
}

/// The same with blanks between.
pub(super) fn is_iban_written(text: &str) -> bool {
    is_iban(&text.replace(' ', ""))
}

/// What is said about a line: as German banks cut it up, with codes between slashes, or as it comes.
fn about(line: &mut Line, field: &Field<'_>) {
    let whole: String = field.lines.concat();
    let mut letters = whole.chars();
    let code: String = letters.by_ref().take(3).collect();
    let mark = letters.next();
    let is_cut = code.len() == 3
        && code.bytes().all(|b| b.is_ascii_digit())
        && mark.is_some_and(|m| !m.is_alphanumeric() && !m.is_whitespace());
    if let (true, Some(mark)) = (is_cut, mark) {
        german(line, &code, letters.as_str(), mark);
        returned(line);
        return;
    }
    // The first code follows directly.
    if whole.trim_start().starts_with('/') && slashes(line, &whole) {
        returned(line);
        return;
    }
    let mut text = String::new();
    for piece in &field.lines {
        text.push_str(piece);
        // A full line goes on in the next.
        if piece.chars().count() < 65 {
            text.push(' ');
        }
    }
    line.text(&text);
    returned(line);
}

/// Codes of German banks for what comes back, and which way it goes: a debit that was returned to its creditor goes out, one to its debtor comes in. Of a transfer that comes back both are found.
const BACK: [(&str, Option<bool>); 13] = [
    ("108", Some(false)),
    ("109", Some(false)),
    ("110", Some(false)),
    ("111", Some(false)),
    ("159", None),
    ("160", None),
    ("181", Some(true)),
    ("182", Some(true)),
    ("183", Some(true)),
    ("184", Some(true)),
    ("193", Some(false)),
    ("199", Some(false)),
    ("899", None),
];

/// Reasons why something comes back, ISO 20022, as they stand in texts; and as German banks number them, where one number means one reason.
const REASONS: [(&str, &str); 38] = [
    ("AC01", "901"),
    ("AC03", ""),
    ("AC04", "902"),
    ("AC06", "903"),
    ("AC13", "930"),
    ("AG01", "904"),
    ("AG02", "905"),
    ("AM01", ""),
    ("AM02", ""),
    ("AM03", ""),
    ("AM04", "906"),
    ("AM05", ""),
    ("AM06", ""),
    ("AM07", ""),
    ("AM09", "935"),
    ("AM10", ""),
    ("BE01", ""),
    ("BE04", "908"),
    ("BE05", "928"),
    ("BE06", "929"),
    ("BE07", ""),
    ("DT01", ""),
    ("FF01", ""),
    ("MD01", "909"),
    ("MD02", "910"),
    ("MD06", "912"),
    ("MD07", "913"),
    ("MS02", ""),
    ("MS03", ""),
    ("RC01", "915"),
    ("RF01", ""),
    ("RR01", ""),
    ("RR02", ""),
    ("RR03", ""),
    ("RR04", ""),
    ("SL01", "918"),
    ("TM01", ""),
    ("FOCR", "919"),
];

/// Words for it, in large letters without marks. They only count beside a reason.
const WORDS: [&str; 16] = [
    "RUCKGABE",
    "RUECKGABE",
    "RUCKLASTSCHRIFT",
    "RUECKLASTSCHRIFT",
    "RUCKUBERWEISUNG",
    "RUECKUEBERWEISUNG",
    "RETOURE",
    "RETOUR",
    "RETURN",
    "RETURNED",
    "REJECT",
    "REJECTED",
    "REVERSAL",
    "REJET",
    "DEVOLUCION",
    "STORNO",
];

/// Whether a line takes something back, by what its text says, and why.
fn returned(line: &mut Line) {
    let cut = |c: char| !c.is_alphanumeric();
    // Few lines have one, and to look for it is quick.
    let reason = line
        .texts
        .iter()
        .flat_map(|t| t.split(cut))
        .find_map(|word| {
            let mut all = REASONS.iter().map(|(code, _)| *code);
            all.find(|code| word.eq_ignore_ascii_case(code))
        });
    if reason.is_some() && !line.reversal {
        let mut texts = line.texts.iter().map(|text| crate::names::large(text));
        line.reversal = texts.any(|text| text.split(cut).any(|word| WORDS.contains(&word)));
    }
    if !line.reversal {
        line.reason.clear();
    } else if let (Some(reason), true) = (reason, is_number(&line.reason)) {
        reason.clone_into(&mut line.reason);
    }
}

/// Not a reason that a bank wrote as such.
fn is_number(reason: &str) -> bool {
    reason.bytes().all(|b| b.is_ascii_digit())
}

/// `166?00GUTSCHR?20EREF+4711?21SVWZ+Rechnung 0815?30BANK?31DE...?32Name`
fn german(line: &mut Line, code: &str, text: &str, mark: char) {
    let mut said = String::new();
    let mut name = String::new();
    code.clone_into(&mut line.sort);
    let back = BACK.iter().find(|(c, _)| *c == code);
    line.reversal |= back.is_some_and(|(_, comes)| comes.is_none_or(|c| c == (line.amount > 0)));
    for piece in text.split(mark) {
        let (Some(number), Some(piece)) = (piece.get(..2), piece.get(2..)) else {
            continue;
        };
        match number.parse::<u8>() {
            Ok(20..=29 | 60..=63) => {
                // Names of parts begin a piece; a word may be cut in two between full ones.
                let begins = LABELS.iter().any(|l| piece.starts_with(l));
                if begins && !said.is_empty() {
                    said.push('\n');
                }
                said.push_str(piece);
                if piece.chars().count() < 27 {
                    said.push(' ');
                }
            }
            Ok(31) => piece.trim().clone_into(&mut line.party),
            Ok(32 | 33) => name.push_str(piece),
            Ok(34) => {
                let said = piece.trim();
                let reason = REASONS.iter().find(|(_, n)| !n.is_empty() && *n == said);
                let reason = reason.map_or(said, |(code, _)| *code);
                reason.clone_into(&mut line.reason);
            }
            _ => {}
        }
    }
    name.trim().clone_into(&mut line.name);
    for part in said.split('\n') {
        // Some banks put them on without beginning a new piece.
        let mut rest = part;
        while !rest.is_empty() {
            let next = LABELS
                .iter()
                .filter_map(|l| rest.get(1..)?.find(l).map(|n| n + 1))
                .min();
            let (now, after) = rest
                .split_at_checked(next.unwrap_or(rest.len()))
                .unwrap_or((rest, ""));
            rest = after;
            match now.split_at_checked(5) {
                Some(("EREF+" | "KREF+", number)) => {
                    // Cut in pieces, too: there are no spaces in them.
                    line.number(&number.replace(' ', ""));
                }
                Some(("SVWZ+", text)) => line.text(text),
                Some((label, _)) if LABELS.contains(&label) => {}
                _ => line.text(now),
            }
        }
    }
}

/// What the parts of the text are called: number of the payer, of the bank's customer, mandate, creditor, debtor, text, other payer, other payee, account, bank, amounts.
const LABELS: [&str; 14] = [
    "EREF+", "KREF+", "MREF+", "CRED+", "DEBT+", "SVWZ+", "ABWA+", "ABWE+", "IBAN+", "BIC+",
    "OAMT+", "COAM+", "RREF+", "PURP+",
];

/// `/TRTP/SEPA/IBAN/NL.../NAME/A. Name/REMI/Invoice 4711/EREF/0815`
fn slashes(line: &mut Line, text: &str) -> bool {
    const CODES: [&str; 28] = [
        "TRTP",
        "IBAN",
        "BIC",
        "NAME",
        "REMI",
        "EREF",
        "ORDP",
        "BENM",
        "MARF",
        "CSID",
        "RTRN",
        "ADDR",
        "ID",
        "ULTC",
        "ULTD",
        "ULTB",
        "ISDT",
        "KREF",
        "PREF",
        "TRCD",
        "PURP",
        "BUSP",
        "CNTP",
        "CDTRREF",
        "CDTRREFTP",
        "USTD",
        "STRD",
        "SVCL",
    ];
    let mut now = "";
    let mut parts: Vec<(&str, String)> = Vec::new();
    for piece in text.trim().split('/').skip(1) {
        if let Some(code) = CODES.iter().find(|c| **c == piece.trim()) {
            now = code;
            parts.push((now, String::new()));
        } else if let Some((_, said)) = parts.last_mut() {
            if !said.is_empty() {
                said.push('/');
            }
            said.push_str(piece);
        }
    }
    if now.is_empty() {
        return false;
    }
    for (code, said) in &parts {
        let said = said.trim_matches(['/', ' ']);
        match *code {
            "EREF" | "PREF" | "KREF" | "CDTRREF" => line.number(said),
            "REMI" | "USTD" | "STRD" => line.text(said),
            "NAME" if line.name.is_empty() => said.clone_into(&mut line.name),
            "IBAN" if line.party.is_empty() => said.clone_into(&mut line.party),
            // Account, bank, name, address of the other side.
            "CNTP" => {
                let mut parts = said.split('/');
                parts.next().unwrap_or("").clone_into(&mut line.party);
                parts.nth(1).unwrap_or("").clone_into(&mut line.name);
            }
            "TRTP" => said.clone_into(&mut line.sort),
            // Returned, and why.
            "RTRN" => {
                line.reversal = true;
                said.clone_into(&mut line.reason);
            }
            _ => {}
        }
    }
    true
}
