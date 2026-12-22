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
}

impl Limit {
    /// Its name in small letters.
    pub fn code(self) -> &'static str {
        match self {
            Self::Entries => "entries",
            Self::Letters => "letters",
            Self::Amount => "amount",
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
    /// A field of the rules that cannot be so, by its name.
    BadRules(&'static str),
    /// Neither camt nor MT940.
    UnknownFormat,
    /// It breaks off, or says something that cannot be: at which byte.
    Damaged(usize),
}

impl Error {
    /// What it is called: never changes once published.
    pub fn code(&self) -> &'static str {
        match self {
            Self::TooLarge(_) => "too_large",
            Self::BadCurrency(..) => "bad_currency",
            Self::BadRules(_) => "bad_rules",
            Self::UnknownFormat => "unknown_format",
            Self::Damaged(_) => "damaged",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())?;
        match self {
            Self::TooLarge(limit) => write!(f, ": {}", limit.code()),
            Self::BadCurrency(side, n) => {
                let side = if *side == Side::Left { "left" } else { "right" };
                write!(f, ": {side} {n}")
            }
            Self::BadRules(field) => write!(f, ": {field}"),
            Self::Damaged(at) => write!(f, ": {at}"),
            Self::UnknownFormat => Ok(()),
        }
    }
}

impl std::error::Error for Error {}
