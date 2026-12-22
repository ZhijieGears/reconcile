//! What banks say was paid.

mod camt;
mod mt940;

use jiff::civil::Date;

use crate::error::Error;
use crate::matching::Entry;

/// What a bank says about an account and some days. Amounts are in the smallest unit of the currency; what goes out is below nought.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Statement {
    /// The account, as the bank writes it: an IBAN, or bank and account number.
    pub account: String,
    /// Its currency.
    pub currency: String,
    /// The number of the statement.
    pub number: String,
    /// How much there was before.
    pub opening: Option<i64>,
    /// How much there is after.
    pub closing: Option<i64>,
    /// What was booked, in the order of the bank.
    pub lines: Vec<Line>,
}

/// A line of a statement.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    /// Above nought if it came in, below if it went out.
    pub amount: i64,
    /// The currency.
    pub currency: String,
    /// The day it was booked.
    pub booked: Option<Date>,
    /// The day it counts from.
    pub valued: Option<Date>,
    /// Not booked yet: may still change or go away.
    pub pending: bool,
    /// Takes back an earlier one.
    pub reversal: bool,
    /// Numbers of the payment that stand in places of their own: of the payer, of the invoice, of the bank.
    pub numbers: Vec<String>,
    /// What was written to it.
    pub texts: Vec<String>,
    /// The name on the other side.
    pub name: String,
    /// The account on the other side.
    pub party: String,
    /// What sort of booking it is, as the bank calls it.
    pub sort: String,
    /// The payments a line is made of, if it is several, and the bank says how much each is. They add up to the line.
    pub parts: Vec<Line>,
}

impl Statement {
    /// Whether what there was and all that is booked make what there is: if not, lines are missing. None if the bank does not say how much there was or is.
    pub fn adds_up(&self) -> Option<bool> {
        let booked = self.lines.iter().filter(|l| !l.pending);
        let all = booked.map(|l| i128::from(l.amount)).sum::<i128>();
        Some(i128::from(self.opening?) + all == i128::from(self.closing?))
    }

    /// Every payment by itself: lines that are made of several are replaced by these. For [`crate::reconcile`].
    pub fn payments(&self) -> Vec<&Line> {
        let mut out = Vec::with_capacity(self.lines.len());
        for line in &self.lines {
            if line.parts.is_empty() {
                out.push(line);
            } else {
                out.extend(&line.parts);
            }
        }
        out
    }
}

impl Line {
    /// As it can be put together with other lists. Without any day it is that of the caller.
    pub fn entry(&self, day: Date) -> Entry {
        let parties = [&self.party, &self.name];
        Entry {
            amount: self.amount,
            currency: self.currency.clone(),
            date: self.booked.or(self.valued).unwrap_or(day),
            numbers: self.numbers.clone(),
            texts: self.texts.clone(),
            parties: parties
                .into_iter()
                .filter(|p| !p.is_empty())
                .cloned()
                .collect(),
        }
    }

    /// Puts a number to it that says something.
    fn number(&mut self, number: &str) {
        let number = number.trim();
        let none = ["", "NOTPROVIDED", "NOT PROVIDED", "NONREF", "NONE", "N/A"];
        if !none.iter().any(|n| number.eq_ignore_ascii_case(n))
            && !self.numbers.iter().any(|n| n == number)
        {
            self.numbers.push(number.to_owned());
        }
    }

    fn text(&mut self, text: &str) {
        let text = text.trim();
        if !text.is_empty() && !self.texts.iter().any(|t| t == text) {
            self.texts.push(text.to_owned());
        }
    }
}

/// Reads the statements in a file: camt.052, camt.053 and camt.054 of any version, MT940 and MT942; what it is it sees by itself. `lines` is how many there may be in all, each payment of a collective booking counted.
pub fn statements(file: &[u8], lines: usize) -> Result<Vec<Statement>, Error> {
    let file = file.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(file);
    let begin = file.trim_ascii_start();
    if begin.starts_with(b"<") {
        return camt::read(&letters(file, true)?, lines);
    }
    let is_mt = begin.starts_with(b"{1:")
        || begin.starts_with(b":20:")
        || begin.windows(5).take(2000).any(|w| w == b"\n:20:");
    if is_mt {
        return mt940::read(&letters(file, false)?, lines);
    }
    Err(Error::UnknownFormat)
}

/// Letters of a file: UTF-8, else one byte each as Western Europe has them. XML says itself what it is.
fn letters(file: &[u8], xml: bool) -> Result<String, Error> {
    let wrong = match std::str::from_utf8(file) {
        Ok(text) => return Ok(text.to_owned()),
        Err(wrong) => wrong.valid_up_to(),
    };
    let head = file
        .get(..200.min(file.len()))
        .unwrap_or_default()
        .to_ascii_lowercase();
    let said = |name: &[u8]| head.windows(name.len()).any(|w| w == name);
    if xml && !said(b"iso-8859-1") && !said(b"windows-1252") {
        return Err(Error::Damaged(wrong));
    }
    Ok(file.iter().map(|b| char::from(*b)).collect())
}
