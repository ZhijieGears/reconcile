use reconcile::{Doubt, Entry, Error, Limit, Match, Outcome, Rules, Side, duplicates, reconcile};

use crate::entry;

fn usual(left: &[Entry], right: &[Entry]) -> Outcome {
    reconcile(left, right, &Rules::default()).unwrap()
}

/// Which go together.
type Pairs = Vec<(Vec<usize>, Vec<usize>)>;

fn pairs(matches: &[Match]) -> Pairs {
    matches
        .iter()
        .map(|m| (m.left.clone(), m.right.clone()))
        .collect()
}

fn doubts(out: &Outcome) -> Vec<(Doubt, Pairs)> {
    out.unsure
        .iter()
        .map(|u| (u.doubt, pairs(&u.ways)))
        .collect()
}

#[test]
fn number_and_amount_together_are_certain() {
    let left = [
        entry(
            11900,
            0,
            &["RE-2026-0815"],
            &[],
            &["DE89370400440532013000", "Muster GmbH"],
        ),
        entry(5000, 0, &["RE-2026-0816"], &[], &[]),
        entry(700, 3, &["RE-2026-0817"], &[], &[]),
    ];
    let right = [
        entry(
            5000,
            40,
            &["NOTPROVIDED-1"],
            &["Rechnung RE 2026/0816 vom 1.1."],
            &[],
        ),
        entry(
            11900,
            2,
            &[],
            &["Re.Nr. RE20260815"],
            &["DE89 3704 0044 0532 0130 00"],
        ),
        entry(900, 2, &[], &["thank you"], &[]),
    ];
    let out = usual(&left, &right);
    assert_eq!(
        out.matched,
        [
            Match {
                left: vec![0],
                right: vec![1],
                numbers: vec!["RE-2026-0815".into()],
                parties: vec!["DE89370400440532013000".into()],
                strangers: false,
                days: 2,
                difference: Some(0),
                names: vec![],
                why: vec![],
            },
            Match {
                left: vec![1],
                right: vec![0],
                numbers: vec!["RE-2026-0816".into()],
                parties: vec![],
                strangers: false,
                days: 40,
                difference: Some(0),
                names: vec![],
                why: vec![],
            },
        ]
    );
    assert_eq!(
        (out.unsure.len(), out.left, out.right),
        (0, vec![2], vec![2])
    );
}

#[test]
fn a_cent_off_is_not_the_same_unless_it_may_be() {
    let left = [
        entry(1000, 0, &["A-1001"], &[], &[]),
        entry(2000, 0, &["A-1002"], &[], &[]),
    ];
    let right = [
        entry(1001, 0, &["A-1001"], &[], &[]),
        entry(1950, 0, &["A-1002"], &[], &[]),
    ];
    let out = usual(&left, &right);
    assert_eq!(out.matched, []);
    let one = |n: usize| (Doubt::Amount, vec![(vec![n], vec![n])]);
    assert_eq!(doubts(&out), [one(0), one(1)]);
    assert_eq!(out.unsure[1].ways[0].difference, Some(-50));

    let rules = Rules {
        difference: 1,
        ..Rules::default()
    };
    let out = reconcile(&left, &right, &rules).unwrap();
    assert_eq!(pairs(&out.matched), [(vec![0], vec![0])]);
    assert_eq!(out.matched[0].difference, Some(1));
    assert_eq!(doubts(&out), [one(1)]);
}

#[test]
fn the_exact_one_is_not_certain_beside_a_near_one() {
    let left = [entry(1000, 0, &["A-1001"], &[], &[])];
    let right = [
        entry(999, 0, &["A-1001"], &[], &[]),
        entry(1000, 0, &["A-1001"], &[], &[]),
    ];
    let rules = Rules {
        difference: 5,
        ..Rules::default()
    };
    let out = reconcile(&left, &right, &rules).unwrap();
    assert_eq!(out.matched, []);
    // Both would settle it: which of them did, nobody can tell. The exact one is told first.
    let ways = vec![(vec![0], vec![1]), (vec![0], vec![0])];
    assert_eq!(doubts(&out), [(Doubt::Several, ways)]);
}

#[test]
fn currencies_are_never_mixed() {
    let left = [entry(1000, 0, &["A-1001"], &[], &["Muster"])];
    let mut right = left.clone();
    right[0].currency = "USD".into();
    let out = usual(&left, &right);
    // The number says they belong together, the amounts say nothing: shown, never certain.
    assert_eq!(out.matched, []);
    assert_eq!(doubts(&out), [(Doubt::Currency, vec![(vec![0], vec![0])])]);
    assert_eq!(out.unsure[0].ways[0].difference, None);

    // Without a number nothing puts them together.
    let mut left = left;
    left[0].numbers.clear();
    right[0].numbers.clear();
    assert_eq!(
        usual(&left, &right),
        Outcome {
            left: vec![0],
            right: vec![0],
            ..Outcome::default()
        }
    );
}

#[test]
fn one_payment_for_several_invoices() {
    let left = [
        entry(1000, 0, &["RE-1001"], &[], &[]),
        entry(2500, 0, &["RE-1002"], &[], &[]),
        entry(-300, 0, &["GU-1003"], &[], &[]),
        entry(400, 0, &["RE-1004"], &[], &[]),
    ];
    let right = [entry(
        3200,
        9,
        &[],
        &["RE-1001, RE-1002 abzgl. GU-1003"],
        &[],
    )];
    let out = usual(&left, &right);
    assert_eq!(pairs(&out.matched), [(vec![0, 1, 2], vec![0])]);
    assert_eq!(out.matched[0].numbers, ["GU-1003", "RE-1001", "RE-1002"]);
    assert_eq!(out.left, [3]);
}

#[test]
fn an_invoice_paid_in_parts() {
    let left = [entry(1000, 0, &["RE-1001"], &[], &[])];
    let right = [
        entry(400, 5, &[], &["RE-1001 part 1"], &[]),
        entry(600, 35, &[], &["RE-1001 rest"], &[]),
    ];
    assert_eq!(
        pairs(&usual(&left, &right).matched),
        [(vec![0], vec![0, 1])]
    );
    // With one more only some of them add up: somebody has to look.
    let right = [
        right[0].clone(),
        right[1].clone(),
        entry(70, 36, &[], &["RE-1001 fee"], &[]),
    ];
    let out = usual(&left, &right);
    assert_eq!(out.matched, []);
    assert_eq!(doubts(&out), [(Doubt::Part, vec![(vec![0], vec![0, 1])])]);
    assert_eq!(out.right, [2]);
}

#[test]
fn what_can_go_two_ways_is_left_open() {
    let left = [entry(1000, 0, &["RE-1001"], &[], &[])];
    let right = [
        entry(1000, 1, &["RE-1001"], &[], &[]),
        entry(1000, 2, &["RE-1001"], &[], &[]),
    ];
    let out = usual(&left, &right);
    let ways = vec![(vec![0], vec![0]), (vec![0], vec![1])];
    assert_eq!(doubts(&out), [(Doubt::Several, ways)]);
    assert_eq!(
        (out.left.len(), out.right.len(), out.unsure[0].more),
        (0, 0, false)
    );

    // As many on both sides: whichever is which, together they are right.
    let left = [left[0].clone(), left[0].clone()];
    assert_eq!(
        pairs(&usual(&left, &right).matched),
        [(vec![0, 1], vec![0, 1])]
    );

    // Two sets that add up.
    let left = [entry(1000, 0, &["RE-1001"], &[], &[])];
    let right = [400, 600, 300, 700].map(|a| entry(a, 0, &["RE-1001"], &[], &[]));
    let ways = vec![(vec![0], vec![0, 1]), (vec![0], vec![2, 3])];
    let out = usual(&left, &right);
    assert_eq!(out.unsure.len(), 1);
    assert_eq!(out.unsure[0].doubt, Doubt::Part);
    let mut found = pairs(&out.unsure[0].ways);
    found.sort();
    assert_eq!(found, ways);
}

/// What is certain makes others certain.
#[test]
fn what_is_settled_is_out_of_the_way() {
    // The payment names both invoices, but is for the second; the first has one of its own.
    let left = [
        entry(1000, 0, &["RE-1001"], &[], &[]),
        entry(1000, 0, &["RE-1002"], &[], &[]),
    ];
    let right = [
        entry(1000, 0, &[], &["RE-1001 paid, now RE-1002"], &[]),
        entry(1000, 0, &["RE-1001"], &[], &[]),
    ];
    // Three pairs would do: only people know.
    assert_eq!(doubts(&usual(&left, &right))[0].0, Doubt::Several);
    // Here the rest of an invoice is alone after its other payment has gone elsewhere.
    let left = [
        entry(1000, 0, &["RE-1001"], &[], &[]),
        entry(300, 0, &["RE-1002"], &[], &[]),
    ];
    let right = [
        entry(1000, 0, &["RE-1001"], &[], &[]),
        entry(300, 0, &[], &["RE-1002 RE-1001"], &[]),
    ];
    assert_eq!(
        pairs(&usual(&left, &right).matched),
        [(vec![0], vec![0]), (vec![1], vec![1])]
    );
}

#[test]
fn several_on_both_sides_are_shown_together() {
    let left = [
        entry(600, 0, &["RE-1001"], &[], &[]),
        entry(400, 0, &["RE-1001"], &[], &[]),
    ];
    let right = [
        entry(700, 0, &["RE-1001"], &[], &[]),
        entry(300, 0, &["RE-1001"], &[], &[]),
    ];
    let out = usual(&left, &right);
    assert_eq!(
        doubts(&out),
        [(Doubt::Group, vec![(vec![0, 1], vec![0, 1])])]
    );
}

#[test]
fn without_a_number_it_is_a_guess() {
    let left = [
        entry(1000, 10, &["RE-1001"], &[], &["Muster GmbH"]),
        entry(2000, 10, &["RE-1002"], &[], &[]),
        entry(3000, 10, &["RE-1003"], &[], &["Beispiel AG"]),
    ];
    let right = [
        entry(1000, 12, &[], &["rent"], &["Other"]),
        entry(1000, 14, &[], &["thanks"], &["MUSTER GMBH"]),
        entry(2000, 16, &[], &[], &[]),
        entry(1800, 11, &[], &[], &["Beispiel AG"]),
        entry(1200, 12, &[], &[], &["Beispiel AG"]),
    ];
    let out = usual(&left, &right);
    assert_eq!(out.matched, []);
    let wanted = [
        (Doubt::NoNumber, vec![(vec![0], vec![1])]),
        (Doubt::NoNumber, vec![(vec![2], vec![3, 4])]),
    ];
    assert_eq!(doubts(&out), wanted);
    assert_eq!(out.unsure[0].ways[0].parties, ["Muster GmbH"]);
    // Six days are too many.
    assert_eq!((out.left, out.right), (vec![1], vec![0, 2]));
}

#[test]
fn nothing_owed_is_not_searched_for() {
    let left = [
        entry(0, 0, &["RE-1001"], &[], &[]),
        entry(0, 0, &[], &[], &["M"]),
    ];
    let right = [
        entry(0, 0, &["RE-1001"], &[], &[]),
        entry(0, 0, &[], &[], &["M"]),
    ];
    let out = usual(&left, &right);
    assert_eq!(
        (pairs(&out.matched), out.left, out.right),
        (vec![(vec![0], vec![0])], vec![1], vec![1])
    );
    // Two that cancel each other are no part of anything.
    let left = [entry(1000, 0, &["RE-1001"], &[], &[])];
    let right = [1000, 200, -200, 5].map(|a| entry(a, 0, &["RE-1001"], &[], &[]));
    assert_eq!(pairs(&usual(&left, &right).matched), [(vec![0], vec![0])]);
}

#[test]
fn searching_ends() {
    // A thousand payments for one number: no sum is tried, nothing hangs.
    let left = [entry(777_777, 0, &["RE-1001"], &[], &[])];
    let right: Vec<Entry> = (0..1000)
        .map(|n| entry(1000 + n, 0, &["RE-1001"], &[], &[]))
        .collect();
    let out = usual(&left, &right);
    assert_eq!(
        (out.matched.len(), out.unsure.len(), out.unsure[0].doubt),
        (0, 1, Doubt::Amount)
    );
    // Thirty that make the same sum in very many ways.
    let left = [entry(5000, 0, &["RE-1001"], &[], &[])];
    let right: Vec<Entry> = (0..30)
        .map(|_| entry(1000, 0, &["RE-1001"], &[], &[]))
        .collect();
    let out = usual(&left, &right);
    assert_eq!(
        (
            out.unsure[0].doubt,
            out.unsure[0].ways.len(),
            out.unsure[0].more
        ),
        (Doubt::Part, 10, true)
    );
    // Without steps left nothing is said that was not looked at.
    let out = reconcile(
        &left,
        &right,
        &Rules {
            steps: 0,
            ..Rules::default()
        },
    )
    .unwrap();
    assert_eq!((out.matched.len(), out.unsure[0].doubt), (0, Doubt::Amount));
}

#[test]
fn duplicates_are_found() {
    let list = [
        entry(1000, 0, &["RE-1001"], &[], &["Muster"]),
        entry(1000, 60, &["re 1001"], &[], &[]),
        // The rent: other numbers.
        entry(500, 0, &["M-01"], &[], &["Haus AG"]),
        entry(500, 3, &["M-02"], &[], &["Haus AG"]),
        // The same without a number, some days later; and long after.
        entry(80, 0, &[], &["fuel"], &["Tank"]),
        entry(80, 4, &["T-9"], &["fuel"], &["TANK"]),
        entry(80, 30, &[], &["fuel"], &["Tank"]),
        entry(0, 0, &["RE-1001"], &[], &[]),
        entry(0, 0, &["RE-1001"], &[], &[]),
    ];
    let found = duplicates(&list, &Rules::default()).unwrap();
    let told: Vec<_> = found
        .iter()
        .map(|t| {
            (
                t.entries.as_slice(),
                t.numbers.len(),
                t.parties.len(),
                t.days,
            )
        })
        .collect();
    assert_eq!(told, [(&[0, 1][..], 1, 0, 60), (&[4, 5][..], 0, 1, 4)]);
}

/// A chain of rents is not one rent.
#[test]
fn duplicates_do_not_go_on_and_on() {
    let rent = |day| entry(90_000, day, &[], &["Miete"], &["Haus AG"]);
    let list = [rent(0), rent(31), rent(61)];
    let run = |days, list: &[Entry]| {
        let rules = Rules {
            days,
            ..Rules::default()
        };
        let found = duplicates(list, &rules).unwrap();
        found.into_iter().map(|t| t.entries).collect::<Vec<_>>()
    };
    assert_eq!(run(5, &list), Vec::<Vec<usize>>::new());
    assert_eq!(run(31, &list), [[1, 2]]);
    assert_eq!(run(61, &list), [[0, 1, 2]]);
}

/// Every supplier counts from 1.
#[test]
fn the_same_number_of_two_suppliers() {
    let bill = |who: &str| entry(5_000, 0, &["1001"], &[], &[who]);
    let run = |list: &[Entry]| {
        let found = duplicates(list, &Rules::default()).unwrap();
        found.into_iter().map(|t| t.entries).collect::<Vec<_>>()
    };
    let (ahorn, zebra) = (bill("Ahorn GmbH"), bill("Zebra KG"));
    assert!(run(&[ahorn.clone(), zebra.clone()]).is_empty());
    let list = [ahorn, zebra, bill("AHORN"), bill("Zebra")];
    assert_eq!(run(&list), [[0, 2], [1, 3]]);
    // Nobody says who it is, or only another account: that is a question.
    let list = [
        bill("DE89370400440532013000"),
        bill("DE02120300000000202051"),
    ];
    assert_eq!(run(&list), [[0, 1]]);
}

#[test]
fn what_cannot_be_is_an_error() {
    let good = entry(1, 0, &[], &[], &[]);
    let bad = |currency: &str| Entry {
        currency: currency.into(),
        ..good.clone()
    };
    let rules = Rules::default();
    for currency in ["", "eur", "EURO", "€"] {
        let list = [good.clone(), bad(currency)];
        assert_eq!(
            reconcile(&[], &list, &rules).unwrap_err(),
            Error::BadCurrency(Side::Right, 1)
        );
        assert_eq!(
            duplicates(&list, &rules).unwrap_err(),
            Error::BadCurrency(Side::Left, 1)
        );
    }
    let long = entry(1, 0, &[], &["x".repeat(10_001).as_str()], &[]);
    assert_eq!(
        reconcile(&[long], &[], &rules).unwrap_err(),
        Error::TooLarge(Limit::Letters)
    );
    let few = Rules {
        entries: 1,
        ..rules.clone()
    };
    let two = [good.clone(), good.clone()];
    assert_eq!(
        reconcile(&two, &[], &few).unwrap_err(),
        Error::TooLarge(Limit::Entries)
    );
    for amount in [i64::MAX, i64::MIN] {
        let much = entry(amount, 0, &[], &[], &[]);
        assert_eq!(
            reconcile(&[much], &[], &rules).unwrap_err(),
            Error::TooLarge(Limit::Amount)
        );
    }
    for (field, rules) in [
        (
            "difference",
            Rules {
                difference: -1,
                ..rules.clone()
            },
        ),
        (
            "least",
            Rules {
                least: 0,
                ..rules.clone()
            },
        ),
        (
            "parts",
            Rules {
                parts: 13,
                ..rules.clone()
            },
        ),
        (
            "among",
            Rules {
                among: 1001,
                ..rules.clone()
            },
        ),
        (
            "ways",
            Rules {
                ways: 0,
                ..rules.clone()
            },
        ),
    ] {
        let error = reconcile(&[], &[], &rules).unwrap_err();
        assert_eq!(error, Error::BadRules(field));
        assert_eq!(error.to_string(), format!("bad_rules: {field}"));
    }
}

/// Numbers that are none of a business, by the thousand on both sides.
#[test]
fn what_all_have_in_common_says_nothing() {
    let list = |count: i64, own: &str| -> Vec<Entry> {
        (0..count)
            .map(|n| {
                entry(
                    1000 + n % 7,
                    (n % 300) as i32,
                    &["KD-7712", &format!("{own}{n}")],
                    &["KD-7712"],
                    &["Muster"],
                )
            })
            .collect()
    };
    let start = std::time::Instant::now();
    let (left, right) = (list(20_000, "RE-10"), list(20_000, "RE-10"));
    let out = usual(&left, &right);
    assert_eq!(
        (out.matched.len(), out.unsure.len(), out.cut),
        (20_000, 0, false)
    );
    // And nothing else in common.
    let out = usual(&left, &list(20_000, "ZZ-10"));
    assert_eq!(out.matched.len(), 0);
    assert!(start.elapsed().as_secs() < 60);
}

#[test]
fn one_payout_for_very_many_orders() {
    let left: Vec<Entry> = (0..30_000)
        .map(|n| entry(100 + n, 0, &[&format!("O-{n:06}"), "PAY-4711"], &[], &[]))
        .collect();
    let whole: i64 = left.iter().map(|e| e.amount).sum();
    let out = usual(&left, &[entry(whole, 3, &["PAY-4711"], &[], &[])]);
    assert_eq!(
        (out.matched.len(), out.matched[0].left.len(), out.left.len()),
        (1, 30_000, 0)
    );
}

/// Without enough steps less is said, never something else.
#[test]
fn when_the_steps_are_used_up_nothing_is_guessed() {
    let left = [
        entry(1000, 0, &["RE-1001"], &[], &[]),
        entry(1000, 1, &["RE-1001"], &[], &[]),
    ];
    let right = [entry(1000, 0, &["RE-1001"], &[], &[])];
    for steps in 0..20 {
        let out = reconcile(
            &left,
            &right,
            &Rules {
                steps,
                ..Rules::default()
            },
        )
        .unwrap();
        assert_eq!((out.matched.len(), out.unsure.len()), (0, 1), "{steps}");
        // Each of the three is looked at once: 1, 1 and 2.
        assert_eq!(out.cut, steps < 4, "{steps}");
    }
}

/// One without a number may be either of two: it never makes them one.
#[test]
fn different_numbers_are_never_twice() {
    let bill = |number: &str, day| Entry {
        amount: 80_00,
        currency: "EUR".into(),
        date: jiff::civil::date(2026, 12, day),
        numbers: (!number.is_empty())
            .then(|| number.to_owned())
            .into_iter()
            .collect(),
        texts: vec![],
        parties: vec!["Tank AG".into()],
        ..Entry::default()
    };
    let twice = |list: &[Entry]| -> Vec<Vec<usize>> {
        let found = duplicates(list, &Rules::default()).unwrap();
        found.into_iter().map(|t| t.entries).collect()
    };
    let list = [bill("A-1", 1), bill("", 3), bill("A-2", 4)];
    assert_eq!(twice(&list), [[1, 2]]);
    let list = [bill("A-2", 4), bill("", 3), bill("A-1", 1), bill("a 1", 28)];
    assert_eq!(twice(&list), [[0, 1], [2, 3]]);
    // On one day it is the same whoever comes first.
    let one = [bill("A-1", 1), bill("A-2", 1), bill("", 1)];
    let other = [bill("", 1), bill("A-2", 1), bill("A-1", 1)];
    assert_eq!(twice(&one), [[0, 2]]);
    assert_eq!(twice(&other), [[0, 2]]);
}

/// What people write when they pay several at once.
#[test]
fn several_invoices_in_short() {
    let entry = |amount, number: &str, text: &str| Entry {
        amount,
        currency: "EUR".into(),
        date: jiff::civil::date(2026, 12, 1),
        numbers: vec![number.into()],
        texts: vec![text.into()],
        parties: vec![],
        ..Entry::default()
    };
    let left = [
        entry(119_000, "RE-26-1001", ""),
        entry(25_050, "RE-26-1002", ""),
    ];
    let right = [entry(144_050, "B1", "RE-26-1001 und 1002 Alpha")];
    let out = usual(&left, &right);
    assert_eq!(pairs(&out.matched), [(vec![0, 1], vec![0])]);
}
