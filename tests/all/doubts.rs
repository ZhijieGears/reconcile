//! What looks certain and is not: it has to be asked about, with the reason.

use jiff::civil::date;
use reconcile::{Discount, Doubt, Entry, Kind, Match, Rules, Unsure, reconcile};

use crate::entry;

const ANTON: &str = "Anton Ahorn GmbH";
const BERTA: &str = "Berta Beispiel KG";

fn usual(left: &[Entry], right: &[Entry]) -> (Vec<Match>, Vec<Unsure>) {
    let out = reconcile(left, right, &Rules::default()).unwrap();
    (out.matched, out.unsure)
}

fn ways(unsure: &Unsure) -> Vec<(Vec<usize>, Vec<usize>)> {
    let all = unsure.ways.iter();
    all.map(|w| (w.left.clone(), w.right.clone())).collect()
}

/// Nothing is certain, and there is one question of this kind.
#[track_caller]
fn asks(left: &[Entry], right: &[Entry], doubt: Doubt) -> Unsure {
    let (matched, unsure) = usual(left, right);
    assert_eq!(matched, []);
    assert_eq!(unsure.len(), 1, "{unsure:?}");
    assert_eq!(unsure[0].doubt, doubt, "{unsure:?}");
    unsure[0].clone()
}

#[track_caller]
fn is_certain(left: &[Entry], right: &[Entry]) {
    let (matched, unsure) = usual(left, right);
    assert_eq!((matched.len(), unsure.len()), (1, 0), "{unsure:?}");
}

#[test]
fn an_amount_behind_a_number_is_no_number() {
    let left = [
        entry(90_000, 0, &["RE-2026-1001"], &[], &[ANTON]),
        entry(45_000, 0, &["RE-2026-1450"], &[], &[BERTA]),
    ];
    for text in [
        "RE-2026-1001, 450 EUR Anzahlung",
        "RE-2026-1001 / 450 Euro",
        "RE-2026-1001/450",
    ] {
        let right = [entry(45_000, 5, &[], &[text], &[ANTON])];
        let (matched, unsure) = usual(&left, &right);
        assert_eq!(matched, [], "{text}");
        assert_eq!(unsure.len(), 1, "{text}");
    }
    // Whichever it is, his own is among what is asked.
    let right = [entry(45_000, 5, &[], &["RE-2026-1001/450"], &[ANTON])];
    let mut all = ways(&asks(&left, &right, Doubt::Number));
    all.sort_unstable();
    assert_eq!(all, [(vec![0], vec![0]), (vec![1], vec![0])]);
    let left = [
        entry(90_000, 0, &["RE-2026-1001"], &[], &[ANTON]),
        entry(100_200, 0, &["RE-2026-1002"], &[], &[ANTON]),
    ];
    let right = [entry(
        100_200,
        5,
        &[],
        &["RE-2026-1001, 1002.00 EUR"],
        &[ANTON],
    )];
    let (matched, unsure) = usual(&left, &right);
    assert_eq!((matched.len(), unsure.len()), (0, 1));
    // Both of them, and all of it: that is certain.
    let right = [entry(190_200, 5, &[], &["RE-2026-1001, 1002"], &[ANTON])];
    is_certain(&left, &right);
    // Only the one it is short for.
    let right = [entry(100_200, 5, &[], &["RE-2026-1001, 1002"], &[ANTON])];
    asks(&left, &right, Doubt::Number);
}

#[test]
fn from_one_to_another_is_certain_only_as_a_whole() {
    let number = |n: i32| format!("RE-2026-{}", 1001 + n);
    let left: Vec<Entry> = (0..3)
        .map(|n| entry(1000 + i64::from(n), 0, &[&number(n)], &[], &[]))
        .collect();
    let paid = |amount| [entry(amount, 5, &[], &["RE-2026-1001 bis 1003"], &[])];
    is_certain(&left, &paid(3003));
    asks(&left, &paid(1002), Doubt::Number);
}

#[test]
fn paid_twice_in_two_ways() {
    let open = Entry {
        discounts: vec![Discount {
            until: date(2026, 1, 11),
            amount: 2_000,
        }],
        ..entry(100_000, 0, &["RE-1001"], &[], &[ANTON])
    };
    let paid = |amount, day| entry(amount, day, &[], &["RE-1001"], &[ANTON]);
    let one = asks(
        std::slice::from_ref(&open),
        &[paid(98_000, 5), paid(100_000, 20)],
        Doubt::Several,
    );
    assert_eq!(ways(&one), [(vec![0], vec![1]), (vec![0], vec![0])]);
    // The discount was no longer open: there is only one way.
    let (matched, _) = usual(&[open], &[paid(98_000, 15), paid(100_000, 20)]);
    assert_eq!(matched.len(), 1);

    let open = [entry(100_000, 0, &["RE-1001"], &[], &[ANTON])];
    let one = asks(
        &open,
        &[paid(50_000, 5), paid(50_000, 6), paid(100_000, 20)],
        Doubt::Several,
    );
    assert_eq!(ways(&one), [(vec![0], vec![2]), (vec![0], vec![0, 1])]);
}

#[test]
fn several_named_and_one_of_them_paid() {
    let left = [
        entry(10_000, 0, &["RE-1001"], &[], &[]),
        entry(5_000, 0, &["RE-1002"], &[], &[]),
        entry(5_000, 0, &["RE-1003"], &[], &[]),
    ];
    let right = [entry(10_000, 5, &[], &["RE-1001 RE-1002 RE-1003"], &[])];
    let one = asks(&left, &right, Doubt::Several);
    assert_eq!(ways(&one), [(vec![1, 2], vec![0]), (vec![0], vec![0])]);
}

/// The number of an invoice says more than that of the customer, which many have.
#[test]
fn a_number_less_in_common_is_no_other_way() {
    let left = [
        entry(10_000, 0, &["RE-1001", "K-77001"], &[], &[]),
        entry(5_000, 0, &["RE-1002", "K-77001"], &[], &[]),
        entry(5_000, 0, &["RE-1003", "K-77001"], &[], &[]),
    ];
    let right = [entry(10_000, 5, &[], &["RE-1001 K-77001"], &[])];
    is_certain(&left, &right);
    let right = [entry(10_000, 5, &[], &["K-77001"], &[])];
    asks(&left, &right, Doubt::Several);
}

#[test]
fn somebody_else() {
    let left = [entry(10_000, 0, &["RE-1001"], &[], &[BERTA])];
    let paid = |text: &str, who: &str| [entry(10_000, 5, &[], &[text], &[who])];
    let one = asks(&left, &paid("RE-1001", "Firma Zebra AG"), Doubt::Party);
    assert!(one.ways[0].strangers);
    // Where others may pay it is certain, and still told.
    let rules = Rules {
        strangers: true,
        ..Rules::default()
    };
    let out = reconcile(&left, &paid("RE-1001", "Firma Zebra AG"), &rules).unwrap();
    assert!(out.matched[0].strangers);
    // Cut off, for somebody who is named, in other letters, an account only.
    is_certain(&left, &paid("RE-1001", "BERTA BEISP"));
    is_certain(
        &left,
        &paid("RE-1001 fuer Berta Beispiel", "Firma Zebra AG"),
    );
    is_certain(&left, &paid("RE-1001", "ベルタ株式会社"));
    is_certain(&left, &paid("RE-1001", "DE89370400440532013000"));

    // Perhaps the number is wrong, and it is for his own one.
    let left = [
        left[0].clone(),
        entry(10_000, 0, &["RE-1002"], &[], &["Zebra AG"]),
    ];
    let one = asks(&left, &paid("RE-1001", "ZEBRA"), Doubt::Party);
    assert_eq!(ways(&one), [(vec![1], vec![0]), (vec![0], vec![0])]);
}

/// A payout of a marketplace is with none of those who bought.
#[test]
fn many_at_once_are_nobodys_in_particular() {
    let left = [
        entry(10_000, 0, &["RE-1001"], &[], &[ANTON]),
        entry(5_000, 0, &["RE-1002"], &[], &[BERTA]),
    ];
    let right = [entry(
        15_000,
        5,
        &[],
        &["RE-1001 RE-1002"],
        &["Marktplatz AG"],
    )];
    is_certain(&left, &right);
}

#[test]
fn digits_that_may_be_anything() {
    let run = |number: &str, text: &str, who: &str| {
        let left = [entry(10_000, 0, &[number], &[], &[ANTON])];
        usual(&left, &[entry(10_000, 5, &[], &[text], &[who])])
    };
    for (number, text) in [
        ("10115", "Musterweg 1, 10115 Berlin"),
        ("20261203", "Zahlung vom 2026-12-03"),
        ("RE-2026-1001", "RE-2026-1001-1"),
    ] {
        let (matched, unsure) = run(number, text, "");
        assert_eq!(
            (matched.len(), unsure[0].doubt),
            (0, Doubt::Number),
            "{text}"
        );
    }
    // The same party: no chance. But another number stays another number.
    assert_eq!(run("10115", "Musterweg 1, 10115 Berlin", ANTON).0.len(), 1);
    assert_eq!(run("RE-2026-1001", "RE-2026-1001-1", ANTON).0, []);
    assert_eq!(run("10115", "Rechnung 10115", "").0.len(), 1);
}

/// An address of somebody else, and another amount: that is none at all, and hides nothing.
#[test]
fn an_address_does_not_stand_in_the_way() {
    let left = [
        entry(10_000, 0, &["10115"], &[], &[ANTON]),
        entry(7_700, 0, &["10900"], &[], &[BERTA]),
    ];
    let right = [entry(
        7_700,
        3,
        &[],
        &["Musterweg 1, 10115 Berlin"],
        &[BERTA],
    )];
    let one = asks(&left, &right, Doubt::NoNumber);
    assert_eq!(ways(&one), [(vec![1], vec![0])]);
}

#[test]
fn what_was_taken_back() {
    let left = [entry(5_000, 0, &["RE-1001"], &[], &[ANTON])];
    let paid = |amount, day| entry(amount, day, &[], &["RE-1001"], &[ANTON]);
    for returned in [-5_000, -5_300] {
        let right = [paid(5_000, 3), paid(returned, 6)];
        let one = asks(&left, &right, Doubt::Back);
        assert_eq!(ways(&one), [(vec![0], vec![0, 1]), (vec![0], vec![0])]);
    }
    // The same with a bill that was cancelled.
    let left = [
        left[0].clone(),
        entry(-5_000, 1, &["G-7001"], &["RE-1001"], &[ANTON]),
    ];
    let right = [entry(5_000, 3, &[], &["RE-1001 G-7001"], &[ANTON])];
    asks(&left, &right, Doubt::Back);
    // Some of it given back changes nothing.
    let (matched, _) = usual(&left[..1], &[paid(5_000, 3), paid(-700, 6)]);
    assert_eq!(matched.len(), 1);
}

#[test]
fn a_part_is_only_certain_if_nothing_else_explains_it() {
    let rules = Rules {
        partial: true,
        ..Rules::default()
    };
    let open = Entry {
        discounts: vec![Discount {
            until: date(2026, 1, 11),
            amount: 2_000,
        }],
        ..entry(100_000, 0, &["RE-1001"], &[], &[ANTON])
    };
    let paid = |amount, day| [entry(amount, day, &[], &["RE-1001"], &[ANTON])];
    let run = |left: &[Entry], right: &[Entry]| {
        let out = reconcile(left, right, &rules).unwrap();
        (out.matched, out.unsure)
    };
    let left = [open];
    assert_eq!(run(&left, &paid(5, 5)).0, []);
    assert_eq!(run(&left, &paid(4_999, 5)).0, []);
    assert_eq!(run(&left, &paid(5_000, 5)).0.len(), 1);
    // The discount, taken too late.
    let (matched, unsure) = run(&left, &paid(98_000, 25));
    assert_eq!(matched, []);
    assert_eq!(unsure[0].ways[0].why, [(Kind::Late, -2_000)]);
    // Money given back of the same customer, which nobody named.
    let left = [
        entry(35_000, 0, &["RE-1001"], &[], &[ANTON]),
        entry(-5_000, 1, &["G-7001"], &[], &[ANTON]),
    ];
    for rules in [&rules, &Rules::default()] {
        let out = reconcile(&left, &paid(30_000, 5), rules).unwrap();
        assert_eq!(out.matched, []);
        let all = ways(&out.unsure[0]);
        assert_eq!(all, [(vec![0, 1], vec![0]), (vec![0], vec![0])]);
    }
}

#[test]
fn the_likeliest_first() {
    let left = [
        entry(41_200, 0, &["RE-2026-1012"], &[], &[ANTON]),
        entry(
            42_100,
            0,
            &["RE-2026-1021"],
            &[],
            &["DE89370400440532013000"],
        ),
    ];
    let right = [entry(
        42_100,
        5,
        &[],
        &["RE-2026-1012"],
        &["DE89370400440532013000"],
    )];
    let one = asks(&left, &right, Doubt::Amount);
    assert_eq!(ways(&one)[0], (vec![1], vec![0]));
}

/// Weeks between an invoice and its payment are usual: of the same party that is told.
#[test]
fn long_after_the_invoice() {
    let left = [entry(10_000, 0, &["RE-1001"], &[], &[ANTON])];
    let paid = |day, who| [entry(10_000, day, &[], &["danke"], &[who])];
    let count = |day, who, rules: &Rules| {
        let out = reconcile(&left, &paid(day, who), rules).unwrap();
        (out.matched.len(), out.unsure.len())
    };
    let usual = Rules::default();
    assert_eq!(count(19, ANTON, &usual), (0, 1));
    assert_eq!(count(60, ANTON, &usual), (0, 1));
    assert_eq!(count(61, ANTON, &usual), (0, 0));
    assert_eq!(count(-19, ANTON, &usual), (0, 0));
    assert_eq!(count(19, BERTA, &usual), (0, 0));
    let near = Rules {
        party_days: 0,
        ..Rules::default()
    };
    assert_eq!(count(19, ANTON, &near), (0, 0));
    assert_eq!(count(5, ANTON, &near), (0, 1));
}
