# reconcile

Two lists put together, for programs written in Rust: a bank statement with open invoices, what a marketplace paid with the orders, one system with another.

- **`reconcile`** says which entries of two lists belong together and why, what is unsure and in which ways it could be, and what is left over.
- **`duplicates`** finds what is in one list twice.
- **`statements`** (feature `statements`) reads the files of banks: camt.052, camt.053, camt.054, MT940, MT942.

It never decides what is not certain: that is shown to people with all the ways it can be. The same entries give the same result, whatever their order.

Everything is a plain function: no file is opened, no network, clock or random source is used, nothing is kept between calls. There is no `unsafe` code in this crate.

What it does **not** do: change currencies; decide which of two that are there twice is the right one (take one out of the list, or both stay unsure); say that `Miller` and `Müller` are the same; learn from what people decided; book anything; fetch statements from a bank; read PDF or CSV statements.

```toml
[dependencies]
reconcile = { git = "https://github.com/ZhijieGears/reconcile", tag = "v0.1.0", features = ["statements"] }
jiff = "1.1" # for the days
```

Amounts are whole numbers in the smallest unit of their currency: 1250 are 12.50 EUR. Places in lists are counted from 0. All types are `Clone` and `Debug`, the enums `Copy` but for `Error`; `Error` is a `std::error::Error`.

## Put two lists together

```rust
use jiff::civil::date;
use reconcile::{Doubt, Entry, Error, Rules, reconcile};

let entry = |amount, day, numbers: &[&str], text: &str, party: &str| Entry {
    amount,                                                // above nought in both lists: comes in; below: goes out
    currency: "EUR".into(),
    date: date(2026, 12, day),
    numbers: numbers.iter().map(|n| n.to_string()).collect(), // of this one business only
    texts: vec![text.into()],                              // what somebody wrote: numbers are looked for in it
    parties: vec![party.into()],                           // customer number, IBAN, name
};
let invoices = [
    entry(119_00, 1, &["RE-2026-0815"], "", "Muster GmbH"),
    entry(80_00, 2, &["RE-2026-0816"], "", "Beispiel AG"),
    entry(20_00, 2, &["RE-2026-0817"], "", "Beispiel AG"),
    entry(45_00, 3, &["RE-2026-0818"], "", "Kunde KG"),
    entry(70_00, 3, &["RE-2026-0819"], "", "Other Ltd"),
];
let payments = [
    entry(119_00, 5, &[], "Rechnung re 2026/0815, danke", "MUSTER GMBH"),
    entry(100_00, 9, &[], "RE-2026-0816 RE-2026-0817", ""),
    entry(45_00, 4, &[], "thanks", "Kunde KG"),
];
let out = reconcile(&invoices, &payments, &Rules::default())?;

// Certain: number and amount agree, and there is no other way.
let first = &out.matched[0];
assert_eq!((&first.left[..], &first.right[..]), (&[0][..], &[0][..])); // places in the first and the second list
assert_eq!((first.numbers[0].as_str(), first.parties[0].as_str(), first.days), ("RE-2026-0815", "Muster GmbH", 4));
assert_eq!((&out.matched[1].left[..], &out.matched[1].right[..]), (&[1, 2][..], &[1][..])); // one payment for two

// To be decided by somebody: here no number, only amount, party and day.
assert_eq!(out.unsure[0].doubt, Doubt::NoNumber);
assert_eq!((&out.unsure[0].ways[0].left[..], &out.unsure[0].ways[0].right[..]), (&[3][..], &[2][..]));

assert_eq!((out.left, out.right), (vec![4], vec![]));      // nobody paid the last invoice
# Ok::<(), Error>(())
```

What to put where decides how good the result is:

| Field of `Entry` | |
| --- | --- |
| `amount: i64` | Say it from the same side in both lists: an open invoice to a customer and his payment are both above nought, a credit note and what is paid back both below. Bills to be paid are below, as they are on the bank statement |
| `currency: String` | Three capital letters. Entries of different ones never go together |
| `date: jiff::civil::Date` | Only counts where there is no number |
| `numbers: Vec<String>` | Numbers that name **this one** business in both lists: invoice, order, delivery, reference of a payment, number of a payout. A customer or contract number comes back every month and would put the wrong ones together: it is a party |
| `texts: Vec<String>` | Free text. The numbers of the other list are looked for in it |
| `parties: Vec<String>` | Who it is with, as written alike in both lists: customer number, account number, name. They never make anything certain |

`Outcome { matched, unsure, left, right, cut }`. Every entry is in one of the first four, and in one only.

| | |
| --- | --- |
| `matched: Vec<Match>` | Can be booked |
| `unsure: Vec<Unsure>` | `Unsure { doubt: Doubt, ways: Vec<Match>, more: bool }`: the likeliest way first; `more`: there are others that are not listed |
| `left`, `right: Vec<usize>` | Go with nothing |
| `cut: bool` | `Rules::steps` were used up: `matched` is right all the same, the rest was not looked at to the end |

`Match { left: Vec<usize>, right: Vec<usize>, numbers: Vec<String>, parties: Vec<String>, days: u32, difference: i64 }`: what they have in common, the days from the first to the last of them, and the total of the second list less that of the first.

| `Doubt`, with `code()` | What is known | What to ask |
| --- | --- | --- |
| `Several` | Number and amount agree, in more ways than one: paid twice, or two invoices of the same amount in one text | Which of the ways |
| `Part` | Some of the entries with the number add up, others with it are left over | Is it these? |
| `Group` | Several on both sides, only all together they agree | Book them together? |
| `Amount` | The numbers agree, the amounts do not. There is one way, with all of them; `difference` says how much is missing (below nought) or too much | A discount, a fee, a part, a mistake? |
| `NoNumber` | No number in common: only amount and day agree, or the entries of one party add up, within `days`, too | Is it this one? |

## How it decides

| Question | Rule |
| --- | --- |
| In what order | 1. A number and the same amount: one with one, or one with **all** that have its number together. 2. The same with `difference`. 3. One with some of those that have its number: `Part`. 4. Whatever still shares a number: `Group` or `Amount`. If a text names the invoices of 100.00 and 50.00 and 100.00 were paid, that is step 1 with the first of them, and certain 5. No number in common, though each may have its own: `NoNumber`. What one step has put together is no longer there for the next |
| When is it certain | In steps 1 and 2 only, and only if none of its entries could go with another. When something is settled, others may become certain: this is repeated until nothing changes |
| The same number of alike ones on both sides, each fitting each | Certain, as one match of all: whichever is which, together they are right |
| When are numbers the same | Large or small letters, wide letters of Chinese, everything but letters and digits, and noughts in front of plain digits do not count: `RE-2026/0815`, `re 2026 0815` |
| When is a number in a text | If it stands there whole: `4711` is not in `47110`, `4711A` or `4.711,50`, but in `Rg4711/12`. Of numbers in each other the longest counts. Shorter than `least` they are not looked for; broken by a space between two digits only if it has 8 letters and digits or more: `4711 0815`. In a text only numbers of the other list are found, so two texts have nothing in common |
| Several in short | `RE-26-1001, 1002 and 1003` and `RE-26-1001/1002` name all of them: three digits or more behind a number stand for its last ones, with nothing but signs and one word for "and" between them (English, German, Dutch, French, Spanish, Portuguese, Italian, Polish, Scandinavian, Chinese) |
| Which numbers name nobody | Those that would make more than 100,000 pairs by themselves: most of all entries have them, as a customer number does |
| `difference` | Between two entries only. Several have to add up to the last cent |
| Same party | Written alike, as with numbers. Of several `NoNumber` ways, those of the same party are preferred to all others |
| Nought | An amount of 0 goes with another of the same number, but is never part of a sum and never found without a number |
| 50.00 and -50.00 | Are not added to a sum that is right without them |

`Rules`, all with a usual value: `Rules { difference: 200, ..Rules::default() }`.

| Field | Usual | |
| --- | --- | --- |
| `difference: i64` | 0 | In the smallest unit, whatever the currency: 200 are 2.00 EUR and 200 JPY. So much two amounts may differ if a number says they belong together. For discounts and fees take the most they are, and look at `Match::difference` |
| `days: u32` | 5 | Days between two entries that have no number in common, at most |
| `least: usize` | 4 | Letters and digits of a number so that it is looked for in texts |
| `parts: usize` | 5 | How many entries at most make up one in steps 3 and 5; 12 at most |
| `among: usize` | 40 | Out of how many; if there are more, no sums are tried; 1000 at most |
| `ways: usize` | 10 | Ways listed for one doubt, at most |
| `steps: u64` | 50,000,000 | What is tried and compared in all, about a second |
| `entries: usize` | 200,000 | Entries in each list |
| `letters: usize` | 10,000 | Bytes of all numbers, texts and parties of one entry |

## Find what is there twice

```rust
use jiff::civil::date;
use reconcile::{Entry, Rules, duplicates};

let bill = |number: &str, day| Entry {
    amount: -80_00, currency: "EUR".into(), date: date(2026, 12, day),
    numbers: vec![number.into()], texts: vec![], parties: vec!["Tank AG".into()],
};
let found = duplicates(&[bill("T-9", 1), bill("T-10", 2), bill("t 9", 20)], &Rules::default())?;
assert_eq!(found.len(), 1);
assert_eq!((&found[0].entries[..], found[0].numbers[0].as_str(), found[0].days), (&[0, 2][..], "T-9", 19));
# Ok::<(), reconcile::Error>(())
```

Two may be the same if amount and currency agree and they have a number in common; or, if one of them has no number, a party in common and `Rules::days` between them at most. With different numbers they never are: a rent is paid every month. One without a number that could be either of two goes with the nearest day. It returns `Vec<Twice { entries: Vec<usize>, numbers: Vec<String>, parties: Vec<String>, days: u32 }>`: `numbers` and `parties` are those all of them have. Amounts of 0 are left out. Of `Rules` it uses `days`, `entries` and `letters`.

## Read a bank statement

```rust
use jiff::civil::date;
use reconcile::{Entry, statements};

let file = b":20:X\n:25:DE89370400440532013000\n:28C:12/1\n:60F:C261201EUR1000,00\n\
:61:261202C119,00NTRFNONREF\n:86:166?00CREDIT?20SVWZ+RE-2026-0815?32MUSTER GMBH\n\
:62F:C261202EUR1119,00\n-\n";
let all = statements(file, 100_000)?; // lines in the file at most, each payment of a collective booking counted
let one = &all[0];
assert_eq!((one.account.as_str(), one.currency.as_str(), one.opening, one.closing), ("DE89370400440532013000", "EUR", Some(1000_00), Some(1119_00)));
assert_eq!(one.adds_up(), Some(true)); // opening and lines make closing: nothing is missing

let line = &one.lines[0];
assert_eq!((line.amount, line.booked, line.name.as_str()), (119_00, Some(date(2026, 12, 2)), "MUSTER GMBH"));

// For `reconcile`: every payment by itself. The day is for lines without any.
let entries: Vec<Entry> = one.payments().iter().map(|line| line.entry(date(2026, 12, 2))).collect();
assert_eq!(entries[0].texts, ["RE-2026-0815"]);
# Ok::<(), reconcile::Error>(())
```

What a file is `statements` sees by itself. It returns `Vec<Statement>`, one for each statement in the file; the messages of one MT940 statement are put together.

`number` is what the bank numbers them by, if it does. `Statement { account: String, currency: String, number: String, opening: Option<i64>, closing: Option<i64>, lines: Vec<Line> }`. `adds_up() -> Option<bool>` leaves out what is pending, and is `None` if one of the balances is not there: camt.052, camt.054 and MT942 mostly have none.

| Field of `Line` | |
| --- | --- |
| `amount: i64`, `currency: String` | Above nought: came in; below: went out |
| `booked`, `valued: Option<Date>` | The day it was booked, and from which it counts |
| `pending: bool` | Not booked yet; may still change or go away. Leave it out when you book |
| `reversal: bool` | Takes back an earlier one |
| `numbers: Vec<String>` | What stands in places of its own: reference of the payer (`EREF`), of the invoice (`RF…`), of the bank. `NOTPROVIDED` and the like are left out |
| `texts: Vec<String>` | What was written to it, the pieces of long texts put together |
| `name`, `party: String` | Name and account of the other side; empty if not said |
| `sort: String` | What the bank calls it: `PMNT/RCDT/ESCT`, `166`, `NTRF` |
| `parts: Vec<Line>` | The payments of a collective booking, if the file says how much each is and they add up; else empty |

`Statement::payments() -> Vec<&Line>` are all lines, with `parts` instead of those that have some. `Line::entry(day)` takes the day it was booked, else that from which it counts, else `day`; `numbers` and `texts` as they are, `party` and `name` as `parties`. If you have to come back from a place in `entries` to the line, keep that list.

MT940 has no fixed form for its texts. Understood are that of German banks (`?20…`, `EREF+`, `SVWZ+`), and that with codes between slashes (`/EREF/…/REMI/…`), as in the Netherlands; anything else becomes one text. **Look at `adds_up()` before you book:** XML that breaks off is always seen, MT940 almost always, but a digit missing at the very end only makes it `Some(false)`, and MT942 has no end to be missed.

Amounts and days of 32 example files are the same as the Python library `mt-940` reads, but for one line taken back, whose sign it has the wrong way round.

`units("12.5", "EUR") -> Option<i64>` makes 1250 of a decimal, with `.` or `,` and nothing between thousands; `None` if it is none or finer than the currency. A sign in front may be there, a digit before the point must. `decimals("JPY") -> u32` is 0: the digits behind the point by ISO 4217, and 2 for what it does not know.

## Errors

`Error::code()` never changes once published; `to_string()` adds what it holds. A `match` may name all variants: a new one comes only with a new version 0.x.

| Code | Variant | When | What to do |
| --- | --- | --- | --- |
| `too_large` | `TooLarge(Limit)` | More `Limit::Entries` or `Limit::Letters` than the rules allow (for `statements`: more lines than you said); or `Limit::Amount`: all amounts of a list together are above 2.3 × 10¹⁸ | Take fewer days at a time |
| `bad_currency` | `BadCurrency(Side, usize)` | Not three capital letters: `Side::Left` or `Side::Right`, and the place in the list. `duplicates` says `Left` | Fix the entry |
| `bad_rules` | `BadRules(&'static str)` | `difference` below 0, `least` or `ways` 0, `parts` above 12, `among` above 1000: the name of the field | Fix the call |
| `unknown_format` | `UnknownFormat` | `statements`: neither camt nor MT940 | Ask for another file |
| `damaged` | `Damaged(usize)` | `statements`: it breaks off, or holds an amount, a day or a sign that cannot be; at which byte the line or element begins, or where what is missing should be | Fetch it again; nothing of it is returned |

## Limits

Measured on one core of a laptop (Intel i5-12450H), optimised build; invoices against payments, of which a tenth came in two parts and a tenth without a number:

| | Time | Memory with the lists themselves |
| --- | --- | --- |
| 1,000 with 1,100 | 3 ms | 4 MB |
| 10,000 with 11,000 | 35 ms | 20 MB |
| 50,000 with 55,000 | 0.23 s | 93 MB |
| 200,000 with 220,000 | 1.1 s | 350 MB |
| `duplicates` in 220,000 | 0.13 s | |
| `statements`: camt.053 with 100,000 lines, 54 MB | 0.43 s | |
| `statements`: MT940 with 100,000 lines | 0.14 s | |

Time grows with the entries, not with their square. In the worst case, when very many have the same number or amount, `steps` ends it after about a second, and `cut` says so.

It uses one core and starts no threads; give long lists to a background task.

## Why not other libraries

| For | Looked at | Why not |
| --- | --- | --- |
| Putting together | Hyperswitch Recon | A service of its own, tied to a payment platform |
| | polars, DataFusion | Joining by a number is the first step only: that it is the only way, sums, numbers in texts and what is left open would all have to be written around it |
| Sums | subset_sum, dpss | Find one solution or all; whether there is a second is the question here, and that has to be found soon |
| XML | quick-xml | Used |
| | recon-kit 0.2 | One with one only, by amount and day alone, which it calls exact: numbers in texts are not looked at |
| camt | sepa 0.12 | Made for payment files, very complete; of 28 example files of banks it reads 21 (it wants the namespace, and no older versions), and 32 MB at most. This crate reads all 28 |
| MT940 | mt940 1.1 | As strict as the book, which banks are not: of 33 example files of banks it reads 15. This crate reads all but one, which has no closing balance |

## Licence

Apache-2.0.
