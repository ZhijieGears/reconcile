//! Two versions of a list, compared line by line by their key: what came, what went, what is another now.

use crate::decimal::Decimal;
use crate::error::{Error, Limit};
use crate::few::Few;
use crate::keys::Map;

/// What stands in a column, and how it is compared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Field {
    /// Names the line: number of an article, of an account, line of an order. Several columns make one key together.
    Key,
    /// Compared letter by letter, but for blanks around it.
    Text,
    /// Compared as a number, `12.50` is `12,5`; so much it may be off, `0.01`, empty for nothing. What is no number is compared as a text.
    Number(String),
    /// Not compared.
    Ignored,
}

/// A column that is another now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changed {
    /// Which, from 0.
    pub column: usize,
    /// The new number less the old one. None if it is a text.
    pub by: Option<String>,
    /// Not more than it may be off.
    pub small: bool,
}

/// A line that is in both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// Its place in the old list, from 0.
    pub old: usize,
    /// In the new one.
    pub new: usize,
    /// What is another now, in the order of the columns.
    pub columns: Vec<Changed>,
}

/// What became of a list. Every line is in one place only.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// In the new list only: places in it.
    pub came: Vec<usize>,
    /// In the old list only: places in it.
    pub went: Vec<usize>,
    /// In both, with something more than the tolerance changed.
    pub changed: Vec<Change>,
    /// In both, changed within the tolerance only.
    pub close: Vec<Change>,
    /// In both, and the same.
    pub same: usize,
    /// Lines that are left on both sides where a key is there more than once, or there is none: of the old list and of the new. Which is which nobody can say.
    pub twice: Vec<(Vec<usize>, Vec<usize>)>,
}

/// Lines of a table in each list at most, and columns.
const LINES: usize = 5_000_000;
const COLUMNS: usize = 1_000;

/// Compares two versions of a list: a list of prices, of articles, of what is in stock, of what two systems hold. The order of the lines does not matter. Every line needs a cell for each of `fields`.
///
/// Where a key is there more than once, lines that say the same are the same, and what is left on one side only came or went.
pub fn changes<T: AsRef<str>>(
    old: &[Vec<T>],
    new: &[Vec<T>],
    fields: &[Field],
) -> Result<Changes, Error> {
    let keys: Vec<usize> = (0..fields.len())
        .filter(|n| fields.get(*n) == Some(&Field::Key))
        .collect();
    if keys.is_empty() || fields.len() > COLUMNS {
        return Err(Error::BadRules("fields"));
    }
    let mut off = Vec::with_capacity(fields.len());
    for field in fields {
        off.push(match field {
            Field::Number(text) if !text.is_empty() => {
                let off = Decimal::read(text).filter(|d| d.digits >= 0);
                Some(off.ok_or(Error::BadRules("fields"))?)
            }
            _ => None,
        });
    }
    if old.len().max(new.len()) > LINES {
        return Err(Error::TooLarge(Limit::Entries));
    }
    let mut places: Map<Vec<&str>, u32> = Map::default();
    // By key, in the order they come: whether it says anything, and where it is.
    let mut all: Vec<(bool, Few, Few)> = Vec::new();
    for (name, list) in [("old", old), ("new", new)] {
        for (n, line) in list.iter().enumerate() {
            if line.len() != fields.len() {
                return Err(Error::BadLine(name, n));
            }
            let key: Vec<&str> = keys.iter().filter_map(|k| line.get(*k)).map(cell).collect();
            let has_key = key.iter().any(|k| !k.is_empty());
            let next = all.len() as u32;
            let place = *places.entry(key).or_insert(next);
            if place == next {
                all.push((has_key, Few::default(), Few::default()));
            }
            if let Some((_, before, after)) = all.get_mut(place as usize) {
                let of = if name == "old" { before } else { after };
                of.push(n as u32);
            }
        }
    }
    drop(places);
    let mut out = Changes::default();
    let list = |few: &Few| -> Vec<usize> { few.iter().map(|n| *n as usize).collect() };
    for (has_key, before, after) in all {
        match (&before[..], &after[..]) {
            ([one], [other]) if has_key => {
                let (one, other) = (*one as usize, *other as usize);
                let (a, b) = (old.get(one), new.get(other));
                let (a, b) = (a.map(Vec::as_slice), b.map(Vec::as_slice));
                let columns = compared(a.unwrap_or_default(), b.unwrap_or_default(), fields, &off);
                let change = Change {
                    old: one,
                    new: other,
                    columns,
                };
                if change.columns.is_empty() {
                    out.same += 1;
                } else if change.columns.iter().all(|c| c.small) {
                    out.close.push(change);
                } else {
                    out.changed.push(change);
                }
            }
            ([], [one]) if has_key => out.came.push(*one as usize),
            ([one], []) if has_key => out.went.push(*one as usize),
            _ => {
                // Those that say the same are the same; only what is left is a question.
                let (mut before, mut after) = (list(&before), list(&after));
                same(&mut before, &mut after, old, new, fields, &mut out.same);
                match (before.is_empty(), after.is_empty()) {
                    (true, true) => {}
                    (true, false) if has_key => out.came.append(&mut after),
                    (false, true) if has_key => out.went.append(&mut before),
                    _ => out.twice.push((before, after)),
                }
            }
        }
    }
    out.came.sort_unstable();
    out.went.sort_unstable();
    Ok(out)
}

fn cell<T: AsRef<str>>(cell: &T) -> &str {
    cell.as_ref().trim()
}

/// Takes out of both what is compared to be exactly the same, one for one.
fn same<T: AsRef<str>>(
    before: &mut Vec<usize>,
    after: &mut Vec<usize>,
    old: &[Vec<T>],
    new: &[Vec<T>],
    fields: &[Field],
    count: &mut usize,
) {
    let said = |line: Option<&Vec<T>>| -> Vec<String> {
        let all = line.into_iter().flatten().zip(fields);
        all.map(|(text, field)| match field {
            Field::Ignored => String::new(),
            Field::Number(_) => {
                Decimal::read(cell(text)).map_or_else(|| cell(text).to_owned(), |d| d.to_string())
            }
            _ => cell(text).to_owned(),
        })
        .collect()
    };
    let mut left: Map<Vec<String>, Vec<usize>> = Map::default();
    // The first come first.
    for n in before.iter().rev() {
        left.entry(said(old.get(*n))).or_default().push(*n);
    }
    let mut gone = Vec::new();
    after.retain(|n| {
        let found = left.get_mut(&said(new.get(*n))).and_then(Vec::pop);
        gone.extend(found);
        found.is_none()
    });
    gone.sort_unstable();
    before.retain(|n| gone.binary_search(n).is_err());
    *count += gone.len();
}

fn compared<T: AsRef<str>>(
    old: &[T],
    new: &[T],
    fields: &[Field],
    off: &[Option<Decimal>],
) -> Vec<Changed> {
    let mut out = Vec::new();
    for (column, ((old, new), (field, off))) in
        old.iter().zip(new).zip(fields.iter().zip(off)).enumerate()
    {
        let (old, new) = (cell(old), cell(new));
        if old == new || matches!(field, Field::Key | Field::Ignored) {
            continue;
        }
        let numbers = match field {
            Field::Number(_) => Decimal::read(old).zip(Decimal::read(new)),
            _ => None,
        };
        let Some((old, new)) = numbers else {
            out.push(Changed {
                column,
                by: None,
                small: false,
            });
            continue;
        };
        let by = new.less(old);
        if by.digits != 0 {
            let small = off.is_some_and(|off| !by.size().is_above(off));
            out.push(Changed {
                column,
                by: Some(by.to_string()),
                small,
            });
        }
    }
    out
}
