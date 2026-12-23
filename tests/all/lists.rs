//! Two versions of a list; what was ordered, came and is billed; rules from what was decided.

use std::collections::BTreeMap;

use reconcile::{
    Assign, Changes, Entry, Error, Field, Finding, Item, Learn, Limit, Rules, Tolerance, assigned,
    changes, learnt, three_way,
};

use crate::entry;

/// Which column, by how much, whether that is within the tolerance.
type Told = (usize, Option<String>, bool);

/// The key, what is found, and how much is too much.
type Judged = (String, Vec<(Finding, String)>, i64);

fn lines(list: &[&str]) -> Vec<Vec<String>> {
    let cells = |line: &&str| line.split('|').map(str::to_owned).collect();
    list.iter().map(cells).collect()
}

fn number(off: &str) -> Field {
    Field::Number {
        points: ('.', '.'),
        off: off.into(),
    }
}

#[test]
fn what_became_of_a_list() {
    let fields = [Field::Key, Field::Text, number("0.05"), Field::Ignored];
    let old = lines(&[
        "A1|Bolt|1.50|x",
        "A2|Nut|0.10|x",
        "A3|Screw|2|x",
        "A4|Pin|7.00|x",
        "A5|Cap|1|x",
    ]);
    let new = lines(&[
        "A4|Pin|7.04|y",
        "A6|Ring|3|y",
        "A1| Bolt |1.5|y",
        "A3|Screws|2.06|y",
        "A5|Cap||y",
    ]);
    let out = changes(&old, &new, &fields).unwrap();
    assert_eq!(
        (&out.came[..], &out.went[..], out.same, out.twice.len()),
        (&[1][..], &[1][..], 1, 0)
    );
    let told = |list: &[reconcile::Change]| -> Vec<(usize, usize, Vec<Told>)> {
        let columns = |c: &reconcile::Change| {
            c.columns
                .iter()
                .map(|c| (c.column, c.by.clone(), c.small))
                .collect()
        };
        list.iter().map(|c| (c.old, c.new, columns(c))).collect()
    };
    assert_eq!(
        told(&out.changed),
        [
            (
                2,
                3,
                vec![(1, None, false), (2, Some("0.06".into()), false)]
            ),
            // Nothing is no number.
            (4, 4, vec![(2, None, false)]),
        ]
    );
    assert_eq!(
        told(&out.close),
        [(3, 0, vec![(2, Some("0.04".into()), true)])]
    );
}

#[test]
fn a_key_that_is_there_twice() {
    let fields = [Field::Key, Field::Key, number("")];
    let old = lines(&["A|1|5", "A|1|6", "A|2|5", "B|1|1", "|| 9"]);
    let new = lines(&["A|1|6.0", "A|1|7", "A|2|5", "B|1|1", "B|1|1", "||9", "||8"]);
    let out = changes(&old, &new, &fields).unwrap();
    // 6 is 6.0; whether the 5 became the 7 nobody knows. The second B came.
    assert_eq!(out.twice, [(vec![0], vec![1]), (vec![], vec![6])]);
    assert_eq!(
        (&out.came[..], out.same, out.changed.len()),
        (&[4][..], 4, 0)
    );
}

#[test]
fn lists_that_cannot_be_compared() {
    let one = lines(&["A|1"]);
    let short = lines(&["A|1", "A"]);
    let fields = [Field::Key, Field::Text];
    assert_eq!(
        changes(&one, &short, &fields),
        Err(Error::BadLine("new", 1))
    );
    assert_eq!(
        changes(&one, &one, &fields[1..]),
        Err(Error::BadRules("fields"))
    );
    assert_eq!(
        changes(&one, &one, &[Field::Key, number("-1")]),
        Err(Error::BadRules("fields"))
    );
    assert_eq!(changes::<String>(&[], &[], &fields), Ok(Changes::default()));
}

/// Against a plain comparison of two maps.
#[test]
fn changes_as_another_way_finds_them() {
    let mut now = 5_u64;
    let mut dice = |below: u64| {
        now ^= now << 13;
        now ^= now >> 7;
        now ^= now << 17;
        now % below
    };
    let mut list = |count: u64| -> Vec<Vec<String>> {
        let mut keys: Vec<u64> = (0..count).filter(|_| dice(4) > 0).collect();
        for n in (1..keys.len()).rev() {
            keys.swap(n, dice(n as u64 + 1) as usize);
        }
        keys.iter()
            .map(|k| vec![k.to_string(), dice(3).to_string()])
            .collect()
    };
    let (old, new) = (list(3_000), list(3_000));
    let map = |list: &[Vec<String>]| -> BTreeMap<String, String> {
        list.iter().map(|l| (l[0].clone(), l[1].clone())).collect()
    };
    let (before, after) = (map(&old), map(&new));
    let out = changes(&old, &new, &[Field::Key, Field::Text]).unwrap();
    assert_eq!(
        out.went.len(),
        before.keys().filter(|k| !after.contains_key(*k)).count()
    );
    assert_eq!(
        out.came.len(),
        after.keys().filter(|k| !before.contains_key(*k)).count()
    );
    let is_other = |(k, v): &(&String, &String)| after.get(*k).is_some_and(|a| a != *v);
    assert_eq!(out.changed.len(), before.iter().filter(is_other).count());
    assert!(out.changed.iter().all(|c| old[c.old][0] == new[c.new][0]));
}

fn items(list: &[(&str, &str, &str)]) -> Vec<Item> {
    let one = |(key, quantity, price): &(&str, &str, &str)| Item {
        key: (*key).into(),
        quantity: (*quantity).into(),
        price: (*price).into(),
    };
    list.iter().map(one).collect()
}

/// What is found for each key, and how much is too much.
fn judged(
    ordered: &[(&str, &str, &str)],
    came: Option<&[(&str, &str, &str)]>,
    billed: &[(&str, &str, &str)],
    quantity: &str,
    price: &str,
) -> Vec<Judged> {
    let tolerance = Tolerance {
        quantity: quantity.into(),
        price: price.into(),
    };
    let came = came.map(items);
    let out = three_way(
        &items(ordered),
        came.as_deref(),
        &items(billed),
        "EUR",
        &tolerance,
    )
    .unwrap();
    out.into_iter()
        .map(|p| (p.key, p.findings, p.too_much))
        .collect()
}

#[test]
fn ordered_and_come_and_billed() {
    use Finding::*;
    let ordered = [
        ("PO1/10", "10", "2.50"),
        ("PO1/20", "5", "10"),
        ("PO1/30", "100", "0.0125"),
        ("PO1/40", "3", "7"),
        ("PO1/50", "4", "1"),
    ];
    let came = [
        ("po1-10", "6", ""),
        ("PO1/10", "4", ""),
        ("PO1/20", "4", ""),
        ("PO1/30", "104", ""),
        ("PO1/50", "4", ""),
        ("PO1/60", "1", ""),
    ];
    let billed = [
        ("PO1/10", "10", "2.5"),
        ("PO1/20", "5", "10.00"),
        ("PO1/30", "104", "0.0130"),
        ("PO1/50", "4", "0.90"),
        ("X", "2", "9.99"),
    ];
    let found = |f: Finding, by: &str| (f, by.to_owned());
    assert_eq!(
        judged(&ordered, Some(&came), &billed, "", ""),
        [
            ("PO1/10".to_owned(), vec![], 0),
            // One of 10.00 is billed that has not come.
            (
                "PO1/20".to_owned(),
                vec![found(MoreBilled, "1"), found(ToCome, "1")],
                1_000
            ),
            // 104 × 0.0005 are 0.052.
            (
                "PO1/30".to_owned(),
                vec![found(PriceHigher, "0.0005"), found(MoreCame, "4")],
                5
            ),
            ("PO1/40".to_owned(), vec![found(ToCome, "3")], 0),
            ("PO1/50".to_owned(), vec![found(PriceLower, "-0.1")], 0),
            (
                "PO1/60".to_owned(),
                vec![found(NotOrdered, "1"), found(ToBill, "1")],
                0
            ),
            (
                "X".to_owned(),
                vec![found(NotOrdered, "2"), found(MoreBilled, "2")],
                1_998
            ),
        ]
    );
    // 4 % more came and are a price of 4 % more is billed: allowed to the last bit, and no further.
    assert_eq!(
        judged(&ordered[2..3], Some(&came[3..4]), &billed[2..3], "4", "4"),
        [(
            "PO1/30".to_owned(),
            vec![
                found(PriceHigherWithin, "0.0005"),
                found(MoreCameWithin, "4")
            ],
            0
        )]
    );
    assert_eq!(
        judged(
            &ordered[2..3],
            Some(&came[3..4]),
            &billed[2..3],
            "3.99",
            "3.99"
        )[0]
        .1
        .len(),
        2
    );
}

/// What is allowed is allowed once, of what was ordered, and is told.
#[test]
fn a_tolerance_is_not_taken_twice() {
    use Finding::*;
    let run = |came: &str, billed: &str| {
        let line = |quantity| [("A", quantity, "2")];
        let found = judged(&line("100"), Some(&line(came)), &line(billed), "5", "");
        let (_, findings, too_much) = found.into_iter().next().unwrap();
        (findings, too_much)
    };
    let found = |f: Finding, by: &str| (f, by.to_owned());
    // Ten more than ordered, and five more than came: these.
    assert_eq!(
        run("105", "110"),
        (
            vec![found(MoreBilled, "5"), found(MoreCameWithin, "5")],
            1_000
        )
    );
    assert_eq!(
        run("103", "105"),
        (
            vec![found(MoreBilledWithin, "2"), found(MoreCameWithin, "3")],
            0
        )
    );
    // Whoever bills what came bills right, whatever is said of what came.
    assert_eq!(run("120", "120"), (vec![found(MoreCame, "20")], 0));
    assert!(run("98", "100").0.contains(&found(MoreBilledWithin, "2")));
    assert_eq!(run("90", "100").0[0], found(MoreBilled, "10"));
    assert!(MoreBilled.stops() && !MoreBilledWithin.stops() && !MoreCameWithin.stops());
}

/// A dearer price is one, however thousands are written.
#[test]
fn numbers_as_two_systems_write_them() {
    let run = |points, off: &str, old: &str, new: &str| {
        let fields = [
            Field::Key,
            Field::Number {
                points,
                off: off.into(),
            },
        ];
        let line = |text: &str| vec![vec!["A".to_owned(), text.to_owned()]];
        let out = changes(&line(old), &line(new), &fields).unwrap();
        let told = |c: &reconcile::Change| (c.columns[0].by.clone(), c.columns[0].small);
        out.changed.iter().chain(&out.close).map(told).next()
    };
    let by = |text: &str| Some((Some(text.to_owned()), false));
    let comma = (',', ',');
    assert_eq!(run(comma, "", "1.250,00", "1.300,00"), by("50"));
    assert_eq!(run(comma, "", "5.000", "5,00"), by("-4995"));
    assert_eq!(run(comma, "", "-1.250,00", "1 250"), by("2500"));
    assert_eq!(run((',', '.'), "", "1.250,00", "1,250.00"), None);
    assert_eq!(run((',', '.'), "", "1.250", "1.250"), by("-1248.75"));
    assert_eq!(
        run(('.', '.'), "0.05", "1.50", "1.52"),
        Some((Some("0.02".into()), true))
    );
    // One of them is no number, or both are the same word.
    assert_eq!(run(comma, "", "12,50", "12.50"), Some((None, false)));
    assert_eq!(run((',', '.'), "", "on request", "on request"), None);
    let fields = [
        Field::Key,
        Field::Number {
            points: (';', '.'),
            off: String::new(),
        },
    ];
    assert_eq!(
        changes(&lines(&["A|1"]), &lines(&["A|1"]), &fields),
        Err(Error::BadRules("fields"))
    );
}

#[test]
fn services_and_credits_and_missing_prices() {
    use Finding::*;
    // Nobody receives a service: the order counts.
    let found = judged(&[("S", "10", "80")], None, &[("S", "12", "80")], "", "");
    assert_eq!(
        found,
        [("S".to_owned(), vec![(MoreBilled, "2".to_owned())], 16_000)]
    );
    // Two too many are billed and credited again.
    let billed = [("A", "12", "80"), ("A", "-2", "80")];
    let found = judged(
        &[("A", "10", "80")],
        Some(&[("A", "10", "")]),
        &billed,
        "",
        "",
    );
    assert_eq!(found, [("A".to_owned(), vec![], 0)]);
    let found = judged(
        &[("A", "1", "")],
        Some(&[("A", "1", "")]),
        &[("A", "1", "5")],
        "",
        "",
    );
    assert_eq!(
        found,
        [("A".to_owned(), vec![(NoPrice, "0".to_owned())], 0)]
    );
    assert!(NoPrice.stops() && !ToCome.stops());
}

#[test]
fn lines_that_cannot_be() {
    let none = Tolerance::default();
    let run = |ordered: &[(&str, &str, &str)], billed: &[(&str, &str, &str)]| {
        three_way(&items(ordered), None, &items(billed), "EUR", &none).unwrap_err()
    };
    for bad in [
        ("", "1", ""),
        ("A", "", ""),
        ("A", "1.2.3", ""),
        ("A", "1", "x"),
        ("A", "1", "-1"),
    ] {
        assert_eq!(
            run(&[("A", "1", "1"), bad], &[]),
            Error::BadLine("ordered", 1),
            "{bad:?}"
        );
        assert_eq!(run(&[], &[bad]), Error::BadLine("billed", 0), "{bad:?}");
    }
    let huge = "999999999999999";
    assert_eq!(
        run(&[("A", "1", "1")], &[("A", huge, huge)]),
        Error::TooLarge(Limit::Amount)
    );
    assert_eq!(
        three_way(&[], None, &[], "eur", &none),
        Err(Error::BadRules("currency"))
    );
    let bad = Tolerance {
        quantity: "101".into(),
        price: String::new(),
    };
    assert_eq!(
        three_way(&[], None, &[], "EUR", &bad),
        Err(Error::BadRules("quantity"))
    );
    let bad = Tolerance {
        quantity: String::new(),
        price: "x".into(),
    };
    assert_eq!(
        three_way(&[], None, &[], "EUR", &bad),
        Err(Error::BadRules("price"))
    );
}

fn gone(amount: i64, text: &str, party: &str) -> Entry {
    let parties: Vec<&str> = if party.is_empty() {
        vec![]
    } else {
        vec![party]
    };
    entry(-amount, 0, &[], &[text], &parties)
}

#[test]
fn rules_from_what_was_decided() {
    let decided: Vec<(Entry, String)> = [
        (gone(80_000, "rent January", "Haus & Grund GmbH"), "rent"),
        (gone(80_000, "rent February", "HAUS GRUND"), "rent"),
        (gone(81_000, "rent March", "Haus und Grund GmbH"), "rent"),
        (gone(4_500, "CITYPOWER 0815 meter", ""), "energy"),
        (gone(4_700, "Citypower 0816 meter", ""), "energy"),
        (gone(5_100, "by citypower 0817", ""), "energy"),
        (gone(900, "meter for cars", ""), "travel"),
        (gone(100, "Office", "Shop"), "office"),
        (gone(100, "Office", "Shop"), "office"),
        // What comes back from the same is another thing.
        (
            entry(5_000, 0, &[], &["deposit"], &["Haus & Grund GmbH"]),
            "deposits",
        ),
    ]
    .into_iter()
    .map(|(e, to)| (e, to.to_owned()))
    .collect();
    let found = learnt(&decided, &Learn::default()).unwrap();
    let told: Vec<_> = found
        .iter()
        .map(|f| {
            (
                f.rule.to.as_str(),
                f.rule.party.as_str(),
                f.rule.words.clone(),
                &f.agree[..],
                f.amounts,
            )
        })
        .collect();
    assert_eq!(
        told,
        [
            (
                "rent",
                "Haus & Grund GmbH",
                vec![],
                &[0, 1, 2][..],
                (80_000, 81_000)
            ),
            (
                "energy",
                "",
                vec!["CITYPOWER".to_owned()],
                &[3, 4, 5][..],
                (4_500, 5_100)
            ),
        ]
    );
    // Two are enough if the caller says so, and one of four may be against.
    let learn = Learn {
        times: 2,
        percent: 60,
        ..Learn::default()
    };
    let more = learnt(&decided, &learn).unwrap();
    assert_eq!(
        more.iter().map(|f| f.rule.to.as_str()).collect::<Vec<_>>(),
        ["rent", "office", "energy"]
    );

    // Given back in, they find the next ones, and nothing else.
    let rules: Vec<Assign> = found.into_iter().map(|f| f.rule).collect();
    let next = [
        gone(82_000, "April", "Haus & Grund"),
        entry(82_000, 0, &[], &["April"], &["Haus & Grund"]),
        gone(100, "citypowers", "City"),
        gone(100, "Citypower", "Haus und Grund"),
    ];
    let fitting = assigned(&next, &rules, &Rules::default()).unwrap();
    assert_eq!(fitting, [vec![0], vec![], vec![], vec![0, 1]]);
}

#[test]
fn a_rule_as_close_as_one_likes() {
    let rule = Assign {
        to: "fees".into(),
        words: vec!["account fee".into()],
        without: vec!["refund".into()],
        comes: Some(false),
        currency: "EUR".into(),
        from: Some(100),
        until: Some(500),
        ..Assign::default()
    };
    let fits = |entry: Entry| {
        assigned(&[entry], std::slice::from_ref(&rule), &Rules::default()).unwrap()[0].len()
    };
    assert_eq!(fits(gone(100, "Fee for the ACCOUNT", "")), 1);
    assert_eq!(fits(gone(500, "", "Account-Fee")), 1);
    for (amount, text) in [
        (99, "account fee"),
        (501, "account fee"),
        (200, "accounts fee"),
        (200, "account fee refund"),
        (-200, "account fee"),
    ] {
        assert_eq!(fits(gone(amount, text, "")), 0, "{amount} {text}");
    }
    let mut other = gone(200, "account fee", "");
    other.currency = "USD".into();
    assert_eq!(fits(other), 0);
    // Without whom or what it would fit everything.
    let all = Assign {
        to: "x".into(),
        ..Assign::default()
    };
    assert_eq!(
        assigned(&[gone(1, "a", "b")], &[all], &Rules::default()).unwrap(),
        [Vec::<usize>::new()]
    );
}

#[test]
fn rules_that_cannot_be() {
    let bad = |learn: Learn| learnt(&[(gone(1, "", ""), String::new())], &learn).unwrap_err();
    assert_eq!(
        bad(Learn {
            times: 0,
            ..Learn::default()
        }),
        Error::BadRules("times")
    );
    assert_eq!(
        bad(Learn {
            percent: 50,
            ..Learn::default()
        }),
        Error::BadRules("percent")
    );
    assert_eq!(
        bad(Learn {
            percent: 101,
            ..Learn::default()
        }),
        Error::BadRules("percent")
    );
    assert_eq!(
        bad(Learn {
            entries: 0,
            ..Learn::default()
        }),
        Error::TooLarge(Limit::Entries)
    );
    let long = [(gone(1, &"a".repeat(10_001), ""), String::new())];
    let found = learnt(&long, &Learn::default());
    assert_eq!(found, Err(Error::TooLarge(Limit::Letters)));
    let rules = vec![
        Assign {
            words: vec!["a".into()],
            ..Assign::default()
        };
        100
    ];
    let few = Rules {
        steps: 99,
        ..Rules::default()
    };
    assert_eq!(
        assigned(&[gone(1, "", "")], &rules, &few),
        Err(Error::TooLarge(Limit::Steps))
    );
}
