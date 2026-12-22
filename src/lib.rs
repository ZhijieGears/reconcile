#![cfg_attr(feature = "statements", doc = include_str!("../README.md"))]
#![cfg_attr(
    not(feature = "statements"),
    doc = "Two lists of payments, orders or invoices put together."
)]

mod error;
mod groups;
mod keys;
mod matching;
mod money;
#[cfg(feature = "statements")]
mod statement;
mod twice;

pub use error::{Error, Limit, Side};
pub use matching::{Doubt, Entry, Match, Outcome, Rules, Unsure, reconcile};
pub use money::{decimals, units};
#[cfg(feature = "statements")]
pub use statement::{Line, Statement, statements};
pub use twice::{Twice, duplicates};
