//! What is not equal and belongs together all the same.

use jiff::civil::date;
use reconcile::{Discount, Doubt, Entry, Error, Fee, Kind, Rate, Rules, reconcile};

use crate::entry;

/// Which go together, by how much they differ, and why.
type Told = (Vec<usize>, Vec<usize>, Option<i64>, Vec<(Kind, i64)>);

fn run(left: &[Entry], right: &[Entry], rules: &Rules) -> (Vec<Told>, Vec<(Doubt, Vec<Told>)>) {
    let told =
        |m: &reconcile::Match| (m.left.clone(), m.right.clone(), m.difference, m.why.clone());
    let out = reconcile(left, right, rules).unwrap();
    (
        out.matched.iter().map(told).collect(),
        out.unsure
            .iter()
            .map(|u| (u.doubt, u.ways.iter().map(told).collect()))
            .collect(),
    )
}

/// With a discount of 2 % until the tenth day and 1 % until the twentieth.
fn invoice(amount: i64, number: &str) -> Entry {
    Entry {
        discounts: vec![
            Discount {
                until: date(2026, 1, 11),
                amount: amount / 50,
            },
            Discount {
                until: date(2026, 1, 21),
                amount: amount / 100,
            },
        ],
        ..entry(amount, 0, &[number], &[], &["Muster GmbH"])
    }
}

fn paid(amount: i64, day: i32, text: &str) -> Entry {
    entry(amount, day, &[], &[text], &["MUSTER GMBH"])
}

fn fees(all: &[(&str, i64, &str)]) -> Rules {
    let fee = |(currency, fixed, percent): &(&str, i64, &str)| Fee {
        currency: (*currency).to_owned(),
        fixed: *fixed,
        percent: (*percent).to_owned(),
    };
    Rules {
        fees: all.iter().map(fee).collect(),
        ..Rules::default()
    }
}

fn rates(from: &str, to: &str, rate: &str, percent: &str) -> Rules {
    Rules {
        rates: vec![Rate {
            from: from.into(),
            to: to.into(),
            rate: rate.into(),
            percent: percent.into(),
        }],
        ..Rules::default()
    }
}

#[test]
fn a_discount_is_taken_in_time_or_not() {
    let rules = Rules::default();
    // 1190.00 less 2 % are 1166.20, less 1 % 1178.10.
    for (amount, day, kind) in [
        (116_620, 10, Kind::Discount),
        (116_620, 11, Kind::Late),
        (117_810, 11, Kind::Discount),
        (117_810, 20, Kind::Discount),
        (117_810, 21, Kind::Late),
    ] {
        let (matched, unsure) = run(
            &[invoice(119_000, "RE-1001")],
            &[paid(amount, day, "RE-1001")],
            &rules,
        );
        let less = amount - 119_000;
        let told: Told = (vec![0], vec![0], Some(less), vec![(kind, less)]);
        if kind == Kind::Discount {
            assert_eq!((matched, unsure), (vec![told], vec![]), "{amount} {day}");
        } else {
            let unsure_wanted = vec![(Doubt::Amount, vec![told])];
            assert_eq!((matched, unsure), (vec![], unsure_wanted), "{amount} {day}");
        }
    }
    // A cent off is another thing.
    let (matched, unsure) = run(
        &[invoice(119_000, "RE-1001")],
        &[paid(116_619, 3, "RE-1001")],
        &rules,
    );
    assert_eq!((matched.len(), unsure[0].1[0].3.len()), (0, 0));
}

#[test]
fn a_bill_that_goes_out_has_a_discount_too() {
    let mut bill = invoice(119_000, "T-1001");
    bill.amount = -119_000;
    let (matched, _) = run(&[bill], &[paid(-116_620, 3, "T-1001")], &Rules::default());
    assert_eq!(matched[0].3, [(Kind::Discount, 2_380)]);
}

#[test]
fn a_discount_on_several_together() {
    let left = [
        invoice(100_000, "RE-1001"),
        invoice(50_000, "RE-1002"),
        entry(7_000, 0, &["RE-1003"], &[], &[]),
    ];
    // 2 % of 1500.00, nothing of 70.00.
    let one = [paid(154_000, 5, "RE-1001, RE-1002, RE-1003")];
    let (matched, _) = run(&left, &one, &Rules::default());
    let why = vec![(Kind::Discount, -3_000)];
    assert_eq!(matched, [(vec![0, 1, 2], vec![0], Some(-3_000), why)]);
    // Too late for 2 %.
    let one = [paid(154_000, 12, "RE-1001, RE-1002, RE-1003")];
    let (matched, unsure) = run(&left, &one, &Rules::default());
    assert_eq!((matched.len(), unsure[0].0), (0, Doubt::Amount));
    assert_eq!(unsure[0].1[0].3, [(Kind::Late, -3_000)]);
    // One in two parts: the last has to be in time.
    let two = |last| [paid(60_000, 5, "RE-1001"), paid(38_000, last, "RE-1001")];
    let (matched, _) = run(&left[..1], &two(10), &Rules::default());
    assert_eq!(matched[0].3, [(Kind::Discount, -2_000)]);
    assert_eq!(run(&left[..1], &two(11), &Rules::default()).0, []);
}

#[test]
fn a_fee_is_kept_back() {
    let rules = fees(&[("EUR", 25, "1.4"), ("EUR", 0, "2,9"), ("USD", 99, "")]);
    let left = [entry(10_010, 0, &["RE-1001"], &[], &[])];
    // 1.4 % of 100.10 are 1.4014: 1.40 or, rounded up, 1.41, and 0.25; 2.9 % are 2.9029.
    for (fee, is) in [
        (165, true),
        (166, true),
        (290, true),
        (291, true),
        (164, false),
        (167, false),
        (99, false),
    ] {
        let (matched, _) = run(&left, &[paid(10_010 - fee, 9, "RE-1001")], &rules);
        let wanted: Vec<Told> = if is {
            vec![(vec![0], vec![0], Some(-fee), vec![(Kind::Fee, -fee)])]
        } else {
            vec![]
        };
        assert_eq!(matched, wanted, "{fee}");
    }
    // Of what goes out more goes.
    let left = [entry(-10_010, 0, &["RE-1001"], &[], &[])];
    let (matched, _) = run(&left, &[paid(-10_175, 9, "RE-1001")], &rules);
    assert_eq!(matched[0].3, [(Kind::Fee, -165)]);
}

#[test]
fn a_payout_less_the_fee_of_each() {
    // 0.25 + 1.4 % each: 1.65, 0.53, 0.39, of 170.00 at once only 2.63.
    let left = [
        entry(10_000, 0, &["O-1001"], &[], &[]),
        entry(2_000, 0, &["O-1002"], &[], &[]),
        entry(1_000, 0, &["O-1003"], &[], &[]),
    ];
    let rules = fees(&[("EUR", 25, "1.4")]);
    for fee in [165 + 53 + 39, 25 + 182] {
        let payout = [paid(13_000 - fee, 3, "O-1001 O-1002 O-1003")];
        let (matched, _) = run(&left, &payout, &rules);
        let why = vec![(Kind::Fee, -fee)];
        assert_eq!(matched, [(vec![0, 1, 2], vec![0], Some(-fee), why)]);
    }
    assert_eq!(
        run(&left, &[paid(12_800, 3, "O-1001 O-1002 O-1003")], &rules).0,
        []
    );
}

#[test]
fn a_discount_and_some_cents() {
    let rules = Rules {
        difference: 3,
        ..Rules::default()
    };
    let left = [invoice(119_000, "RE-1001")];
    let (matched, _) = run(&left, &[paid(116_618, 3, "RE-1001")], &rules);
    let why = vec![(Kind::Discount, -2_380), (Kind::Small, -2)];
    assert_eq!(matched, [(vec![0], vec![0], Some(-2_382), why)]);
    let (matched, _) = run(&left, &[paid(119_003, 3, "RE-1001")], &rules);
    assert_eq!(matched[0].3, [(Kind::Small, 3)]);
    assert_eq!(run(&left, &[paid(119_004, 3, "RE-1001")], &rules).0, []);
}

#[test]
fn another_currency_by_the_rate_given() {
    let left = [entry(10_000, 0, &["RE-1001"], &[], &[])];
    let dollars = |amount| {
        let mut paid = paid(amount, 3, "RE-1001");
        paid.currency = "USD".into();
        [paid]
    };
    // 1 EUR = 1.0825 USD: 108.25 USD are 100.00 EUR, 109.33 USD are 100.997… EUR.
    for (rules, amount, difference) in [
        (rates("EUR", "USD", "1.0825", ""), 10_825, Some(0)),
        (rates("EUR", "USD", "1.0825", ""), 10_826, None),
        (rates("EUR", "USD", "1.0825", "1"), 10_933, Some(100)),
        (rates("EUR", "USD", "1.0825", "1"), 10_935, None),
        (rates("USD", "EUR", "0.5", ""), 20_000, Some(0)),
    ] {
        let (matched, unsure) = run(&left, &dollars(amount), &rules);
        if let Some(by) = difference {
            let why = if by == 0 {
                vec![]
            } else {
                vec![(Kind::Rate, by)]
            };
            assert_eq!(matched, [(vec![0], vec![0], Some(by), why)], "{amount}");
        } else {
            assert_eq!((matched.len(), unsure[0].0), (0, Doubt::Amount), "{amount}");
        }
    }
    // Yen have no digits behind the point, dinars three.
    let mut yen = paid(16_250, 3, "RE-1001");
    yen.currency = "JPY".into();
    let (matched, _) = run(&left, &[yen], &rates("EUR", "JPY", "162.5", ""));
    assert_eq!(matched.len(), 1);
    let mut dinars = paid(33_333, 3, "RE-1001");
    dinars.currency = "KWD".into();
    let (matched, _) = run(&left, &[dinars], &rates("KWD", "EUR", "3", ""));
    assert_eq!(matched.len(), 1);
}

#[test]
fn another_currency_with_what_it_was_changed_into() {
    let mut left = [entry(10_000, 0, &["RE-1001"], &[], &[])];
    let mut right = [paid(10_911, 3, "RE-1001")];
    right[0].currency = "USD".into();
    right[0].also = vec![(10_050, "EUR".into()), (10_000, "EUR".into())];
    let sure: Vec<Told> = vec![(vec![0], vec![0], Some(0), vec![])];
    assert_eq!(run(&left, &right, &Rules::default()).0, sure);
    // It is known that it is not so much, whatever a rate says.
    right[0].also = vec![(9_999, "EUR".into())];
    let near = rates("EUR", "USD", "1.0911", "5");
    let (matched, unsure) = run(&left, &right, &near);
    assert_eq!(
        (matched.len(), unsure[0].0, unsure[0].1[0].2),
        (0, Doubt::Amount, Some(-1))
    );
    // Said on the other side.
    left[0].also = vec![(10_911, "USD".into())];
    right[0].also.clear();
    assert_eq!(run(&left, &right, &Rules::default()).0, sure);
    // Without a number, by the amount said: a proposal.
    left[0].numbers.clear();
    assert_eq!(
        run(&right, &left, &Rules::default()).1,
        [(Doubt::NoNumber, sure)]
    );
}

#[test]
fn what_is_paid_in_part() {
    let rules = Rules {
        partial: true,
        ..Rules::default()
    };
    let left = [
        entry(10_000, 0, &["RE-1001"], &[], &["Muster GmbH"]),
        entry(5_000, 0, &["RE-1002"], &[], &["Beispiel AG"]),
    ];
    let two = [
        paid(3_000, 5, "RE-1001"),
        paid(2_000, 40, "RE-1001 rest later"),
    ];
    let part: Told = (
        vec![0],
        vec![0, 1],
        Some(-5_000),
        vec![(Kind::Part, -5_000)],
    );
    assert_eq!(run(&left, &two, &rules).0, std::slice::from_ref(&part));
    // Without the rule somebody has to decide.
    let (matched, unsure) = run(&left, &two, &Rules::default());
    assert_eq!(matched, []);
    assert_eq!(
        unsure,
        [(Doubt::Amount, vec![(part.0, part.1, part.2, vec![])])]
    );

    let none = |left: &[Entry], right: &[Entry]| {
        let (matched, _) = run(left, right, &rules);
        assert_eq!(matched, [], "{right:?}");
    };
    // Too much; also for something else; taken back; by somebody else; of the amount of another invoice of his.
    none(&left[..1], &[paid(10_001, 5, "RE-1001")]);
    none(&left, &[paid(3_000, 5, "RE-1001 and RE-1002")]);
    none(&left, &[paid(-3_000, 5, "RE-1001")]);
    none(
        &left,
        &[entry(3_000, 5, &[], &["RE-1001"], &["Beispiel AG"])],
    );
    let mut wrong = left.clone();
    wrong[1].parties = vec!["Muster GmbH".into()];
    none(&wrong, &[paid(5_000, 5, "RE-1001")]);
    // An account says nothing about a name.
    let account = [entry(
        3_000,
        5,
        &[],
        &["RE-1001"],
        &["DE89370400440532013000"],
    )];
    assert_eq!(run(&left, &account, &rules).0.len(), 1);
}

#[test]
fn the_wrong_number_with_the_right_amount() {
    let left = [
        entry(10_000, 0, &["RE-1001"], &[], &["Beispiel AG"]),
        entry(5_000, 0, &["RE-1002"], &[], &["Muster GmbH"]),
    ];
    let right = [paid(5_000, 5, "RE-1001")];
    let (matched, unsure) = run(&left, &right, &Rules::default());
    assert_eq!(matched, []);
    // The number says one, the exact amount the other: the latter goes first.
    let ways = vec![
        (vec![1], vec![0], Some(0), vec![]),
        (vec![0], vec![0], Some(-5_000), vec![]),
    ];
    assert_eq!(unsure, [(Doubt::Amount, ways)]);
    // Not even a rule makes the wrong number right then.
    let rules = Rules {
        difference: 5_000,
        strangers: true,
        ..Rules::default()
    };
    assert_eq!(run(&left, &right, &rules).0, []);
    assert_eq!(run(&left[..1], &right, &rules).0.len(), 1);
}

#[test]
fn what_people_would_think_of() {
    for (asked, paid_is, kind) in [
        (11_900, 19_100, Kind::Swapped),
        (45_670, 45_760, Kind::Swapped),
        (11_900, -11_900, Kind::Sign),
    ] {
        let (matched, unsure) = run(
            &[entry(asked, 0, &["RE-1001"], &[], &[])],
            &[paid(paid_is, 3, "RE-1001")],
            &Rules::default(),
        );
        assert_eq!(matched, []);
        assert_eq!(unsure[0].1[0].3, [(kind, paid_is - asked)]);
    }
}

#[test]
fn a_rule_is_not_enough_if_others_have_the_number() {
    // 98.35 would be 100.00 less the fee, but there is another payment for it.
    let left = [entry(10_000, 0, &["RE-1001"], &[], &[])];
    let right = [paid(9_835, 3, "RE-1001"), paid(700, 3, "RE-1001")];
    let rules = fees(&[("EUR", 25, "1.4")]);
    let (matched, unsure) = run(&left, &right, &rules);
    assert_eq!((matched.len(), unsure[0].0), (0, Doubt::Amount));
    assert_eq!(run(&left, &right[..1], &rules).0.len(), 1);
}

#[test]
fn the_same_party_and_amount_where_that_is_enough() {
    let rules = Rules {
        party: true,
        ..Rules::default()
    };
    let left = [entry(10_000, 0, &["RE-1001"], &[], &["Muster GmbH"])];
    let thanks = |day| paid(10_000, day, "thanks");
    let sure = |left: &[Entry], right: &[Entry], rules: &Rules| run(left, right, rules).0.len();
    assert_eq!(sure(&left, &[thanks(5)], &rules), 1);
    assert_eq!(sure(&left, &[thanks(5)], &Rules::default()), 0);
    // Too far away; there is another one, even far away; the name is only alike; another number is named.
    assert_eq!(sure(&left, &[thanks(6)], &rules), 0);
    assert_eq!(sure(&left, &[thanks(5), thanks(90)], &rules), 0);
    let mut two = [left[0].clone(), left[0].clone()];
    two[1].numbers = vec!["RE-1002".into()];
    assert_eq!(sure(&two, &[thanks(5)], &rules), 0);
    let alike = [entry(10_000, 3, &[], &["thanks"], &["MUSTER AG"])];
    assert_eq!(sure(&left, &alike, &rules), 0);
    assert_eq!(sure(&left, &[paid(10_000, 5, "RE-0999")], &rules), 0);
    // One that waits for somebody to decide could be meant, too.
    let mut waits = two;
    waits[1].amount = 10_000;
    let right = [thanks(3), paid(9_000, 3, "RE-1002")];
    assert_eq!(sure(&waits, &right, &rules), 0);
}

#[test]
fn without_a_number_a_usual_difference_is_proposed() {
    let left = [invoice(119_000, "RE-1001")];
    let (_, unsure) = run(&left, &[paid(116_620, 3, "thanks")], &Rules::default());
    let told = (
        vec![0],
        vec![0],
        Some(-2_380),
        vec![(Kind::Discount, -2_380)],
    );
    assert_eq!(unsure, [(Doubt::NoNumber, vec![told])]);
    // Not of strangers.
    let other = [entry(116_620, 3, &[], &["thanks"], &["Beispiel AG"])];
    assert_eq!(run(&left, &other, &Rules::default()).1, []);
}

#[test]
fn names_written_differently_are_a_hint() {
    let left = [entry(
        10_000,
        0,
        &["RE-1001"],
        &[],
        &["Miller GmbH & Co. KG"],
    )];
    let right = [
        entry(10_000, 1, &[], &["thanks"], &["Someone Else"]),
        entry(10_000, 4, &[], &["thanks"], &["MILLER GMBH"]),
        entry(10_000, 2, &[], &["thanks"], &["Another"]),
    ];
    let out = reconcile(&left, &right, &Rules::default()).unwrap();
    assert_eq!((out.matched.len(), out.right), (0, vec![0, 2]));
    let way = &out.unsure[0].ways[..];
    assert_eq!((way.len(), &way[0].right[..]), (1, &[1][..]));
    assert_eq!(way[0].parties.len(), 0);
    let names = [("Miller GmbH & Co. KG".to_owned(), "MILLER GMBH".to_owned())];
    assert_eq!(way[0].names, names);
    // Nor with a letter mistyped.
    let left = [entry(
        10_000,
        0,
        &["RE-1001"],
        &[],
        &["Schmidt Metallbau GmbH"],
    )];
    let right = [
        entry(10_000, 1, &[], &["thanks"], &["Someone Else"]),
        entry(10_000, 4, &[], &["thanks"], &["SCHMITD METALLBAU"]),
    ];
    let out = reconcile(&left, &right, &Rules::default()).unwrap();
    assert_eq!(
        (out.matched.len(), &out.unsure[0].ways[0].right[..]),
        (0, &[1][..])
    );
}

#[test]
fn terms_that_cannot_be_are_errors() {
    let bad = |rules: &Rules| reconcile(&[], &[], rules).unwrap_err();
    for fee in [
        ("EUR", -1, ""),
        ("eur", 1, ""),
        ("EUR", 1, "-1"),
        ("EUR", 1, "101"),
        ("EUR", 1, "1%"),
    ] {
        assert_eq!(bad(&fees(&[fee])), Error::BadRules("fees"), "{fee:?}");
    }
    assert_eq!(bad(&fees(&[("EUR", 1, "1"); 21])), Error::BadRules("fees"));
    for (from, to, rate, percent) in [
        ("EUR", "EUR", "1", ""),
        ("EUR", "usd", "1", ""),
        ("EUR", "USD", "0", ""),
        ("EUR", "USD", "-1", ""),
        ("EUR", "USD", "", ""),
        ("EUR", "USD", "1", "x"),
    ] {
        assert_eq!(
            bad(&rates(from, to, rate, percent)),
            Error::BadRules("rates")
        );
    }
    // The same twice, in whichever direction.
    let mut twice = rates("EUR", "USD", "1.1", "");
    twice.rates.extend(rates("USD", "EUR", "0.9", "").rates);
    assert_eq!(bad(&twice), Error::BadRules("rates"));

    let side = |left: &[Entry], right: &[Entry]| {
        reconcile(left, right, &Rules::default())
            .unwrap_err()
            .to_string()
    };
    let mut nought = invoice(100, "RE-1001");
    nought.discounts[0].amount = 0;
    let mut all = invoice(100, "RE-1001");
    all.discounts[1].amount = 100;
    let good = [invoice(200, "RE-1001")];
    assert!(side(&[good[0].clone(), nought], &[]).starts_with("bad_discount: left"));
    assert!(side(&[all], &[]).starts_with("bad_discount: left"));
    // On the second list nobody would look at it.
    assert_eq!(side(&[], &good), "bad_discount: right 0");
    let mut also = paid(100, 0, "");
    also.also = vec![(100, "Euro".into())];
    assert_eq!(side(&[], &[also]), "bad_currency: right 0");
}

/// If each were compared with each, this would take minutes.
#[test]
fn very_many_alike_with_every_rule() {
    let rules = Rules {
        difference: 100,
        partial: true,
        party: true,
        fees: fees(&[("EUR", 25, "1.4"), ("EUR", 0, "2.9")]).fees,
        ..rates("EUR", "USD", "1.08", "2")
    };
    let all = vec![entry(1_990, 0, &[], &[], &["Muster GmbH"]); 60_000];
    let (matched, unsure) = run(&all, &all[1..], &rules);
    assert_eq!((matched.len(), unsure.len()), (0, 1));
}

fn abroad(amount: i64, currency: &str, day: i32, numbers: &[&str], texts: &[&str]) -> Entry {
    Entry {
        currency: currency.into(),
        ..entry(amount, day, numbers, texts, &[])
    }
}

/// Sold in pounds, kept back in pounds, paid out in euros.
#[test]
fn a_fee_before_the_money_is_changed() {
    let fee = |currency: &str, fixed, percent: &str| Fee {
        currency: currency.into(),
        fixed,
        percent: percent.into(),
    };
    let rules = |fee: Fee| Rules {
        fees: vec![fee],
        ..rates("GBP", "EUR", "1.15", "")
    };
    // 100.00 less 10 % and 0.30 are 89.70 GBP, and 103.155 EUR.
    let sold = [abroad(10_000, "GBP", 0, &["O-1001"], &[])];
    for came in [10_315, 10_316] {
        let (matched, _) = run(
            &sold,
            &[abroad(came, "EUR", 3, &["O-1001"], &[])],
            &rules(fee("GBP", 30, "10")),
        );
        assert_eq!(matched.len(), 1, "{came}");
        assert_eq!(matched[0].3[0], (Kind::Fee, -1_030));
    }
    // 115.00 EUR less 10 % and 0.30 EUR are 103.20.
    let came = [abroad(10_320, "EUR", 3, &["O-1001"], &[])];
    let (matched, _) = run(&sold, &came, &rules(fee("EUR", 30, "10")));
    assert_eq!(matched[0].3[0].0, Kind::Fee);
    assert_eq!(run(&sold, &came, &rules(fee("GBP", 30, "10"))).0, []);
}

#[test]
fn a_discount_and_a_fee() {
    // 1000.00 less 20.00; of 980.00 are kept back 0.25 and 1.4 %.
    let left = [invoice(100_000, "RE-1001")];
    let rules = fees(&[("EUR", 25, "1.4")]);
    let (matched, _) = run(&left, &[paid(96_603, 5, "RE-1001")], &rules);
    let why = vec![(Kind::Discount, -2_000), (Kind::Fee, -1_397)];
    assert_eq!(matched, [(vec![0], vec![0], Some(-3_397), why)]);
    // Too late for the discount.
    assert_eq!(run(&left, &[paid(96_603, 25, "RE-1001")], &rules).0, []);
}

/// A payout for several orders, each of them changed and rounded by itself.
#[test]
fn several_at_once_in_another_currency() {
    let sold = [
        abroad(1_001, "GBP", 0, &["O-1001"], &[]),
        abroad(2_003, "GBP", 0, &["O-1002"], &[]),
        abroad(3_005, "GBP", 0, &["O-1003"], &[]),
    ];
    let named = ["O-1001 O-1002 O-1003"];
    let run = |came: i64, rules: &Rules| {
        run(&sold, &[abroad(came, "EUR", 3, &[], &named)], rules)
            .0
            .len()
    };
    let plain = rates("GBP", "EUR", "1.15", "");
    // 60.09 GBP are 69.10 EUR; one by one 11.51, 23.03, 34.56.
    assert_eq!((run(6_910, &plain), run(6_907, &plain)), (1, 1));
    assert_eq!((run(6_920, &plain), run(6_900, &plain)), (0, 0));
    // Of each 10 % and 0.30 in pounds: 53.18 GBP, 61.16 EUR.
    let with_fee = Rules {
        fees: vec![Fee {
            currency: "GBP".into(),
            fixed: 30,
            percent: "10".into(),
        }],
        ..plain
    };
    assert_eq!((run(6_116, &with_fee), run(6_100, &with_fee)), (1, 0));
}
