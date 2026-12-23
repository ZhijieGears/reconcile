//! OFX and QFX: "Open Financial Exchange", 1.0 to 2.3. Before 2.0 it is SGML: what holds a text need not be closed.

use jiff::civil::Date;

use super::{Line, Statement, count_line};
use crate::error::Error;
use crate::money::units;

/// What stands between `<` and `>`, and the text behind it.
struct Tag<'a> {
    name: &'a str,
    is_end: bool,
    said: String,
    at: usize,
}

/// What holds others and matters here; whatever else there is needs no place of its own.
const HOLDERS: [&str; 16] = [
    "OFX",
    "STMTRS",
    "CCSTMTRS",
    "BANKACCTFROM",
    "CCACCTFROM",
    "BANKTRANLIST",
    "BANKTRANLISTP",
    "STMTTRN",
    "STMTTRNP",
    "PAYEE",
    "BANKACCTTO",
    "CCACCTTO",
    "CURRENCY",
    "ORIGCURRENCY",
    "LEDGERBAL",
    "AVAILBAL",
];

/// What a line says, by its name, until it is whole: the currency is known only then.
type Said = Vec<(&'static str, String)>;

pub(super) fn read(file: &str, most: usize) -> Result<Vec<Statement>, Error> {
    let begin = file.find("<OFX>").ok_or(Error::UnknownFormat)?;
    let mut out: Vec<Statement> = Vec::new();
    let mut now: Option<Statement> = None;
    let mut open: Vec<&'static str> = Vec::new();
    let mut said: Said = Vec::new();
    let (mut count, mut others, mut ended) = (0, false, false);
    let mut rest = Tags { file, at: begin };
    while let Some(tag) = rest.tag()? {
        let damaged = || Error::Damaged(tag.at);
        if ended {
            return Err(damaged());
        }
        others |= tag.name == "INVSTMTRS";
        let Some(name) = HOLDERS.iter().copied().find(|h| *h == tag.name) else {
            if !tag.is_end {
                field(&open, &tag, &mut now, &mut said).ok_or_else(damaged)?;
            }
            continue;
        };
        if !tag.is_end {
            // The fields of an investment account are called the same.
            open.push(name);
            match name {
                "STMTRS" | "CCSTMTRS" => {
                    if now.replace(Statement::default()).is_some() {
                        return Err(damaged());
                    }
                }
                "STMTTRN" | "STMTTRNP" => {
                    count_line(&mut count, most)?;
                    said.clear();
                }
                _ => {}
            }
            continue;
        }
        if open.pop() != Some(name) {
            return Err(damaged());
        }
        match (name, &mut now) {
            ("STMTTRN" | "STMTTRNP", Some(statement)) => {
                let line = line(&said, &statement.currency, name == "STMTTRNP");
                statement.lines.push(line.ok_or_else(damaged)?);
            }
            ("STMTRS" | "CCSTMTRS", Some(statement)) => {
                if statement.currency.is_empty() {
                    return Err(damaged());
                }
                out.extend(now.take());
            }
            ("OFX", _) => ended = true,
            _ => {}
        }
    }
    if !ended {
        return Err(Error::Damaged(file.len()));
    }
    // Shares and funds only: nothing that was paid.
    if out.is_empty() && others {
        return Err(Error::UnknownFormat);
    }
    Ok(out)
}

struct Tags<'a> {
    file: &'a str,
    at: usize,
}

impl<'a> Tags<'a> {
    fn tag(&mut self) -> Result<Option<Tag<'a>>, Error> {
        let rest = self.file.get(self.at..).unwrap_or("");
        let Some(from) = rest.find('<') else {
            return Ok(None);
        };
        let at = self.at + from;
        let rest = rest.get(from + 1..).unwrap_or("");
        if let Some(comment) = rest.strip_prefix("!--") {
            let end = comment.find("-->").ok_or(Error::Damaged(at))?;
            self.at = at + 4 + end + 3;
            return self.tag();
        }
        let end = rest.find('>').ok_or(Error::Damaged(at))?;
        let name = rest.get(..end).unwrap_or("");
        let (name, is_end) = name.strip_prefix('/').map_or((name, false), |n| (n, true));
        // `<MEMO/>`, `<A b="c">`.
        let name = name.trim_end_matches('/');
        let name = name.split_whitespace().next().unwrap_or("");
        let mut rest = rest.get(end + 1..).unwrap_or("");
        let mut said = String::new();
        // As far as the next one; what is in CDATA is no tag.
        loop {
            let (text, more) = rest.split_at(rest.find('<').unwrap_or(rest.len()));
            unescaped(text, &mut said);
            rest = more;
            let Some(raw) = rest.strip_prefix("<![CDATA[") else {
                break;
            };
            let end = raw.find("]]>").ok_or(Error::Damaged(at))?;
            said.push_str(raw.get(..end).unwrap_or(""));
            rest = raw.get(end + 3..).unwrap_or("");
        }
        self.at = self.file.len() - rest.len();
        Ok(Some(Tag {
            name,
            is_end,
            said: said.trim().to_owned(),
            at,
        }))
    }
}

/// `&amp;` is `&`. Those who write SGML forget it: what is none stays as it is.
fn unescaped(text: &str, out: &mut String) {
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('&') {
        out.push_str(before);
        rest = after;
        let letter = after.split_once(';').and_then(|(name, more)| {
            let letter = match name {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "nbsp" => ' ',
                "quot" => '"',
                "apos" => '\'',
                _ => {
                    let number = name.strip_prefix('#')?;
                    let code = match number.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16),
                        None => number.parse(),
                    };
                    char::from_u32(code.ok()?)?
                }
            };
            Some((letter, more))
        });
        if let Some((letter, more)) = letter {
            out.push(letter);
            rest = more;
        } else {
            out.push('&');
        }
    }
    out.push_str(rest);
}

/// `20261231120000.000[-5:EST]`: the day as the bank writes it.
fn day(text: &str) -> Option<Date> {
    let text = text
        .get(..8)
        .filter(|t| t.bytes().all(|b| b.is_ascii_digit()))?;
    let number = |from: usize, to: usize| text.get(from..to)?.parse::<i16>().ok();
    let (month, day) = (number(4, 6)?, number(6, 8)?);
    Date::new(number(0, 4)?, month as i8, day as i8).ok()
}

/// What a text without others in it says. None if it cannot be.
fn field(
    open: &[&'static str],
    tag: &Tag<'_>,
    now: &mut Option<Statement>,
    line: &mut Said,
) -> Option<()> {
    let Some(statement) = now else {
        return Some(());
    };
    let said = tag.said.as_str();
    if said.is_empty() {
        return Some(());
    }
    let is_line = open.iter().any(|o| matches!(*o, "STMTTRN" | "STMTTRNP"));
    if is_line {
        // The place it stands in, for names that come in more than one.
        let known = match (*open.last()?, tag.name) {
            ("BANKACCTTO" | "CCACCTTO", "ACCTID") => "ACCTID",
            ("BANKACCTTO", "BANKID") => "BANKID",
            ("CURRENCY", "CURSYM") => "CURSYM",
            ("PAYEE", "NAME") | (_, "NAME") => "NAME",
            (_, "EXTDNAME") => "EXTDNAME",
            (_, "MEMO") => "MEMO",
            (_, "TRNTYPE") => "TRNTYPE",
            (_, "TRNAMT") => "TRNAMT",
            (_, "DTPOSTED") => "DTPOSTED",
            (_, "DTTRAN") => "DTTRAN",
            (_, "DTAVAIL") => "DTAVAIL",
            (_, "FITID") => "FITID",
            (_, "REFNUM") => "REFNUM",
            (_, "CHECKNUM") => "CHECKNUM",
            (_, "CORRECTFITID") => "CORRECTFITID",
            (_, "CORRECTACTION") => "CORRECTACTION",
            _ => return Some(()),
        };
        line.push((known, said.to_owned()));
        return Some(());
    }
    match (*open.last()?, tag.name) {
        ("STMTRS" | "CCSTMTRS", "CURDEF") => {
            if !crate::entry::is_currency(said) {
                return None;
            }
            said.clone_into(&mut statement.currency);
        }
        ("BANKACCTFROM", "BANKID") => said.clone_into(&mut statement.account),
        ("BANKACCTFROM" | "CCACCTFROM", "ACCTID") => {
            if !statement.account.is_empty() {
                statement.account.push(' ');
            }
            statement.account.push_str(said);
        }
        ("BANKTRANLIST", "DTSTART") => statement.from = Some(day(said)?),
        ("BANKTRANLIST", "DTEND") => statement.to = Some(day(said)?),
        ("LEDGERBAL", "BALAMT") => {
            statement.closing = Some(units(said, &statement.currency)?);
        }
        _ => {}
    }
    Some(())
}

fn line(said: &Said, currency: &str, pending: bool) -> Option<Line> {
    let of = |name: &str| {
        said.iter()
            .find(|(n, _)| *n == name)
            .map_or("", |(_, s)| s.as_str())
    };
    // Not changed into the currency of the account, if one is said.
    let currency = Some(of("CURSYM"))
        .filter(|c| !c.is_empty())
        .unwrap_or(currency);
    let when = if pending { "DTTRAN" } else { "DTPOSTED" };
    let mut line = Line {
        amount: units(of("TRNAMT"), currency)?,
        currency: crate::entry::is_currency(currency).then(|| currency.to_owned())?,
        booked: Some(day(of(when))?),
        valued: match of("DTAVAIL") {
            "" => None,
            said => Some(day(said)?),
        },
        pending,
        sort: of("TRNTYPE").to_owned(),
        name: of("NAME").to_owned(),
        party: [of("BANKID"), of("ACCTID")].join(" ").trim().to_owned(),
        ..Line::default()
    };
    for name in ["CHECKNUM", "REFNUM", "FITID"] {
        line.number(of(name));
    }
    line.text(of("EXTDNAME"));
    line.text(of("MEMO"));
    // It takes the place of an earlier one, or takes it away.
    line.number(of("CORRECTFITID"));
    of("CORRECTACTION").clone_into(&mut line.reason);
    line.reversal = line.reason == "DELETE";
    Some(line)
}
