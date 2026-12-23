//! ISO 20022: camt.052 of the day, camt.053 of the end of the day, camt.054 of single bookings.

use jiff::civil::Date;
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use super::{Line, Statement};
use crate::error::{Error, Limit};
use crate::money::units;

/// Elements in each other at most: these files have some fifteen.
const DEEP: usize = 64;

/// An element with all that is in it.
#[derive(Debug, Default)]
struct Node {
    name: String,
    /// The currency of an amount.
    currency: String,
    text: String,
    inside: Vec<Node>,
}

impl Node {
    fn all<'a, 'n: 'a>(&'a self, name: &'n str) -> impl Iterator<Item = &'a Node> {
        self.inside.iter().filter(move |n| n.name == name)
    }

    /// Follows a path of names: `Tp/CdOrPrtry/Cd`.
    fn at<'a>(&'a self, path: &str) -> Option<&'a Node> {
        let mut names = path.split('/');
        names.try_fold(self, |node, name| {
            node.inside.iter().find(|n| n.name == name)
        })
    }

    fn said(&self, path: &str) -> &str {
        self.at(path).map_or("", |n| n.text.trim())
    }

    /// The first of these that says something.
    fn first<'a>(&'a self, paths: &[&str]) -> &'a str {
        paths
            .iter()
            .map(|p| self.said(p))
            .find(|s| !s.is_empty())
            .unwrap_or("")
    }

    /// The day there, if one is said; None if it is no day.
    fn day(&self, path: &str) -> Option<Option<Date>> {
        let text = self.at(path).map_or("", |n| n.first(&["Dt", "DtTm"]));
        if text.is_empty() {
            return Some(None);
        }
        Some(Some(text.get(..10)?.parse().ok()?))
    }

    /// An amount and its currency, without which way it went.
    fn money(&self, path: &str) -> Option<(i64, &str)> {
        let node = self.at(path)?;
        let amount = units(node.text.trim(), &node.currency)?;
        (amount >= 0).then_some((amount, node.currency.as_str()))
    }
}

pub(super) fn read(file: &str, most: usize) -> Result<Vec<Statement>, Error> {
    let mut reader = Reader::from_str(file);
    let mut out: Vec<Statement> = Vec::new();
    // Names from the outside to the statement; from there on the elements that are open.
    let mut path = 0_usize;
    let mut known = false;
    let mut open: Vec<Node> = Vec::new();
    let mut now: Option<Statement> = None;
    let mut count = 0;
    // What the bank counted, before the lines come.
    let mut counted = Node::default();
    loop {
        let at = reader.buffer_position() as usize;
        let damaged = || Error::Damaged(at);
        let event = reader.read_event().map_err(|_| damaged())?;
        match event {
            Event::Start(tag) | Event::Empty(tag) if path + open.len() > DEEP => {
                let _ = tag;
                return Err(damaged());
            }
            Event::Start(tag) => {
                if now.is_some() {
                    open.push(node(&tag).ok_or_else(damaged)?);
                } else {
                    let name = tag.local_name();
                    known |= name.as_ref().starts_with("BkToCstmr");
                    if known && matches!(name.as_ref(), "Stmt" | "Rpt" | "Ntfctn") {
                        now = Some(Statement::default());
                    } else {
                        path += 1;
                    }
                }
            }
            Event::Empty(tag) => {
                if let Some(up) = open.last_mut() {
                    up.inside.push(node(&tag).ok_or_else(damaged)?);
                }
            }
            Event::Text(text) => {
                if let Some(up) = open.last_mut() {
                    up.text.push_str(&text);
                }
            }
            Event::CData(text) => {
                if let Some(up) = open.last_mut() {
                    up.text.push_str(&text);
                }
            }
            Event::GeneralRef(name) => {
                let letter = match name.resolve_char_ref().map_err(|_| damaged())? {
                    Some(letter) => letter,
                    None => match name.as_ref() {
                        "amp" => '&',
                        "lt" => '<',
                        "gt" => '>',
                        "quot" => '"',
                        "apos" => '\'',
                        _ => return Err(damaged()),
                    },
                };
                if let Some(up) = open.last_mut() {
                    up.text.push(letter);
                }
            }
            Event::End(_) => match (open.pop(), now.as_mut()) {
                (Some(node), Some(statement)) => {
                    if let Some(up) = open.last_mut() {
                        up.inside.push(node);
                    } else {
                        if node.name == "Ntry" {
                            let payments = node.all("NtryDtls").map(|d| d.all("TxDtls").count());
                            count += payments.sum::<usize>().max(1);
                            if count > most {
                                return Err(Error::TooLarge(Limit::Entries));
                            }
                        }
                        if node.name == "TxsSummry" {
                            counted = node;
                        } else {
                            take(statement, node).ok_or_else(damaged)?;
                        }
                    }
                }
                (None, Some(statement)) => {
                    // Not every bank says it: then it is that of the lines.
                    if let (true, Some(line)) =
                        (statement.currency.is_empty(), statement.lines.first())
                    {
                        statement.currency.clone_from(&line.currency);
                    }
                    // Banks count in more ways than one: only where there are no balances.
                    if statement.opening.zip(statement.closing).is_none() {
                        statement.sums = is_counted(&counted, statement);
                    }
                    counted = Node::default();
                    out.extend(now.take());
                }
                _ => path = path.saturating_sub(1),
            },
            Event::Eof => break,
            Event::Decl(_) | Event::PI(_) | Event::DocType(_) | Event::Comment(_) => {}
        }
    }
    if now.is_some() || path > 0 {
        return Err(Error::Damaged(file.len()));
    }
    if !known {
        return Err(Error::UnknownFormat);
    }
    Ok(out)
}

/// Whether there are as many lines as the bank says, and as much money each way. None if it says nothing.
fn is_counted(said: &Node, statement: &Statement) -> Option<bool> {
    let mut all = None;
    let mut counts = Vec::new();
    for (name, comes) in [
        ("TtlCdtNtries", true),
        ("TtlDbtNtries", false),
        ("TtlNtries", true),
    ] {
        let Some(said) = said.at(name) else {
            continue;
        };
        let both = name == "TtlNtries";
        let count = |booked_only: bool| {
            let lines = statement
                .lines
                .iter()
                .filter(|l| both || (l.amount > 0) == comes);
            let lines = lines.filter(|l| !booked_only || !l.pending);
            let sum: i128 = lines.clone().map(|l| i128::from(l.amount).abs()).sum();
            (lines.count(), sum)
        };
        let is = |(count, sum): (usize, i128)| {
            let number = said.said("NbOfNtries");
            let money = said.said("Sum");
            (number.is_empty() || number.parse() == Ok(count))
                && (money.is_empty()
                    || units(money, &statement.currency).map(i128::from) == Some(sum))
        };
        // With or without what is expected.
        let is_right = is(count(false)) || is(count(true));
        all = Some(all.unwrap_or(true) && is_right);
        counts.push(comes);
        if both {
            counts.push(!comes);
        }
    }
    // Counted on one side only: of the other one nothing is known.
    let is_known = |l: &Line| l.pending || counts.contains(&(l.amount > 0));
    all.filter(|is| !is || statement.lines.iter().all(is_known))
}

fn node(tag: &BytesStart<'_>) -> Option<Node> {
    let mut currency = String::new();
    if let Some(found) = tag.try_get_attribute("Ccy").ok()? {
        currency = found.value.into_owned();
        if currency.len() != 3 || !currency.bytes().all(|b| b.is_ascii_uppercase()) {
            return None;
        }
    }
    Some(Node {
        name: tag.local_name().as_ref().to_owned(),
        currency,
        ..Node::default()
    })
}

/// Takes over what stands directly in a statement. None if it cannot be.
fn take(statement: &mut Statement, node: Node) -> Option<()> {
    match node.name.as_str() {
        "Acct" => {
            node.first(&["Id/IBAN", "Id/Othr/Id"])
                .clone_into(&mut statement.account);
            node.said("Ccy").clone_into(&mut statement.currency);
        }
        "ElctrncSeqNb" => node.text.trim().clone_into(&mut statement.number),
        "LglSeqNb" | "Id" if statement.number.is_empty() => {
            node.text.trim().clone_into(&mut statement.number);
        }
        "Bal" => {
            let (amount, currency) = node.money("Amt")?;
            let amount = if node.said("CdtDbtInd") == "DBIT" {
                -amount
            } else {
                amount
            };
            if statement.currency.is_empty() {
                currency.clone_into(&mut statement.currency);
            }
            let day = node.day("Dt").flatten();
            match node.said("Tp/CdOrPrtry/Cd") {
                "OPBD" => {
                    statement.opening = Some(amount);
                    statement.from = statement.from.or(day);
                }
                // What the day before ended with, if it is not said what this one began with.
                "PRCD" if statement.opening.is_none() => statement.opening = Some(amount),
                "CLBD" => {
                    statement.closing = Some(amount);
                    statement.to = statement.to.or(day);
                }
                _ => {}
            }
        }
        "Ntry" => statement.lines.push(entry(&node)?),
        "FrToDt" => {
            let day = |path| node.said(path).get(..10)?.parse().ok();
            (statement.from, statement.to) = (day("FrDtTm"), day("ToDtTm"));
        }
        "AddtlStmtInf" | "AddtlRptInf" | "AddtlNtfctnInf" => statement.note(&node.text),
        _ => {}
    }
    Some(())
}

fn entry(node: &Node) -> Option<Line> {
    let (amount, currency) = node.money("Amt")?;
    let out = match node.said("CdtDbtInd") {
        "CRDT" => false,
        "DBIT" => true,
        _ => return None,
    };
    let mut line = Line {
        amount: if out { -amount } else { amount },
        currency: currency.to_owned(),
        booked: node.day("BookgDt")?,
        valued: node.day("ValDt")?,
        pending: matches!(node.first(&["Sts/Cd", "Sts"]), "PDNG" | "FUTR"),
        reversal: node.said("RvslInd") == "true" || node.said("RvslInd") == "1",
        sort: sort(node),
        ..Line::default()
    };
    let details: Vec<&Node> = node.all("NtryDtls").flat_map(|d| d.all("TxDtls")).collect();
    if let [only] = details.as_slice() {
        detail(&mut line, only, out);
    } else {
        // Each by itself, if it is known how much each is, and it makes the whole.
        let part = |one: &&Node| {
            let (amount, currency) = one
                .money("Amt")
                .or_else(|| one.money("AmtDtls/TxAmt/Amt"))?;
            let back = match one.said("CdtDbtInd") {
                "DBIT" => true,
                "CRDT" => false,
                _ => out,
            };
            let mut part = Line {
                amount: if back { -amount } else { amount },
                currency: currency.to_owned(),
                parts: Vec::new(),
                numbers: Vec::new(),
                texts: Vec::new(),
                name: String::new(),
                party: String::new(),
                reason: String::new(),
                original: None,
                sort: sort(one),
                ..line
            };
            if part.sort.is_empty() {
                part.sort.clone_from(&line.sort);
            }
            detail(&mut part, one, out);
            Some(part)
        };
        let parts: Option<Vec<Line>> = details.iter().map(part).collect();
        let parts = parts.unwrap_or_default();
        let whole =
            parts.iter().map(|p| i128::from(p.amount)).sum::<i128>() == i128::from(line.amount);
        if whole && parts.iter().all(|p| p.currency == line.currency) {
            line.parts = parts;
        } else {
            for one in details {
                detail(&mut line, one, out);
            }
        }
    }
    line.text(node.said("AddtlNtryInf"));
    line.number(node.said("NtryRef"));
    line.number(node.said("AcctSvcrRef"));
    Some(line)
}

/// `PMNT/RCDT/ESCT`, or what the bank calls it.
fn sort(node: &Node) -> String {
    let Some(code) = node.at("BkTxCd") else {
        return String::new();
    };
    let parts = [
        code.said("Domn/Cd"),
        code.said("Domn/Fmly/Cd"),
        code.said("Domn/Fmly/SubFmlyCd"),
    ];
    if parts.iter().all(|p| p.is_empty()) {
        return code.said("Prtry/Cd").to_owned();
    }
    parts.join("/")
}

fn detail(line: &mut Line, node: &Node, out: bool) {
    for path in [
        "EndToEndId",
        "TxId",
        "InstrId",
        "PmtInfId",
        "AcctSvcrRef",
        "ChqNb",
        "UETR",
    ] {
        line.number(node.said(&format!("Refs/{path}")));
    }
    for remittance in node.all("RmtInf") {
        // Long texts are cut into pieces of 140 letters.
        let mut text = String::new();
        for piece in remittance.all("Ustrd") {
            text.push_str(&piece.text);
            if piece.text.chars().count() < 140 {
                text.push(' ');
            }
        }
        line.text(&text);
        for one in remittance.all("Strd") {
            line.number(one.said("CdtrRefInf/Ref"));
            for paper in one.all("RfrdDocInf") {
                line.number(paper.said("Nb"));
            }
            for more in one.all("AddtlRmtInf") {
                line.text(&more.text);
            }
        }
    }
    line.text(node.said("AddtlTxInf"));
    if let Some(back) = node.at("RtrInf") {
        line.reversal = true;
        back.first(&["Rsn/Cd", "Rsn/Prtry"])
            .clone_into(&mut line.reason);
        back.all("AddtlInf").for_each(|n| line.text(&n.text));
    }
    for path in ["InstdAmt", "TxAmt", "CntrValAmt"] {
        if let Some((amount, currency)) = node.money(&format!("AmtDtls/{path}/Amt"))
            && line.original.is_none()
        {
            line.original(amount, currency);
        }
    }
    // Who pays if it comes in, who is paid if it goes out; the other way round if it is taken back.
    let who = if out == line.reversal { "Dbtr" } else { "Cdtr" };
    let name = |who: &str| {
        let paths = [
            format!("RltdPties/{who}/Nm"),
            format!("RltdPties/{who}/Pty/Nm"),
        ];
        node.first(&paths.each_ref().map(String::as_str)).to_owned()
    };
    if line.name.is_empty() {
        line.name = name(who);
    }
    if line.name.is_empty() {
        line.name = name(&format!("Ultmt{who}"));
    }
    if line.party.is_empty() {
        let account = |last: &str| {
            node.said(&format!("RltdPties/{who}Acct/Id/{last}"))
                .to_owned()
        };
        line.party = Some(account("IBAN"))
            .filter(|a| !a.is_empty())
            .unwrap_or_else(|| account("Othr/Id"));
    }
}
