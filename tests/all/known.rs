//! Lists of which it is known what goes together.

use std::collections::{BTreeSet, HashMap};

use reconcile::{Discount, Entry, Fee, Kind, Match, Outcome, Rate, Rules, reconcile};

use crate::entry;

/// The same numbers every time.
struct Dice(u64);

impl Dice {
    fn next(&mut self, below: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % below as u64) as usize
    }

    fn mix<T>(&mut self, list: &mut [T]) {
        for n in (1..list.len()).rev() {
            list.swap(n, self.next(n + 1));
        }
    }
}

/// Invoices and payments, each with the business it is of.
type Of = Vec<(usize, Entry)>;

/// As people and banks write a number.
fn written(dice: &mut Dice, year: usize, number: usize) -> String {
    match dice.next(7) {
        0 => format!("RE-{year}-{number:05}"),
        1 => format!("Rechnung RE {year}/{number:05} vom 3.1.{year}"),
        2 => format!("RE{year}{number:05}"),
        3 => format!("Rg.Nr.: re-{year}-{number:05}, danke"),
        4 => format!("KD 7712 RE-{year}-{number:05} Skonto 2%"),
        5 => format!("payment for RE_{year}_{number:05}."),
        _ => format!(
            "INV RE-{year}-{number:05}/Tel. 030 {}",
            3000 + dice.next(7000)
        ),
    }
}

fn business(dice: &mut Dice, count: usize) -> (Of, Of) {
    let (mut left, mut right) = (Of::new(), Of::new());
    let mut number = 0;
    for n in 0..count {
        let day = dice.next(300) as i32;
        // Amounts that come again and again, too.
        let amount = if dice.next(3) == 0 {
            1990
        } else {
            100 + dice.next(500_000) as i64
        };
        let who = format!("Customer {}", dice.next(40));
        number += 1 + dice.next(3);
        let invoice = |number: usize, amount: i64| {
            entry(
                amount,
                day,
                &[&format!("RE-2026-{number:05}")],
                &[],
                &[&who],
            )
        };
        let paid =
            |amount: i64, late: i32, text: &str| entry(amount, day + late, &[], &[text], &[&who]);
        let late = dice.next(20) as i32;
        match dice.next(12) {
            // Paid at once, or in two, or two with one.
            0..=4 => {
                left.push((n, invoice(number, amount)));
                right.push((n, paid(amount, late, &written(dice, 2026, number))));
            }
            5 | 6 => {
                left.push((n, invoice(number, amount)));
                let first = 1 + dice.next(amount as usize - 1) as i64;
                right.push((n, paid(first, late, &written(dice, 2026, number))));
                right.push((
                    n,
                    paid(amount - first, late + 9, &written(dice, 2026, number)),
                ));
            }
            7 => {
                let other = 100 + dice.next(9000) as i64;
                left.push((n, invoice(number, amount)));
                left.push((n, invoice(number + 1, other)));
                let text = format!("RE-2026-{number:05}, RE-2026-{:05}", number + 1);
                right.push((n, paid(amount + other, late, &text)));
                number += 1;
            }
            // Not paid; paid without a number; too little; a wrong number of nobody; twice.
            8 => left.push((n, invoice(number, amount))),
            9 => {
                left.push((n, invoice(number, amount)));
                right.push((n, paid(amount, late % 5, "many thanks")));
            }
            10 => {
                left.push((n, invoice(number, amount)));
                right.push((n, paid(amount - 1, late, &written(dice, 2026, number))));
            }
            _ => {
                left.push((n, invoice(number, amount)));
                right.push((n, paid(amount, late, &written(dice, 2025, number))));
            }
        }
    }
    dice.mix(&mut left);
    dice.mix(&mut right);
    (left, right)
}

fn only(list: &Of) -> Vec<Entry> {
    list.iter().map(|(_, e)| e.clone()).collect()
}

/// Every entry is in one place, and only one.
fn whole(out: &Outcome, left: usize, right: usize) {
    let places = |of: fn(&Match) -> &Vec<usize>, rest: &[usize]| {
        let mut all: Vec<usize> = out.matched.iter().flat_map(|m| of(m).clone()).collect();
        all.extend(rest);
        // The ways of one doubt may share entries.
        for unsure in &out.unsure {
            all.extend(
                unsure
                    .ways
                    .iter()
                    .flat_map(|w| of(w).clone())
                    .collect::<BTreeSet<_>>(),
            );
        }
        all.sort_unstable();
        all
    };
    // What there is no room to tell all ways of may be missing here.
    if out.unsure.iter().all(|u| !u.more) {
        assert_eq!(
            places(|m| &m.left, &out.left),
            (0..left).collect::<Vec<_>>()
        );
        assert_eq!(
            places(|m| &m.right, &out.right),
            (0..right).collect::<Vec<_>>()
        );
    }
}

#[test]
fn nothing_is_ever_put_together_wrongly() {
    let mut dice = Dice(0x1234_5678_9ABC_DEF1);
    for (round, difference) in [0, 0, 0, 0, 5, 5].into_iter().enumerate() {
        let (left, right) = business(&mut dice, 1500);
        let rules = Rules {
            difference,
            ..Rules::default()
        };
        let out = reconcile(&only(&left), &only(&right), &rules).unwrap();
        whole(&out, left.len(), right.len());
        let mut found = 0;
        for one in &out.matched {
            let of: BTreeSet<usize> = one
                .left
                .iter()
                .map(|n| left[*n].0)
                .chain(one.right.iter().map(|n| right[*n].0))
                .collect();
            assert_eq!(of.len(), 1, "{round}: {one:?}");
            assert!(one.difference.unwrap().abs() <= difference && !one.numbers.is_empty());
            found += 1;
        }
        // All that have their number and add up: eight of twelve.
        let mut sums: HashMap<usize, (i64, bool)> = HashMap::new();
        for (n, e) in &left {
            sums.entry(*n).or_default().0 += e.amount;
        }
        for (n, e) in &right {
            let sum = sums.entry(*n).or_default();
            sum.0 -= e.amount;
            sum.1 = !["RE-2025", "RE 2025", "RE2025", "re-2025", "RE_2025"]
                .iter()
                .any(|y| e.texts[0].contains(y))
                && !e.texts[0].contains("thanks");
        }
        let wanted = sums
            .values()
            .filter(|s| s.1 && s.0.abs() <= difference)
            .count();
        assert_eq!(found, wanted, "{round}");
    }
}

/// What a result says, whatever the order was.
fn said(out: &Outcome, left: &[usize], right: &[usize]) -> Vec<String> {
    let places = |list: &[usize], of: &[usize]| {
        let mut all: Vec<usize> = list.iter().map(|n| of[*n]).collect();
        all.sort_unstable();
        all
    };
    let one = |m: &Match| {
        format!(
            "{:?} {:?} {:?} {:?} {} {:?} {:?} {:?}",
            places(&m.left, left),
            places(&m.right, right),
            m.numbers,
            m.parties,
            m.days,
            m.names,
            m.difference,
            m.why
        )
    };
    let mut all: Vec<String> = out.matched.iter().map(one).collect();
    for unsure in &out.unsure {
        let mut ways: Vec<String> = unsure.ways.iter().map(one).collect();
        ways.sort();
        all.push(format!("{:?} {} {ways:?}", unsure.doubt, unsure.more));
    }
    all.push(format!(
        "{:?} {:?}",
        places(&out.left, left),
        places(&out.right, right)
    ));
    all.sort();
    all
}

#[test]
fn the_order_does_not_matter() {
    let mut dice = Dice(0xFEDC_BA98_7654_3211);
    let (left, right) = business(&mut dice, 600);
    let (left, right) = (only(&left), only(&right));
    let rules = Rules {
        difference: 1,
        ways: 100,
        ..Rules::default()
    };
    let same = |count: usize| (0..count).collect::<Vec<_>>();
    let first = said(
        &reconcile(&left, &right, &rules).unwrap(),
        &same(left.len()),
        &same(right.len()),
    );
    for _ in 0..6 {
        let (mut a, mut b) = (same(left.len()), same(right.len()));
        dice.mix(&mut a);
        dice.mix(&mut b);
        let mixed = |list: &[Entry], order: &[usize]| {
            order.iter().map(|n| list[*n].clone()).collect::<Vec<_>>()
        };
        let out = reconcile(&mixed(&left, &a), &mixed(&right, &b), &rules).unwrap();
        // Entries that say the same cannot be told apart: none here.
        assert_eq!(said(&out, &a, &b), first);
    }
}

/// The sides changed, the same go together.
#[test]
fn the_sides_do_not_matter() {
    let mut dice = Dice(77);
    let (left, right) = business(&mut dice, 600);
    let (left, right) = (only(&left), only(&right));
    let one = reconcile(&left, &right, &Rules::default()).unwrap();
    let two = reconcile(&right, &left, &Rules::default()).unwrap();
    let mut other: Vec<_> = two.matched.into_iter().map(|m| (m.right, m.left)).collect();
    other.sort();
    let mut first: Vec<_> = one.matched.into_iter().map(|m| (m.left, m.right)).collect();
    first.sort();
    assert_eq!(first, other);
}

/// Paid with a discount, less a fee, in part, in another currency, or for somebody else's number; and how many of each.
fn differing(dice: &mut Dice, count: usize) -> (Of, Of, [usize; 5]) {
    let (mut left, mut right, mut kinds) = (Of::new(), Of::new(), [0; 5]);
    for n in 0..count {
        let amount = 5_000 + dice.next(500_000) as i64;
        let (day, late) = (dice.next(300) as i32, dice.next(11) as i32);
        let number = format!("RE-2026-{n:05}");
        let who = format!("Customer {n}");
        let mut asked = entry(amount, day, &[&number], &[], &[&who]);
        let two = (amount * 2 + 50) / 100;
        asked.discounts = vec![Discount {
            until: asked.date + jiff::Span::new().days(10),
            amount: two,
        }];
        let text = written(dice, 2026, n);
        let mut paid = entry(amount, day + late, &[], &[&text], &[&who]);
        let kind = dice.next(5);
        kinds[kind] += 1;
        match kind {
            0 => paid.amount -= two,
            1 => paid.amount -= (amount * 14 + 500) / 1000 + 25,
            // Next to nothing would not be certain.
            2 => paid.amount = amount / 10 + 1 + dice.next(amount as usize / 3) as i64,
            3 => {
                paid.currency = "USD".into();
                paid.amount = amount * (10_700 + dice.next(200) as i64) / 10_000;
            }
            // Its own invoice has another number: the one it names is of the next customer, and larger.
            _ => {
                let mut other = asked.clone();
                other.amount += 1_000 + dice.next(5_000) as i64;
                other.discounts.clear();
                other.parties = vec![format!("Customer {n} b")];
                left.push((count + n, other));
                asked.numbers = vec![format!("RE-2026-9{n:05}")];
            }
        }
        left.push((n, asked));
        right.push((n, paid));
    }
    dice.mix(&mut left);
    dice.mix(&mut right);
    (left, right, kinds)
}

fn all_rules() -> Rules {
    let (eur, usd) = ("EUR".to_owned(), "USD".to_owned());
    Rules {
        fees: vec![Fee {
            currency: eur.clone(),
            fixed: 25,
            percent: "1.4".into(),
        }],
        rates: vec![Rate {
            from: eur,
            to: usd,
            rate: "1.08".into(),
            percent: "1.5".into(),
        }],
        partial: true,
        party: true,
        ..Rules::default()
    }
}

#[test]
fn what_differs_as_usual_is_told_and_never_wrong() {
    let mut dice = Dice(0x0123_4567_89AB_CDEF);
    let (left, right, wanted) = differing(&mut dice, 4000);
    let out = reconcile(&only(&left), &only(&right), &all_rules()).unwrap();
    whole(&out, left.len(), right.len());
    let mut kinds = [0; 5];
    for one in &out.matched {
        assert_eq!((one.left.len(), one.right.len()), (1, 1));
        assert_eq!(left[one.left[0]].0, right[one.right[0]].0, "{one:?}");
        let told: i64 = one.why.iter().map(|(_, by)| by).sum();
        assert_eq!(one.difference, Some(told));
        match one.why.first() {
            Some((Kind::Discount, _)) => kinds[0] += 1,
            Some((Kind::Fee, _)) => kinds[1] += 1,
            Some((Kind::Part, _)) => kinds[2] += 1,
            // Exactly the rate, or near to it.
            Some((Kind::Rate, _)) | None => kinds[3] += 1,
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(kinds[..4], wanted[..4]);
    // Those with the wrong number: both ways are shown, the right one, too.
    let mut shown = 0;
    for unsure in &out.unsure {
        let right_way = |w: &&Match| left[w.left[0]].0 == right[w.right[0]].0;
        shown += unsure.ways.iter().filter(right_way).count();
    }
    assert_eq!((out.unsure.len(), shown), (wanted[4], wanted[4]));
}

#[test]
fn the_order_does_not_matter_for_the_rules_either() {
    let mut dice = Dice(0xFEDC_BA98_7654_0000);
    let (left, right, _) = differing(&mut dice, 400);
    let (left, right) = (only(&left), only(&right));
    let same = |count: usize| (0..count).collect::<Vec<_>>();
    let first = reconcile(&left, &right, &all_rules()).unwrap();
    let first = said(&first, &same(left.len()), &same(right.len()));
    for _ in 0..4 {
        let (mut a, mut b) = (same(left.len()), same(right.len()));
        dice.mix(&mut a);
        dice.mix(&mut b);
        let mixed = |list: &[Entry], order: &[usize]| {
            order.iter().map(|n| list[*n].clone()).collect::<Vec<_>>()
        };
        let out = reconcile(&mixed(&left, &a), &mixed(&right, &b), &all_rules()).unwrap();
        assert_eq!(said(&out, &a, &b), first);
    }
}
