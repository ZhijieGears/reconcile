# reconcile

Lists put together, for programs written in Rust: a bank statement with open invoices, what a marketplace paid with the orders, one system with another.

| | |
| --- | --- |
| [`reconcile`](#put-two-lists-together) | Which entries of two lists belong together and why, what is unsure and in which ways it could be, what is left over. Knows discounts, fees, parts, other currencies |
| [`returned`](#what-was-taken-back) | Which payments came back, or were taken back |
| [`duplicates`](#what-is-there-twice) | What is in one list twice |
| [`statements`, `qif`, `table`, `columns`](#read-what-a-bank-gives-out) | Read the files of banks: camt, MT940, MT942, OFX, QFX, QIF, BAI2, CODA, CFONB 120, Norma 43, and CSV of any bank (feature `statements`) |
| [`changes`](#what-became-of-a-list) | Two versions of a list: what came, went, is another now |
| [`three_way`](#ordered-come-billed) | Order, delivery and invoice: may it be paid? |
| [`learnt`, `assigned`](#rules-from-what-was-decided) | Rules proposed from what people decided, and used |

What is not certain is never decided: it is shown with all the ways it can be. The same entries give the same result, whatever their order.

Everything is a plain function: no file is opened, no network, clock or random source is used, nothing is kept between calls. There is no `unsafe` code in this crate.

What it does **not** do: know a rate of exchange or a fee by itself; decide which of two that are there twice is the right one (take one out of the list, or both stay unsure); take a name as a proof; remember what people decided (that is kept by you); book anything; fetch statements from a bank; read PDF.

```toml
[dependencies]
reconcile = { git = "https://github.com/ZhijieGears/reconcile", tag = "v0.2.0", features = ["statements"] }
jiff = "1.1" # for the days
```

With the feature `serde` what is given, what comes out and what you keep (`Entry`, `Rules`, `Outcome`, `Statement`, `Columns`, `Assign` …) can be written and read, as JSON for example; the variants are written as their `code()`. The errors and what `columns` returns beside `Columns` cannot.

Amounts are whole numbers in the smallest unit of their currency: 1250 are 12.50 EUR. Places in lists are counted from 0. All types are `Clone` and `Debug`, `Entry` and `Rules` have a `Default`; `Error` is a `std::error::Error`.

## In which order

1. Read the file, look at `adds_up()`, and leave out what is `pending`.
2. `returned` on the statement alone. Take what it matched out, both the payment and its return: what they were for is open again. A return whose payment is in an older statement stays; give both to it.
3. `reconcile` with what is open and what is left. The outcome speaks of **places in the lists you gave**: keep the ids beside the lists in the same order, and turn places into ids before you store anything.
4. Book `matched`. For `Kind::Part` the invoice stays open with what is left; for `Discount`, `Fee`, `Small` and `Rate` book the difference where it belongs, and the invoice is settled.
5. Show `unsure` to somebody, with the reason. What was decided you keep yourself, and act on it before the next run:

| Decided | Before the next `reconcile` |
| --- | --- |
| It is this way | Take its entries out of both lists |
| It was a part | Take the payment out; give the invoice the amount that is left, and no `discounts` any more |
| It is none of them | Take the payment out if it is for something else. Left in, it is asked about again |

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
    ..Entry::default()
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
let out = reconcile(&invoices, &payments, &Rules::default())?; // first what you expect, then what came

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
| `currency: String` | Three capital letters. Different ones are only certain by a rate you give, or by `also` |
| `date: jiff::civil::Date` | Counts where there is no number, and for discounts |
| `numbers: Vec<String>` | Numbers that name **this one** business in both lists: invoice, order, delivery, reference of a payment, number of a payout. A customer or contract number comes back every month and would put the wrong ones together: it is a party |
| `texts: Vec<String>` | Free text. The numbers of the other list are looked for in it. Many people only write the last digits: give an invoice `RE-2026-1028` the number `1028`, too, if you want those found. The risk is that 1028 may as well be a house, an amount or a number of your customer's own: without `Rechnung` or the like before it, it is only certain if the party agrees |
| `parties: Vec<String>` | Who it is with: customer number, account number, name. By themselves they make nothing certain, unless you say so (`Rules::party`) |
| `discounts: Vec<Discount>` | `Discount { until: Date, amount: i64 }`: so much less, above nought, is enough up to that day. First list only |
| `also: Vec<(i64, String)>` | The same amount in other currencies, if somebody said it to the last unit: what a card was charged abroad |
| `back: bool` | It takes back an earlier one: only for `returned` |

`Outcome { matched, unsure, left, right, cut }`. Every entry is in one of the first four, and in one only.

| | |
| --- | --- |
| `matched: Vec<Match>` | Can be booked. If you gave rules for differences, look at `why` for what to book besides |
| `unsure: Vec<Unsure>` | `Unsure { doubt: Doubt, ways: Vec<Match>, more: bool }`: the likeliest way first; `more`: there are others that are not listed |
| `left`, `right: Vec<usize>` | Go with nothing |
| `cut: bool` | `Rules::steps` were used up: `matched` is right all the same, the rest was not looked at to the end |

| Field of `Match` | |
| --- | --- |
| `left`, `right: Vec<usize>` | The entries |
| `numbers`, `parties: Vec<String>` | What they have in common |
| `strangers: bool` | Both sides have a name, and these are clearly not the same. In `matched` only with `Rules::strangers` or if many were paid at once: show it |
| `names: Vec<(String, String)>` | Names written differently that may mean the same, `Miller GmbH & Co` and `MILLER GMBH`: a hint, never a proof |
| `days: u32` | From the first to the last of them |
| `difference: Option<i64>` | The total of the second list less that of the first, in the currency of the first; `None` if nobody said what the other currency is worth |
| `why: Vec<(Kind, i64)>` | Of what the difference is made. Empty if there is none, or nobody knows |

| `Doubt`, with `code()` | What is known | What to ask |
| --- | --- | --- |
| `Several` | Number and amount agree, in more ways than one: paid twice, once with the discount and once without, once in parts and once at once, or two invoices of the same amount in one text | Which of the ways; is one to be paid back? |
| `Party` | Number and amount agree, but the names are clearly not the same, or whoever paid has an open one of just that amount himself | Did he pay for the other, or is the number wrong? If others often pay: `Rules::strangers` |
| `Number` | The amounts agree, but what stands in the text may be no such number: a day, a post code, an amount, only the end of another number, or a longer one (`RE-1001-1`). An invoice that is surely named, with another amount, is among the ways | Is this number meant? |
| `Back` | It agrees, and with the same number as much or more went back | Is it open again? Then take both out; `returned` finds what the bank calls a return |
| `Part` | Some of the entries with the number add up, others with it are left over | Is it these? |
| `Group` | Several on both sides, only all together they agree | Book them together? |
| `Amount` | The numbers agree, the amounts do not. Mostly there is one way, with all of them; others if the same party has another entry of just that amount (then the number may be the wrong one), or money to get back of just the difference | A part, a mistake? `why` may know |
| `Currency` | The numbers agree, the currencies do not, and no rate was given | Is it this one? |
| `NoNumber` | No number in common: only amount and day agree, or the entries of one party add up, within `days`, too; or the same party with the same amount up to `party_days` later | Is it this one? |

The likeliest way is first: the exact amount counts most, then a number, then the party; a clearly different name counts against it.

## What may differ

Without rules only equal amounts are certain, but for a discount that an entry has itself. Each rule makes one thing more certain, if a number says that the two belong together and nothing else has that number.

```rust
use jiff::civil::date;
use reconcile::{Discount, Entry, Fee, Kind, Rate, Rules, reconcile};

let entry = |amount, currency: &str, number: &str| Entry {
    amount, currency: currency.into(), date: date(2026, 12, 1), numbers: vec![number.into()], ..Entry::default()
};
let mut early = entry(1000_00, "EUR", "RE-1001");
early.discounts = vec![Discount { until: date(2026, 12, 10), amount: 20_00 }]; // 2 % within ten days
let sold = [early, entry(100_00, "EUR", "RE-1002"), entry(108_25, "USD", "RE-1003"), entry(500_00, "EUR", "RE-1004")];
let came = [entry(980_00, "EUR", "RE-1001"), entry(98_35, "EUR", "RE-1002"), entry(100_00, "EUR", "RE-1003"), entry(200_00, "EUR", "RE-1004")];

let rules = Rules {
    fees: vec![Fee { currency: "EUR".into(), fixed: 25, percent: "1.4".into() }], // 0.25 and 1.4 %
    rates: vec![Rate { from: "EUR".into(), to: "USD".into(), rate: "1.0825".into(), percent: "1".into() }],
    partial: true,
    ..Rules::default()
};
let out = reconcile(&sold, &came, &rules)?;
let why: Vec<_> = out.matched.iter().map(|m| m.why.clone()).collect();
assert_eq!(why, [vec![(Kind::Discount, -20_00)], vec![(Kind::Fee, -1_65)], vec![], vec![(Kind::Part, -300_00)]]);
# Ok::<(), reconcile::Error>(())
```

`Rules`, all with a usual value: `Rules { difference: 2, ..Rules::default() }`.

| Field | Usual | |
| --- | --- | --- |
| `difference: i64` | 0 | So much two amounts may differ, in the smallest unit whatever the currency: for cents rounded another way. Between two entries only; several have to add up to the last cent |
| `fees: Vec<Fee>` | none | What may have been kept back from the amounts of the first list, each by itself or once from their sum: any of these. Always less comes in, and more goes out. `currency` is the one the fee is reckoned in: that of the sale is taken before the money is changed, that of the payout behind it |
| `rates: Vec<Rate>` | none | One `from` is `rate` of `to`, used both ways, one rate for each pair; `percent`: so far off it may be |
| `partial: bool` | `false` | Less than is asked for is certain, too: `Kind::Part` is what stays open; next time give the invoice with only that as its amount. Not below a twentieth; not if a discount taken too late, two digits the wrong way round or an open credit note of the same party explain it; not if the name is not the same, or the text names other numbers, or the same party has an entry of just that amount |
| `party: bool` | `false` | The same party with the same amount within `days` is certain without a number, if neither has another such. **Only if every payment has its invoice in the list:** where it has not, what is paid every month goes with the wrong one |
| `strangers: bool` | `false` | Number and amount are certain, too, if the names are clearly not the same. For payouts of shops and card companies, which are in no invoice, and where relatives or other firms pay. If only one side has a name, or an account only, nothing is clear and it does not matter |
| `days: u32` | 5 | Days between two entries that have no number in common, at most; for `party`, too. Take what usually lies **between the two dates you give**: 5 is for the same business booked in two systems. If the date is that of the invoice, payments without a number come weeks later: better give the day it is due as the date, or raise `days` to the usual term. The more days, the more strangers of the same amount are proposed |
| `party_days: u32` | 60 | So many days after it one of the same party with the same amount is still proposed, never certain. 0 for not at all |
| `least: usize` | 4 | Letters and digits of a number so that it is looked for in texts |
| `parts: usize` | 5 | How many entries at most make up one in steps 4 and 6 below; 12 at most |
| `among: usize` | 40 | Out of how many; if there are more, no sums are tried; 1000 at most |
| `ways: usize` | 10 | Ways listed for one doubt, at most |
| `steps: u64` | 50,000,000 | What is tried and compared in all, one to three seconds |
| `entries: usize` | 200,000 | Entries in each list |
| `letters: usize` | 10,000 | Bytes of all numbers, texts and parties of one entry |

A discount, a fee and a rate go together for one entry: 100.00 GBP less 10 % and 0.30, at 1.15, are 103.16 EUR. For one payout with **several** orders the same fee and rate have to hold for all, each order rounded by itself or the sum at once, one smallest unit for each allowed where money is changed; also with the largest open discount of each. What does not go together: a fee in each of the two currencies, different fees for the orders of one payout, and `difference` with sums. Then work out the net of each order first, and give that as its amount.

`Kind`, with `code()`: `Discount`, `Fee`, `Small` (within `difference`), `Rate` (another rate, within its `percent`), `Part`; and what is only said to help, and never certain: `Late` (a discount, but too late), `Swapped` (191 for 119), `Sign` (one in, one out).

How often is that wrong? On four made lists of about 5,750 invoices with 4,750 payments, with typing mistakes, numbers of others, parts, discounts, fees, dollars and strangers in them, of about 4,260 payments that belong to an invoice, in each list:

| Rules | Certain | Of these wrong |
| --- | --- | --- |
| None, no discounts said | 1,390 to 1,460 | 0 |
| None, discounts said | 2,070 to 2,110 | 0 |
| And `fees` and `rates` | 2,780 to 2,850 | 0 |
| Instead `partial` | 2,810 to 2,870 | 1 in one of the lists |
| Instead `party` | 2,430 to 2,500 | 111 to 121: all of strangers, whose invoice was not in the list |

But for 35 to 70, all others are among the ways of `unsure`.

And on lists made to be hard, with 3,000 invoices each: post codes and days that look like numbers, amounts behind numbers, others who pay, paid twice, returned under the same number, all of these far more often than in life. Four lists for each way to write numbers, of about 9,000 that belong together:

| Numbers | Certain, and wrong | With `strangers` | Questions |
| --- | --- | --- | --- |
| `RE-2026-01001` | 5,379, 1 wrong | 6,034, 83 wrong | 4,109 |
| `11001`, as a post code | 5,252, none | 5,773, 90 wrong | 4,212 |
| `20260412`, as a day | 5,322, none | 5,900, 76 wrong | 4,132 |

## How it decides

| Question | Rule |
| --- | --- |
| In what order | 1. A number and the same amount: one with one, or one with **all** that have its number together. 2. The same less a discount or a fee. 3. The same within `difference`, or by a rate. 4. One with some of those that have its number: `Part`. 5. `partial`; then whatever still shares a number: `Group`, `Amount` or `Currency`. If a text names the invoices of 100.00 and 50.00 and 100.00 were paid, that is step 1 with the first of them, and certain; with a third one of 50.00 it is `Several`. 6. `party`; then no number in common, though each may have its own: `NoNumber`. What one step has put together is no longer there for the next |
| When is it certain | In steps 1 to 3 and by `partial` and `party` only, and only if none of its entries could go another way: with another one, or with two or three others, or all of them, that make the same amount, also less a discount that was still open. Out of more than `among` only pairs are tried. What has less in common does not count: a customer's number beside that of an invoice. Nor if with the same number as much went back, if the number may be none, or if the names are clearly different (`Party`). When something is settled, others may become certain: this is repeated until nothing changes |
| The same number of alike ones on both sides, each fitting each | Certain, as one match of all: whichever is which, together they are right |
| When are numbers the same | Large or small letters, wide letters of Chinese, everything but letters and digits, and noughts in front of plain digits do not count: `RE-2026/0815`, `re 2026 0815` |
| When is a number in a text | If it stands there whole: `4711` is not in `47110`, `4711A` or `4.711,50`, but in `Rg4711/12`, where it is never certain. Of numbers in each other the longest counts. Shorter than `least` they are not looked for; broken by a space between two digits only if it has 8 letters and digits or more: `4711 0815`. In a text only numbers of the other list are found, so two texts have nothing in common |
| How sure a number in a text is | One with letters in it is. Digits only may be anything: they are certain if a word such as `Rechnung`, `Invoice`, `Nr.` or `发票` stands before them, if nothing else stands in the text, if they are seven or more and no day, or if the party agrees. Before or behind a currency they are an amount |
| Several in short | `RE-26-1001, 1002 and 1003` and `RE-26-1001/1002` name all of them: three digits or more behind a number stand for its last ones, with nothing but signs and one word for "and" between them (English, German, Dutch, French, Spanish, Portuguese, Italian, Polish, Scandinavian, Chinese). They are only certain together with the first one: `RE-26-1001/450` may be 450.00 for it. `1001, 450 EUR` and `1001, 450,00` name one |
| From one to another | `RE-26-1001 to 1003`, `1001 bis 1003`, `1001-1003`: all between them, 200 at most, that are in the other list; certain only if all together are right |
| Which numbers name nobody | Those that would make more than 100,000 pairs by themselves: most of all entries have them, as a customer number does |
| Same party | Written alike, as with numbers. Clearly different are names of which not even a long word is alike (`alike` below 45), if both are in Latin letters or both are not, and neither text speaks of the other. Of several `NoNumber` ways, those of the same party are preferred to all others |
| Nought | An amount of 0 goes with another of the same number, but is never part of a sum and never found without a number |
| 50.00 and -50.00 | Are not added to a sum that is right without them. If -50.00 or more went back with the number of what was paid, that is `Back` |

## What was taken back

`returned(&list, &rules)` looks in **one** list, as a bank statement: `left` in its `Outcome` are the earlier ones, `right` those with `Entry::back` that take them back, with the opposite amount (`-50.00` for `50.00`) and never before them. All else is as with `reconcile`; a fee of `Rules::fees` may have been taken on top. Take what it matched out of the list **before** you look for the invoices, and those are open again. In its `difference` the sign of the later one is turned: 55.00 and -58.00 are +3.00, so much more was taken back.

```rust
use jiff::civil::date;
use reconcile::{Entry, Rules, returned};

let debit = Entry { amount: 50_00, currency: "EUR".into(), date: date(2026, 12, 1), numbers: vec!["E2E-1001".into()], ..Entry::default() };
let refused = Entry { amount: -50_00, date: date(2026, 12, 4), back: true, ..debit.clone() };
let out = returned(&[debit, refused], &Rules::default())?;
assert_eq!((&out.matched[0].left[..], &out.matched[0].right[..]), (&[0][..], &[1][..]));
# Ok::<(), reconcile::Error>(())
```

## What is there twice

```rust
use jiff::civil::date;
use reconcile::{Entry, Rules, duplicates};

let bill = |number: &str, day| Entry {
    amount: -80_00, currency: "EUR".into(), date: date(2026, 12, day),
    numbers: vec![number.into()], parties: vec!["Tank AG".into()], ..Entry::default()
};
let found = duplicates(&[bill("T-9", 1), bill("T-10", 2), bill("t 9", 20)], &Rules::default())?;
assert_eq!(found.len(), 1);
assert_eq!((&found[0].entries[..], found[0].numbers[0].as_str(), found[0].days), (&[0, 2][..], "T-9", 19));
# Ok::<(), reconcile::Error>(())
```

Two may be the same if amount and currency agree and they have a number in common, unless their names are clearly different: two suppliers may both have an invoice 1001. Or, if one of them has no number, a party in common, and `Rules::days` from the first to the last of all that go together so; each is in one group only. With different numbers they never are: a rent is paid every month. One without a number that could be either of two goes with the nearest day. It returns `Vec<Twice { entries: Vec<usize>, numbers: Vec<String>, parties: Vec<String>, days: u32 }>`: `numbers` and `parties` are those all of them have. Not found: the same invoice with another amount or in another currency, with a typing mistake in its number, or with no number and no party. Amounts of 0 are left out. Of `Rules` it uses `days`, `entries` and `letters`.

## Read what a bank gives out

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

`statements` sees by itself what a file is. It returns one `Statement` for each in the file. **Look at `adds_up()` before you book.**

| File | Where it is used | Does the bank say enough for `adds_up()`? |
| --- | --- | --- |
| camt.052, camt.053, camt.054 | Everywhere, more and more | camt.053 yes; the others if they have balances or sums of the entries |
| MT940, MT942 | Europe, Asia | MT940 yes; MT942 if it has sums of both sides |
| OFX, QFX | United States, Canada, Brazil, France | No: `closing` only |
| BAI2 | United States, Britain, Australia | Yes |
| CODA | Belgium | Yes |
| CFONB 120 | France | Yes |
| Norma 43 (AEB43) | Spain | Yes |
| QIF, by `qif(file, currency, days, lines)` | Programs for money at home | No |
| CSV, by `table(file, &columns, lines)` | Everywhere | If there is a column with balances: each has to follow from the one before. That says nothing of the first line's own amount, nor of whole lines missing at either end; without balances nothing says that a line is missing |

| Field of `Statement` | |
| --- | --- |
| `account`, `currency`, `number: String` | `number` is what the bank numbers them by, if it does |
| `from`, `to: Option<Date>` | The days it is about |
| `opening`, `closing: Option<i64>` | How much there was, and is |
| `lines: Vec<Line>` | |
| `sums: Option<bool>` | Whether there are as many lines and as much money as the bank counted |
| `notes: Vec<String>` | What belongs to no line |

`adds_up() -> Option<bool>` is whether balances and sums are right, without what is pending; `None` if neither is said. `payments() -> Vec<&Line>` are all lines, with `parts` instead of those that have some.

| Field of `Line` | |
| --- | --- |
| `amount: i64`, `currency: String` | Above nought: came in; below: went out |
| `booked`, `valued: Option<Date>` | The day it was booked, and from which it counts |
| `pending: bool` | Not booked yet; may still change or go away. Leave it out when you book |
| `reversal: bool`, `reason: String` | Takes back an earlier one, and why, as the bank calls it: `AC04`. MT940 below |
| `numbers: Vec<String>` | What stands in places of its own: reference of the payer, of the invoice, of the bank. `NOTPROVIDED` and the like are left out |
| `texts: Vec<String>` | What was written to it, the pieces of long texts put together |
| `name`, `party: String` | Name and account of the other side; empty if not said |
| `sort: String` | What the bank calls it: `PMNT/RCDT/ESCT`, `166`, `NTRF` |
| `original: Option<(i64, String)>` | The amount before it was changed from another currency |
| `parts: Vec<Line>` | The payments of a collective booking, if the file says how much each is and they add up; else empty |

`Line::entry(day)` makes an `Entry` of it: the day it was booked, else that from which it counts, else `day`; `party` and `name` as `parties`, `original` as `also`, `reversal` as `back`. If you have to come back from a place in `entries` to the line, keep the list of lines.

- **MT940** has no fixed form for its texts. Understood are that of German banks (`?20…`, `EREF+`, `SVWZ+`), and that with codes between slashes (`/EREF/…/REMI/…`), as in the Netherlands; anything else becomes one text. A line takes something back if it is marked `RC` or `RD`; if its code is `RTI`, as in `NRTI`; if the bank gives a German code for returns (108 to 111, 159, 160, 181 to 184, 193, 199, 899) that fits the direction; or if its text has a word such as `Rückgabe` or `Returned` **and** a reason of ISO 20022, as `AC04`. The reason is taken from the text, else from `?34`, turned into that of ISO where one number means one reason. A bank that says it in another way is not understood: compare the first return you get.
- **Letters** may be UTF-8 or UTF-16, with or without a mark in front, else they are taken for Windows-1252; XML has to say so. Tables from the Far East in GBK or Shift_JIS have to be turned into UTF-8 first: read as they are, the words are wrong.
- **CODA** is read by version 2.3 of its description; what newer versions have put into places that were empty comes as text.
- **OFX and QIF** also hold shares and funds: these are left out.
- **QIF** says no currency, and may leave open whether 3/4 is in March or April: `days: Option<Days>` is `Days::YearFirst`, `DayFirst`, `MonthFirst`, or `None` to find it out; if both can be, that is the error `unclear`.

### CSV of any bank

Each has columns of its own. `columns` proposes which is which, from what stands in them, from their heads in fourteen languages, and from the balances. Show it to somebody once, keep it, and give it to `table` every time.

```rust
use reconcile::{Amount, Days, columns, table};

let file = "Buchung;Empfänger;Verwendungszweck;Betrag;Saldo\n\
02.12.2026;Muster GmbH;RE-2026-0815;1.119,00;1.319,00\n\
01.12.2026;Tank AG;\"Karte; 4711\";-80,00;200,00\n\
01.12.2026;Beispiel AG;RE-2026-0814;25,00;280,00\n";
let found = columns(file.as_bytes(), "EUR")?;
assert_eq!((&found.columns.amount, found.columns.days, found.columns.balance), (&Amount::One(3), Days::DayFirst, Some(4)));
assert!(found.proven);                 // the balances agree with every amount
assert!(found.unsure.is_empty());      // else what somebody has to look at

let one = table(file.as_bytes(), &found.columns, 100_000)?;
assert_eq!((one.lines[0].amount, one.opening, one.adds_up()), (1119_00, Some(255_00), Some(true)));
# Ok::<(), reconcile::Error>(())
```

Keep `Columns`, not the `Proposal`: with the feature `serde` as JSON, else field by field, all are public:

| Field of `Columns` | |
| --- | --- |
| `separator: char`, `point: char` | Between the cells; before the cents |
| `skip`, `foot: usize` | Rows before the heads, and behind the last line: totals |
| `heads: Vec<String>` | One for each column, empty where there is none |
| `days: Days` | `YearFirst`, `DayFirst` or `MonthFirst` |
| `booked: usize`; `valued`, `balance`, `currencies`, `name`, `party`, `sort: Option<usize>` | Columns by their place, from 0 |
| `numbers`, `texts: Vec<usize>` | Several may be |
| `currency: String` | For lines that say none |
| `amount: Amount` | `One(n)`; `Turned(n)` if what goes out is above nought; `Two { into, out }`; `Marked { amount, mark, into, out }` if another column says `C` or `D` |

Heads that are used have to be the same next time, else it is the error `other_heads` with the first that is not and what stands there now. A row without a day and an amount that only has a text is more of the text above it. Every other row between has to have **as many cells as the first line, and to be readable, or the file is `damaged`**: a row is never skipped. If the file does not end with the end of a line, the last amount, day or balance is compared with those above it, so that one that breaks off is told; a text that breaks off there is not noticed.

`Proposal::unsure` holds what is only a guess: `days` (3/4 in March or April), `point` (1.234 dinars or 1,234), `amount` (which column, or whether it came in or went out), `booked`, `currency`, `name`, `party` (several could be it), `texts` (the longest was taken), `heads` (fewer than columns), `rows` (some between the lines are none: `table` will be `damaged` there; or the last one breaks off). `Proposal::rest` are the columns nobody uses.

## What became of a list

```rust
use reconcile::{Field, changes};

let old = [["A1", "Bolt", "1.50"], ["A2", "Nut", "0.10"], ["A3", "Pin", "2.00"]].map(Vec::from);
let new = [["A3", "Pin", "2.01"], ["A1", "Bolt", "1.75"], ["A4", "Ring", "3"]].map(Vec::from);
let out = changes(&old, &new, &[Field::Key, Field::Text, Field::Number { points: ('.', '.'), off: "0.01".into() }])?;
assert_eq!((&out.came[..], &out.went[..]), (&[2][..], &[1][..])); // places in the new and in the old list
let one = &out.changed[0];
assert_eq!((one.old, one.new, one.columns[0].column, one.columns[0].by.as_deref()), (0, 1, 2, Some("0.25")));
assert_eq!(out.close.len(), 1);                                  // the pin: within the 0.01
# Ok::<(), reconcile::Error>(())
```

One `Field` for each column: `Key` (several make one together), `Text`, `Number { points: (char, char), off: String }`, `Ignored`. Blanks around a text do not count, nor how a number is written: with the point `,` `1.250,00` is `1250`. `points` are those of the old and of the new list, as two systems may differ: with the wrong one `5.000` is five or five thousand. In a column of numbers `by` is `None` if one of the two is no number: **do not pass over it**, a dearer price may be behind it. `Changes { came, went, changed: Vec<Change>, close: Vec<Change>, same: usize, twice }`; `Change { old, new, columns: Vec<Changed { column, by: Option<String>, small: bool }> }`. **Look at `twice`:** lines whose key is there more than once, or empty, and which are not the same; which of them is which nobody can say.

## Ordered, come, billed

```rust
use reconcile::{Finding, Item, Tolerance, three_way};

let item = |quantity: &str, price: &str| Item { key: "4500012345/10".into(), quantity: quantity.into(), price: price.into() };
let out = three_way(
    &[item("10", "2.50")],                // the order
    Some(&[item("6", ""), item("2", "")]), // all deliveries; None for services
    &[item("10", "2.60")],                // all invoices, with this one
    "EUR",
    &Tolerance::default(),                // of 100, for quantities and for prices
)?;
let found: Vec<_> = out[0].findings.iter().map(|(f, by)| (*f, by.as_str())).collect();
assert_eq!(found, [(Finding::MoreBilled, "2"), (Finding::PriceHigher, "0.1"), (Finding::ToCome, "2")]);
assert_eq!(out[0].too_much, 6_00);        // 2 × 2.50 that did not come, 10 × 0.10 too dear
assert!(Finding::MoreBilled.stops() && !Finding::ToCome.stops());
# Ok::<(), reconcile::Error>(())
```

`Tolerance { quantity, price }` are decimals as text, `"5"` for 5 of 100, empty for nothing, 100 at most. Quantity: so much more may come than was ordered; and so much more be billed than came, but never more than that above the order, so it is not taken twice. Price: so much higher than ordered. What is within them is told, too, and does not stop.

`Item::key` is what the three have in common for one line, best number and line of the order; quantities are in the same unit, below nought for what is credited or sent back. It returns `Vec<Position { key, ordered, came, billed: Vec<usize>, findings, too_much: i64 }>`, one for each key.

| `Finding`, with `code()` | By how much | `stops()` |
| --- | --- | --- |
| `NotOrdered` | How many | yes |
| `MoreBilled` than came | How many | yes |
| `PriceHigher` than ordered | For one, the highest | yes |
| `NoPrice` in the order or the invoice | | yes |
| `MoreCame` than ordered | How many | yes |
| `ToCome`, `ToBill` | How many are still open | no |
| `PriceLower` | For one, the lowest | no |
| `MoreBilledWithin`, `PriceHigherWithin`, `MoreCameWithin` | As above, but no more than is allowed; not in `too_much` | no |

## Rules from what was decided

For what has no invoice: rent, fees, fuel. Give it the entries of which somebody has said where they go.

```rust
use reconcile::{Entry, Learn, Rules, assigned, learnt};

let paid = |amount: i64, text: &str, party: &str| Entry { amount, currency: "EUR".into(), texts: vec![text.into()], parties: vec![party.into()], ..Entry::default() };
let decided = [
    (paid(-800_00, "rent January", "Haus & Grund GmbH"), "4210".to_string()),
    (paid(-800_00, "rent February", "HAUS GRUND"), "4210".to_string()),
    (paid(-820_00, "rent March", "Haus und Grund"), "4210".to_string()),
];
let found = learnt(&decided, &Learn::default())?;           // three alike at least, and none that went elsewhere
assert_eq!((found[0].rule.to.as_str(), found[0].rule.party.as_str(), &found[0].agree[..]), ("4210", "Haus & Grund GmbH", &[0, 1, 2][..]));

// Somebody has looked at it, and you have kept it: which rules fit each entry?
let rules = [found[0].rule.clone()];
assert_eq!(assigned(&[paid(-820_00, "April", "Haus & Grund GmbH")], &rules, &Rules::default())?, [vec![0]]);
# Ok::<(), reconcile::Error>(())
```

A rule, `Assign { to, party, words, without, comes, currency, from, until }`, may also be written by hand: `to` is whatever you want to read again; a party by its name, however it is written; words that all have to stand there, and `without` none of these; whether it `comes` in; `from` and `until` which amount, without its sign. If the rules that fit an entry go to different places, let somebody decide. `Learn { times: 3, percent: 100, entries: 200_000 }`: `percent` is 51 to 100: with 90 instead of 100, one of ten may have gone elsewhere. `Learnt { rule, agree, against, amounts }` says which; `amounts` are the least and the most of those that agree, without a sign, for you to look at: the rule itself has no `from` and `until` and leaves `currency` empty, which means any; put them in if a rent should not take a deposit. Words are what stands between blanks and signs: of a Chinese sentence only the whole is one.

How good that is: of 4,000 made decisions, one in fifty of them a mistake, the usual `Learn` made rules that then put 1,550 to 1,740 of the next 4,000 right, 0 to 3 wrong, and left the others open; with 90 it was 3,460 to 3,600 right and 70 to 90 wrong.

## Small things

- `units("12.5", "EUR") -> Option<i64>` makes 1250 of a decimal, with `.` or `,` and nothing between thousands; `None` if it is none or finer than the currency. A sign in front may be there, a digit before the point must.
- `written(1250, "EUR") -> String` is the other way round: `12.50`, with a point and as many digits behind it as the currency has.
- `decimals("JPY") -> u32` is 0: the digits behind the point by ISO 4217, and 2 for what it does not know.
- `alike("Miller GmbH & Co", "MILLER GMBH") -> u8` is 100: how alike two names are, without case, accents, signs, the order of words and what a company is by law; from 85 on they are probably meant to be the same. `Meyer` and `Meier` are alike and other people. Names in Latin letters are what it was made for; others are compared letter by letter.

## Errors

`Error::code()` never changes once published; `to_string()` adds what it holds. A `match` may name all variants: a new one comes only with a new version 0.x.

| Code | Variant | When | What to do |
| --- | --- | --- | --- |
| `too_large` | `TooLarge(Limit)` | More `Limit::Entries` or `Letters` than the rules allow (for files: more lines than you said); `Amount`: all amounts of a list together are above 2.3 × 10¹⁸; `Steps`: too many rules without a party in `assigned` | Take fewer at a time |
| `bad_currency` | `BadCurrency(Side, usize)` | Not three capital letters: `Side::Left` or `Side::Right`, and the place in the list. With one list only it is `Left` | Fix the entry |
| `bad_discount` | `BadDiscount(Side, usize)` | Not above nought, not less than the amount, or in the second list | Fix the entry |
| `bad_line` | `BadLine(&'static str, usize)` | `changes`: not as many cells as fields; `three_way`: no key, or a quantity or price that is no number. The name of the list, as `billed`, and the place in it | Fix the line |
| `bad_rules` | `BadRules(&'static str)` | A field of the rules, or an argument, that cannot be: its name | Fix the call |
| `unknown_format` | `UnknownFormat` | None of the files above; for `columns`: no table with days and amounts | Ask for another file |
| `unclear` | `Unclear(&'static str)` | `qif`: `days` | Ask somebody, and say it |
| `other_heads` | `OtherHeads(usize, String)` | `table`: the first column that has another head than described, and what stands there | Ask `columns` again |
| `damaged` | `Damaged(usize)` | It breaks off, has a row with more or fewer cells than the others, or holds an amount, a day or a sign that cannot be; at which byte the line or element begins, or where what is missing should be | Fetch it again; nothing of it is returned |

## Limits

Measured on one core of a laptop (Intel i5-12450H), optimised build; invoices against payments, of which a tenth came in two parts and a tenth without a number; files with 100,000 lines:

| `reconcile` | Time | Memory with the lists themselves |
| --- | --- | --- |
| 1,000 with 1,100 | 3 ms | 4 MB |
| 10,000 with 11,000 | 35 ms | 20 MB |
| 50,000 with 55,000 | 0.22 s | 93 MB |
| 200,000 with 220,000 | 1.3 s | 345 MB |

| Others | Time |
| --- | --- |
| `duplicates` in 220,000 | 0.15 s |
| `statements`: camt.053 of 31 MB, OFX, MT940, BAI2 | 0.3 s, 0.1 s, 0.1 s, 0.03 s |
| `table`; `columns`, of any size | 0.06 s; 0.06 s |
| `changes` of 200,000 lines | 0.10 s |
| `three_way` with 200,000 lines in each list | 0.3 s |
| `learnt` from 200,000 decisions; `assigned` with 5,000 rules | 0.5 s; 0.4 s |

`changes` takes 5,000,000 lines and 1,000 columns, `three_way` 1,000,000 lines in each list. To look for other ways costs steps: 60,000 entries of which every 40 share a number are looked at to the end, of 200,000 a tenth. Then `cut` is true, and `steps` may be more. To a program `reconcile` adds 0.6 MB, `statements` 0.2 MB more, `table` with `columns` 0.13 MB, each of the others less than 0.1 MB.

Time grows with the entries, not with their square. In the worst case, when very many have the same number or amount, `steps` ends it after one to three seconds, and `cut` says so. Reading the texts comes on top: 10 to 50 MB a second.

It uses one core and starts no threads; give long lists to a background task.

## What it was checked against

- Some 190 example files of open projects: amounts and days are the same as those of `mt-940` (32 files; but for one line taken back, whose sign that has the wrong way round), `ofxparse` (36), `bai2` (7), `quiffen` (18), `php-coda-parser` (6) and `Cfonb.NET` (1) wherever both read them. All Norma 43 files add up but two, one made up and one cut.
- 38 tables of banks from three open projects: day, amount and sign were proposed right, or told to be unsure; three with nothing but `1111/11/11` for a day were refused.
- 200 made tables with balances, each spoilt 40 times (a digit changed, cut off, a byte left out): of 8,000, 108 had wrong or missing lines and nothing told it, all of them the first line's amount or cut right at the end of a line.
- Files cut, with bytes changed at random and with a record missing: an error or `adds_up()` not `Some(true)`, never a panic.

**Not checked:** files right from the banks of customers; CODA of version 2.4 and later, whose description could not be had; QIF of other programs than Quicken in other languages. Before you use a format for the first time, compare one statement with what the bank shows.

## Why not other libraries

| For | Looked at | Why not |
| --- | --- | --- |
| Putting together | Hyperswitch Recon | A service of its own, tied to a payment platform |
| | polars, DataFusion | Joining by a number is the first step only: that it is the only way, sums, numbers in texts and what is left open would all have to be written around it |
| | recon-kit 0.2 | One with one only, by amount and day alone, which it calls exact: numbers in texts are not looked at |
| Sums | subset_sum, dpss | Find one solution or all; whether there is a second is the question here, and that has to be found soon |
| XML | quick-xml | Used |
| camt | sepa 0.12 | Made for payment files, very complete; of 28 example files of banks it reads 21 (it wants the namespace, and no older versions), and 32 MB at most. This crate reads all 28 |
| MT940 | mt940 1.1 | As strict as the book, which banks are not: of 33 example files of banks it reads 15. This crate reads all but one, which has no closing balance |

## Licence

Apache-2.0.
