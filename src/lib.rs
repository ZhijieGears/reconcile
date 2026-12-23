#![cfg_attr(feature = "statements", doc = include_str!("../README.md"))]
#![cfg_attr(
    not(feature = "statements"),
    doc = "Two lists of payments, orders or invoices put together."
)]

mod changes;
mod decide;
mod decimal;
mod entry;
mod error;
mod few;
mod fit;
mod groups;
mod keys;
mod matching;
mod money;
mod names;
mod search;
#[cfg(feature = "statements")]
mod statement;
mod threeway;
mod twice;

pub use changes::{Change, Changed, Changes, Field, changes};
pub use decide::{Assign, Learn, Learnt, assigned, learnt};
pub use entry::{Discount, Doubt, Entry, Fee, Kind, Match, Outcome, Rate, Rules, Unsure};
pub use error::{Error, Limit, Side};
pub use matching::{reconcile, returned};
pub use money::{decimals, units, written};
pub use names::alike;
#[cfg(feature = "statements")]
pub use statement::{
    Amount, Columns, Days, Line, Proposal, Statement, columns, qif, statements, table,
};
pub use threeway::{Finding, Item, Position, Tolerance, three_way};
pub use twice::{Twice, duplicates};
