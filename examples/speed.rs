//! How long it takes: `cargo run --release --example speed --features statements`.

use std::time::Instant;

use reconcile::{Entry, Rules, duplicates, reconcile};

fn high() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let line = status
        .lines()
        .find(|l| l.starts_with("VmHWM"))
        .unwrap_or_default();
    line.split_whitespace()
        .nth(1)
        .and_then(|n| n.parse::<u64>().ok())
        .unwrap_or(0)
        / 1024
}

fn main() {
    for count in [1_000_u64, 10_000, 50_000, 200_000] {
        let mut dice = 88_172_645_463_325_252_u64;
        let mut next = |below: u64| {
            dice ^= dice << 13;
            dice ^= dice >> 7;
            dice ^= dice << 17;
            dice % below
        };
        let (mut left, mut right) = (Vec::new(), Vec::new());
        for n in 0..count {
            let entry = |amount: u64, number: Option<String>, text: String, who: u64| Entry {
                amount: amount as i64,
                currency: "EUR".into(),
                date: jiff::civil::date(2026, 1, 1) + jiff::Span::new().days((n % 365) as i64),
                numbers: number.into_iter().collect(),
                texts: vec![text],
                parties: vec![format!("Customer {who}")],
            };
            // A tenth without a number, a tenth in two parts, amounts that come often.
            let (amount, who) = (
                if next(3) == 0 {
                    1990
                } else {
                    2 + next(100_000)
                },
                next(count / 20 + 1),
            );
            left.push(entry(
                amount,
                Some(format!("RE-2026-{n:06}")),
                String::new(),
                who,
            ));
            let text = |kind: u64| {
                if kind == 0 {
                    "many thanks for everything".to_owned()
                } else {
                    format!("Rechnung RE 2026/{n:06} vom 3.1.2026, Kunde 7712, danke")
                }
            };
            match next(10) {
                1 => {
                    right.push(entry(1, None, text(1), who));
                    right.push(entry(amount - 1, None, text(1), who));
                }
                kind => right.push(entry(amount, None, text(kind), who)),
            }
        }
        let start = Instant::now();
        let out = reconcile(
            &left,
            &right,
            &Rules {
                entries: 1_000_000,
                ..Rules::default()
            },
        )
        .unwrap_or_default();
        let took = start.elapsed();
        let start = Instant::now();
        let twice = duplicates(
            &right,
            &Rules {
                entries: 1_000_000,
                ..Rules::default()
            },
        )
        .unwrap_or_default();
        println!(
            "{count}: {took:?}, matched {}, unsure {}, left {}, right {}; duplicates {:?} {}; {} MB",
            out.matched.len(),
            out.unsure.len(),
            out.left.len(),
            out.right.len(),
            start.elapsed(),
            twice.len(),
            high(),
        );
    }
}
