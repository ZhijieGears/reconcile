//! How long it takes: `cargo run --release --example speed --features statements`.

use std::time::Instant;

use reconcile::{
    Entry, Field, Item, Learn, Rules, Tolerance, assigned, changes, columns, duplicates, learnt,
    reconcile, statements, table, three_way,
};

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

/// Says how long it took, and something of what came out.
fn timed<T>(what: &str, run: impl FnOnce() -> T, say: impl FnOnce(&T) -> usize) -> T {
    let start = Instant::now();
    let out = run();
    println!("{what}: {:?}, {}", start.elapsed(), say(&out));
    out
}

/// Files with 100,000 lines each.
fn files() {
    const LINES: u32 = 100_000;
    let cents = |n: u32| (n % 90_000 + 1, n % 100);
    let day = |n: u32| n % 28 + 1;
    let mut ofx = "<OFX><CREDITCARDMSGSRSV1><CCSTMTTRNRS><CCSTMTRS><CURDEF>USD<CCACCTFROM><ACCTID>4711</CCACCTFROM><BANKTRANLIST>\n".to_owned();
    let mut mt = ":20:X\n:25:DE89370400440532013000\n:28C:1/1\n:60F:C260101EUR0,\n".to_owned();
    let mut bai =
        "01,1,2,260201,0200,1,,,2/\n02,1,2,1,260201,,USD,2/\n03,4711,USD,010,0,,/\n".to_owned();
    let mut csv = "Date,Description,Amount,Balance\n".to_owned();
    let mut camt = "<?xml version=\"1.0\"?><Document><BkToCstmrStmt><Stmt><Acct><Id><IBAN>DE89370400440532013000</IBAN></Id><Ccy>EUR</Ccy></Acct>".to_owned();
    let mut sum = 0_u64;
    for n in 0..LINES {
        let ((whole, part), day) = (cents(n), day(n));
        sum += u64::from(whole) * 100 + u64::from(part);
        let (all, rest) = (sum / 100, sum % 100);
        ofx += &format!(
            "<STMTTRN><TRNTYPE>CREDIT<DTPOSTED>202601{day:02}<TRNAMT>{whole}.{part:02}<FITID>F{n}<NAME>Customer {n}<MEMO>RE-2026-{n:06} thanks</STMTTRN>\n"
        );
        mt += &format!(
            ":61:2601{day:02}C{whole},{part:02}NTRFNONREF\n:86:166?00CREDIT?20SVWZ+RE-2026-{n:06} thanks?32Customer {n}\n"
        );
        bai += &format!("16,165,{whole}{part:02},Z,B{n},C{n},RE-2026-{n:06} thanks\n");
        csv += &format!(
            "2026-01-{day:02},\"RE-2026-{n:06}, thanks\",{whole}.{part:02},{all}.{rest:02}\n"
        );
        camt += &format!(
            "<Ntry><Amt Ccy=\"EUR\">{whole}.{part:02}</Amt><CdtDbtInd>CRDT</CdtDbtInd><Sts>BOOK</Sts><BookgDt><Dt>2026-01-{day:02}</Dt></BookgDt><NtryDtls><TxDtls><Refs><EndToEndId>E{n}</EndToEndId></Refs><RltdPties><Dbtr><Nm>Customer {n}</Nm></Dbtr></RltdPties><RmtInf><Ustrd>RE-2026-{n:06} thanks</Ustrd></RmtInf></TxDtls></NtryDtls></Ntry>\n"
        );
    }
    ofx += "</BANKTRANLIST></CCSTMTRS></CCSTMTTRNRS></CREDITCARDMSGSRSV1></OFX>";
    mt += &format!(":62F:C260201EUR{},{:02}\n-\n", sum / 100, sum % 100);
    bai += &format!(
        "49,{sum},{}/\n98,{sum},1,{}/\n99,{sum},1,{}/\n",
        LINES + 2,
        LINES + 4,
        LINES + 6
    );
    camt += "</Stmt></BkToCstmrStmt></Document>";
    for (what, file) in [("ofx", ofx), ("mt940", mt), ("bai2", bai), ("camt", camt)] {
        let what = format!("{what}, {} MB", file.len() / 1_000_000);
        let read = || statements(file.as_bytes(), 1_000_000);
        let _ = timed(&what, read, |all| {
            all.as_ref()
                .map_or(0, |a| a.iter().map(|s| s.lines.len()).sum())
        });
    }
    let found = timed(
        "columns",
        || columns(csv.as_bytes(), "EUR"),
        |f| f.is_ok().into(),
    );
    if let Ok(found) = found {
        let read = || table(csv.as_bytes(), &found.columns, 1_000_000);
        let _ = timed("table", read, |one| {
            one.as_ref().map_or(0, |s| s.lines.len())
        });
    }
}

fn others() {
    const LINES: usize = 200_000;
    let list = |new: usize| -> Vec<Vec<String>> {
        let line = |n: usize| {
            vec![
                format!("A{n}"),
                format!("Article {n}"),
                format!("{}.50", n % 97 + usize::from(n % 10 < new)),
            ]
        };
        (new * 1000..LINES).map(line).collect()
    };
    let (old, new) = (list(0), list(1));
    let fields = [
        Field::Key,
        Field::Text,
        Field::Number {
            points: ('.', '.'),
            off: String::new(),
        },
    ];
    let _ = timed(
        "changes",
        || changes(&old, &new, &fields),
        |c| c.as_ref().map_or(0, |c| c.changed.len()),
    );

    let items = |price: &str| -> Vec<Item> {
        (0..LINES)
            .map(|n| Item {
                key: format!("PO{}/{}", n / 10, n % 10),
                quantity: format!("{}", n % 50 + 1),
                price: price.into(),
            })
            .collect()
    };
    let (ordered, came, billed) = (items("2.50"), items(""), items("2.60"));
    let run = || three_way(&ordered, Some(&came), &billed, "EUR", &Tolerance::default());
    let _ = timed("three_way", run, |all| all.as_ref().map_or(0, Vec::len));

    let decided: Vec<(Entry, String)> = (0..LINES)
        .map(|n| {
            let entry = Entry {
                amount: -100,
                currency: "EUR".into(),
                texts: vec![format!("invoice {n} thanks for everything")],
                parties: vec![format!("Supplier {}", n % 5_000)],
                ..Entry::default()
            };
            (entry, format!("{}", n % 5_000 % 40))
        })
        .collect();
    let found = timed(
        "learnt",
        || learnt(&decided, &Learn::default()),
        |f| f.as_ref().map_or(0, Vec::len),
    );
    let rules: Vec<_> = found
        .unwrap_or_default()
        .into_iter()
        .map(|f| f.rule)
        .collect();
    let entries: Vec<Entry> = decided.into_iter().map(|(e, _)| e).collect();
    let _ = timed(
        "assigned",
        || assigned(&entries, &rules, &Rules::default()),
        |a| a.as_ref().map_or(0, Vec::len),
    );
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
                ..Entry::default()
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
    // Behind it, for the memory is the most there ever was.
    files();
    others();
}
