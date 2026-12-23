use std::fmt;

/// Which of the two lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side {
    /// The first.
    Left,
    /// The second.
    Right,
}

/// What there was too much of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Limit {
    /// Entries in a list, or lines in a statement.
    Entries,
    /// Letters in the numbers, texts and parties of an entry.
    Letters,
    /// Money: all amounts of a list together do not fit into the numbers it is reckoned with.
    Amount,
    /// Rules that name no party, tried with every entry: more than [`Rules::steps`](crate::Rules::steps).
    Steps,
}

impl Limit {
    /// Its name in small letters.
    pub fn code(self) -> &'static str {
        match self {
            Self::Entries => "entries",
            Self::Letters => "letters",
            Self::Amount => "amount",
            Self::Steps => "steps",
        }
    }
}

/// Why something could not be done. [`Error::code`] is what programs go by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// More than a limit.
    TooLarge(Limit),
    /// A currency that is not three capital letters: in which list, at which place from 0.
    BadCurrency(Side, usize),
    /// A discount that is nought or less, not smaller than the amount, or in the second list: in which list, at which place from 0.
    BadDiscount(Side, usize),
    /// A line of a table that has another number of cells than fields are described, or says what cannot be: in which of the lists given, by its name, at which place from 0.
    BadLine(&'static str, usize),
    /// A field of the rules that cannot be so, by its name.
    BadRules(&'static str),
    /// None of the files that can be read.
    UnknownFormat,
    /// The file can be read in more ways than one: what it is that it does not say, `days`.
    Unclear(&'static str),
    /// A column of a table has another head than was described: the first that is used and differs, from 0, and what stands there now.
    OtherHeads(usize, String),
    /// It breaks off, or says something that cannot be: at which byte.
    Damaged(usize),
}

impl Error {
    /// What it is called: never changes once published.
    pub fn code(&self) -> &'static str {
        match self {
            Self::TooLarge(_) => "too_large",
            Self::BadCurrency(..) => "bad_currency",
            Self::BadDiscount(..) => "bad_discount",
            Self::BadLine(..) => "bad_line",
            Self::BadRules(_) => "bad_rules",
            Self::UnknownFormat => "unknown_format",
            Self::Unclear(_) => "unclear",
            Self::OtherHeads(..) => "other_heads",
            Self::Damaged(_) => "damaged",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())?;
        match self {
            Self::TooLarge(limit) => write!(f, ": {}", limit.code()),
            Self::BadCurrency(side, n) | Self::BadDiscount(side, n) => {
                let side = if *side == Side::Left { "left" } else { "right" };
                write!(f, ": {side} {n}")
            }
            Self::BadLine(list, n) => write!(f, ": {list} {n}"),
            Self::BadRules(field) | Self::Unclear(field) => write!(f, ": {field}"),
            Self::Damaged(at) => write!(f, ": {at}"),
            Self::OtherHeads(at, found) => write!(f, ": {at} {found}"),
            Self::UnknownFormat => Ok(()),
        }
    }
}

impl std::error::Error for Error {}
