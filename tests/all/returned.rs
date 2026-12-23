use reconcile::{Doubt, Entry, Fee, Kind, Match, Rules, returned};

use crate::entry;

fn back(amount: i64, day: i32, text: &str) -> Entry {
    Entry {
        back: true,
        ..entry(amount, day, &[], &[text], &["Muster GmbH"])
    }
}

fn first(amount: i64, day: i32, number: &str) -> Entry {
    entry(amount, day, &[number], &[], &["Muster GmbH"])
}

#[test]
fn a_debit_that_came_back() {
    let list = [
        first(5_000, 0, "E2E-1001"),
        back(-5_000, 6, "RETURN E2E-1001 insufficient funds"),
        first(5_000, 0, "E2E-1002"),
        first(-700, 2, "E2E-1003"),
        // A payment out that came back in.
        back(700, 3, "E2E-1003"),
    ];
    let out = returned(&list, &Rules::default()).unwrap();
    let pairs: Vec<_> = out
        .matched
        .iter()
        .map(|m| (&m.left[..], &m.right[..]))
        .collect();
    assert_eq!(pairs, [(&[0][..], &[1][..]), (&[3], &[4])]);
    assert_eq!(
        (out.matched[0].days, out.matched[0].difference),
        (6, Some(0))
    );
    assert_eq!((out.left, out.right), (vec![2], vec![]));
}

#[test]
fn never_before_it_was_made() {
    let list = [back(-5_000, 1, "E2E-1001"), first(5_000, 2, "E2E-1001")];
    let out = returned(&list, &Rules::default()).unwrap();
    assert_eq!((out.matched, out.unsure), (vec![], vec![]));
    assert_eq!((out.left, out.right), (vec![1], vec![0]));
    // Nor without a number.
    let list = [back(-5_000, 1, "back"), first(5_000, 2, "E2E-1001")];
    assert_eq!(returned(&list, &Rules::default()).unwrap().unsure, []);
}

#[test]
fn with_the_fee_of_the_bank() {
    let list = [first(5_000, 0, "E2E-1001"), back(-5_350, 6, "E2E-1001")];
    let rules = Rules {
        fees: vec![Fee {
            currency: "EUR".into(),
            fixed: 350,
            percent: String::new(),
        }],
        ..Rules::default()
    };
    let out = returned(&list, &rules).unwrap();
    // 3.50 more than it was.
    assert_eq!(out.matched[0].why, [(Kind::Fee, 350)]);
    let out = returned(&list, &Rules::default()).unwrap();
    assert_eq!(
        (out.unsure[0].doubt, out.unsure[0].ways[0].difference),
        (Doubt::Amount, Some(350))
    );
}

#[test]
fn part_of_it_and_without_a_number() {
    let list = [
        first(5_000, 0, "E2E-1001"),
        back(-1_000, 6, "E2E-1001 part"),
        first(8_000, 3, "E2E-1002"),
        back(-8_000, 6, "back"),
    ];
    let of = |m: &Match| (m.left.clone(), m.right.clone(), m.difference);
    let out = returned(&list, &Rules::default()).unwrap();
    let told: Vec<_> = out
        .unsure
        .iter()
        .map(|u| (u.doubt, of(&u.ways[0])))
        .collect();
    assert_eq!(
        told,
        [
            (Doubt::Amount, (vec![0], vec![1], Some(-4_000))),
            (Doubt::NoNumber, (vec![2], vec![3], Some(0))),
        ]
    );
    let rules = Rules {
        partial: true,
        ..Rules::default()
    };
    let out = returned(&list, &rules).unwrap();
    assert_eq!(of(&out.matched[0]), (vec![0], vec![1], Some(-4_000)));
}
