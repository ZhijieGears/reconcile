//! Tables of banks and payment services, each made up as one of them gives them out.

use jiff::civil::date;
use reconcile::{Amount, Days, Error, Limit, Proposal, Statement, columns, table};

fn found(file: &str) -> (Proposal, Statement) {
    let proposal = columns(file.as_bytes(), "EUR").unwrap();
    let read = table(file.as_bytes(), &proposal.columns, 1000);
    let read = read.unwrap_or_else(|e| panic!("{e} {proposal:?}"));
    (proposal, read)
}

fn amounts(statement: &Statement) -> Vec<i64> {
    statement.lines.iter().map(|l| l.amount).collect()
}

const GERMAN: &str = "\u{feff}Umsatzanzeige;Datei erstellt am: 03.12.2026
Konto;Girokonto
Kunde;Muster GmbH

Buchung;Wertstellungsdatum;Auftraggeber/Empfänger;Buchungstext;Verwendungszweck;IBAN;Saldo;Währung;Betrag;Währung
02.12.2026;02.12.2026;\"Meier; Söhne\";Lastschrift;\"RE-2026-0816 \"\"neu\"\"\nzweite Zeile\";DE89370400440532013000;868,95;EUR;-250,05;EUR
01.12.2026;02.12.2026;Muster AG;Gutschrift;RE-2026-0815;DE02120300000000202051;1.119,00;EUR;119,00;EUR
01.12.2026;01.12.2026;Nochmal;Gutschrift;ohne Nummer;DE02500105170137075030;1.000,00;EUR;1,00;EUR
";

#[test]
fn a_table_of_a_german_bank() {
    let (proposal, read) = found(GERMAN);
    // The balances say which column is the amount, and that the oldest line is the last.
    assert!(proposal.proven, "{proposal:?}");
    let c = &proposal.columns;
    assert_eq!(
        (c.separator, c.skip, c.foot, c.point, c.days),
        (';', 3, 0, ',', Days::DayFirst)
    );
    assert_eq!(
        (c.booked, c.valued, &c.amount, c.balance),
        (0, Some(1), &Amount::One(8), Some(6))
    );
    assert_eq!((c.name, c.party, c.currencies), (Some(2), Some(5), Some(7)));
    assert_eq!(amounts(&read), [-25_005, 11_900, 100]);
    assert_eq!(
        (read.opening, read.closing, read.adds_up()),
        (Some(99_900), Some(86_895), Some(true))
    );
    assert_eq!(
        (read.from, read.to),
        (Some(date(2026, 12, 1)), Some(date(2026, 12, 2)))
    );
    let first = &read.lines[0];
    assert_eq!(
        (first.name.as_str(), first.party.as_str()),
        ("Meier; Söhne", "DE89370400440532013000")
    );
    assert!(
        first
            .texts
            .iter()
            .any(|t| t == "RE-2026-0816 \"neu\"\nzweite Zeile"),
        "{first:?}"
    );
    assert_eq!(read.notes[2], "Kunde Muster GmbH");

    // A line less, and the chain breaks.
    let less: String = GERMAN
        .lines()
        .filter(|l| !l.contains("Muster AG"))
        .map(|l| format!("{l}\n"))
        .collect();
    let read = table(less.as_bytes(), c, 100).unwrap();
    assert_eq!((read.adds_up(), read.opening), (Some(false), None));
    // Other columns than described are not read.
    let other = GERMAN.replace(";Saldo;Währung;Betrag", ";Betrag;Währung;Saldo");
    assert_eq!(table(other.as_bytes(), c, 100), Err(Error::OtherHeads(6)));
}

#[test]
fn a_table_with_two_columns_of_money() {
    let file = "Date,Description,Reference,Paid out,Paid in,Balance
12/01/2026,Opening transfer,A1,,\"1,000.00\",\"1,000.00\"
12/02/2026,Car Bank,A2,250.05,,749.95
12/03/2026,Muster,A3,,119.00,868.95
";
    let (proposal, read) = found(file);
    assert_eq!(proposal.columns.amount, Amount::Two { into: 4, out: 3 });
    assert_eq!(amounts(&read), [100_000, -25_005, 11_900]);
    assert_eq!(
        (proposal.proven, read.adds_up(), read.opening),
        (true, Some(true), Some(0))
    );
    assert_eq!(
        (
            read.lines[1].numbers[0].as_str(),
            read.lines[1].texts[0].as_str()
        ),
        ("A2", "Car Bank")
    );
    // The twelfth month or the first, second, third day of ...: it says so.
    assert_eq!(proposal.unsure, ["days"]);
    let sure = columns(file.replace("12/03", "12/13").as_bytes(), "EUR").unwrap();
    assert_eq!(
        (sure.columns.days, sure.unsure.len()),
        (Days::MonthFirst, 0)
    );
}

#[test]
fn a_table_with_a_mark_for_the_way() {
    let file =
        "Datum;Naam / Omschrijving;Rekening;Tegenrekening;Code;Af Bij;Bedrag (EUR);Mededelingen
20261201;Muster BV;NL91ABNA0417164300;NL02RABO0123456789;OV;Bij;119,00;RE-2026-0815
20261202;Garage;NL91ABNA0417164300;NL44RABO0123456789;IC;Af;250,05;RE-2026-0816
";
    let (proposal, read) = found(file);
    let marked = Amount::Marked {
        amount: 6,
        mark: 5,
        into: "Bij".into(),
        out: "Af".into(),
    };
    assert_eq!(proposal.columns.amount, marked);
    assert_eq!(amounts(&read), [11_900, -25_005]);
    assert_eq!((proposal.proven, read.adds_up()), (false, None));
    // Its own account is always the same, and that of the others is not.
    assert_eq!(
        (proposal.columns.party, &proposal.rest[..]),
        (Some(3), &[2][..])
    );
    let bad = file.replace(";Af;", ";Aff;");
    assert!(matches!(
        table(bad.as_bytes(), &proposal.columns, 9),
        Err(Error::Damaged(_))
    ));
}

#[test]
fn a_table_without_heads_and_with_a_total() {
    let file = "01/12/2026\tMUSTER SARL FACTURE RE-2026-0815\t1 119,00 €\n13/12/2026\tFRAIS BANCAIRES\t-5,50 €\nTotal\t\t1 113,50 €\n";
    let (proposal, read) = found(file);
    assert_eq!(
        (
            proposal.columns.separator,
            proposal.columns.foot,
            proposal.columns.heads.len()
        ),
        ('\t', 1, 0)
    );
    assert_eq!(amounts(&read), [111_900, -550]);
    assert_eq!(
        (read.lines[0].texts.len(), &read.notes[..]),
        (1, &["Total 1 113,50 €".to_owned()][..])
    );
}

#[test]
fn what_goes_out_above_nought_is_seen_by_the_balances() {
    let file = "Date,Merchant,Amount,Balance\n2026-12-01,A,10.00,110.00\n2026-12-02,B,25.00,85.00\n2026-12-03,C,-5.00,90.00\n2026-12-04,D,1.00,89.00\n";
    // Of the first line it is not known what was before.
    let (proposal, read) = found(file);
    assert_eq!(
        (proposal.columns.amount, proposal.proven),
        (Amount::Turned(2), true)
    );
    assert_eq!(
        (amounts(&read), read.opening),
        (vec![-1_000, -2_500, 500, -100], Some(12_000))
    );
    // Without the balances somebody has to say it.
    let bare = "Date,Merchant,Amount\n2026-12-01,A,10.00\n2026-12-02,B,25.00\n";
    let (proposal, _) = found(bare);
    assert_eq!(
        (proposal.proven, &proposal.unsure[..]),
        (false, &["amount"][..])
    );
}

#[test]
fn a_proof_needs_more_than_the_same_amount_again_and_again() {
    // Three times 10.00: whether it went in, and the oldest is first, or out, and it is last.
    let file = "Date,Name,Amount,Balance\n2026-12-01,A,10.00,110.00\n2026-12-01,B,10.00,120.00\n2026-12-01,C,10.00,130.00\n";
    let proposal = columns(file.as_bytes(), "EUR").unwrap();
    assert_eq!(
        (proposal.proven, &proposal.unsure[..]),
        (false, &["amount"][..])
    );
}

#[test]
fn amounts_as_people_write_them() {
    let mut description = columns(b"Date;Text;Amount\n2026-12-31;some text;-1,50\n", "EUR")
        .unwrap()
        .columns;
    let mut read = |text: &str, point: char, currency: &str| {
        description.point = point;
        description.currency = currency.to_owned();
        let file = format!("Date;Text;Amount\n2026-12-31;some text;\"{text}\"\n");
        table(file.as_bytes(), &description, 9)
            .ok()
            .map(|s| s.lines[0].amount)
    };
    for (text, point, currency, is) in [
        ("1.234,56", ',', "EUR", Some(123_456)),
        ("1 234,56", ',', "EUR", Some(123_456)),
        ("1\u{202f}234\u{a0}567,8 €", ',', "EUR", Some(123_456_780)),
        ("CHF 1'234.50", '.', "CHF", Some(123_450)),
        ("12,34,567.00", '.', "INR", Some(123_456_700)),
        ("(12.00)", '.', "USD", Some(-1_200)),
        ("$-12.00", '.', "USD", Some(-1_200)),
        ("-$1,012.00", '.', "USD", Some(-101_200)),
        ("12,00-", ',', "EUR", Some(-1_200)),
        ("12,00 EUR-", ',', "EUR", Some(-1_200)),
        ("\u{2212}12,00", ',', "EUR", Some(-1_200)),
        ("+7", ',', "EUR", Some(700)),
        (",5", ',', "EUR", Some(50)),
        ("1.500", ',', "JPY", Some(1_500)),
        // None, or it could be something else.
        ("1.234", '.', "EUR", None),
        ("1.23,45", ',', "EUR", None),
        ("12.00", ',', "EUR", None),
        ("1.2345,00", ',', "EUR", None),
        ("--1", '.', "EUR", None),
        ("-(1)", '.', "EUR", None),
        ("1,2,3", ',', "EUR", None),
        ("", '.', "EUR", None),
        ("-", '.', "EUR", None),
        ("1e5", '.', "EUR", None),
        ("0,005", ',', "EUR", None),
    ] {
        assert_eq!(read(text, point, currency), is, "{text}");
    }
}

#[test]
fn tables_that_are_none() {
    for file in [
        "",
        "a",
        "a;b\nc;d\n",
        "2026-12-01\n2026-12-02\n",
        "\"a;b\n2026-12-01;1,00\n",
    ] {
        assert_eq!(
            columns(file.as_bytes(), "EUR"),
            Err(Error::UnknownFormat),
            "{file}"
        );
    }
    assert_eq!(columns(b"", "euro"), Err(Error::BadRules("currency")));
    let good = columns(GERMAN.as_bytes(), "EUR").unwrap().columns;
    assert_eq!(
        table(GERMAN.as_bytes(), &good, 2),
        Err(Error::TooLarge(Limit::Entries))
    );
    for (from, to) in [
        ("02.12.2026;02", "32.12.2026;02"),
        ("-250,05", "-250.05"),
        ("-250,05", ""),
        ("868,95", "x"),
        (";-250,05;EUR", ";-250,05;eur"),
    ] {
        let bad = GERMAN.replacen(from, to, 1);
        let read = table(bad.as_bytes(), &good, 99);
        if to == ";-250,05;eur" {
            // Not the column that is used.
            assert!(read.is_ok());
        } else {
            assert!(
                matches!(read, Err(Error::Damaged(at)) if bad[at..].starts_with(['0', '3'])),
                "{to} {read:?}"
            );
        }
    }
    let cut = &GERMAN[..GERMAN.find("zweite").unwrap()];
    assert!(matches!(
        table(cut.as_bytes(), &good, 99),
        Err(Error::Damaged(_))
    ));
    let mut bad = good.clone();
    bad.point = 'x';
    assert_eq!(table(b"", &bad, 9), Err(Error::BadRules("columns")));
    bad = good.clone();
    bad.booked = 99;
    assert_eq!(
        table(GERMAN.as_bytes(), &bad, 99),
        Err(Error::Damaged(GERMAN.find("02.12.2026").unwrap()))
    );
    bad = good;
    bad.currency = "Euro".into();
    assert_eq!(table(b"", &bad, 9), Err(Error::BadRules("currency")));
}

#[test]
fn spoilt_tables_end_nothing() {
    let good = columns(GERMAN.as_bytes(), "EUR").unwrap().columns;
    let mut now = 815_u64;
    let mut dice = |below: usize| {
        now ^= now << 13;
        now ^= now >> 7;
        now ^= now << 17;
        (now % below as u64) as usize
    };
    for _ in 0..4000 {
        let mut file = GERMAN.as_bytes().to_vec();
        for _ in 0..=dice(5) {
            let at = dice(file.len());
            file[at] = if dice(2) == 0 {
                dice(256) as u8
            } else {
                b";,\"\n.-0 "[dice(8)]
            };
        }
        file.truncate(1 + dice(file.len() * 2));
        let _ = table(&file, &good, 100);
        if let Ok(found) = columns(&file, "EUR") {
            let _ = table(&file, &found.columns, 100);
        }
    }
    // As wide as can be, and with nothing but numbers.
    let wide = format!("{}\n", "2026-12-01,1.00,".repeat(100_000)).repeat(3);
    assert_eq!(columns(wide.as_bytes(), "EUR"), Err(Error::UnknownFormat));
    let numbers = format!("2026-12-01,{}\n", "1.00,".repeat(280)).repeat(3_000);
    assert!(columns(numbers.as_bytes(), "EUR").is_ok());
}

#[test]
fn days_as_they_are_written() {
    let read = |days: [&str; 3]| {
        let file = days.map(|d| format!("{d};some text;1,00\n")).concat();
        let found = columns(file.as_bytes(), "EUR").ok()?;
        let read = table(file.as_bytes(), &found.columns, 9).ok()?;
        let days = found.unsure.contains(&"days");
        Some((read.lines[0].booked?, found.columns.days, days))
    };
    let is = |year, month, day, way, unsure| Some((date(year, month, day), way, unsure));
    use Days::*;
    // Nobody writes the month first with points; with two digits the year can stand in front.
    assert_eq!(
        read(["02.12.2026", "03.12.2026", "03.12.2026"]),
        is(2026, 12, 2, DayFirst, false)
    );
    assert_eq!(
        read(["02/12/2026", "03/12/2026", "03/12/2026"]),
        is(2026, 12, 2, DayFirst, true)
    );
    assert_eq!(
        read(["22.02.18", "23.02.18", "24.02.18"]),
        is(2018, 2, 22, DayFirst, true)
    );
    assert_eq!(
        read(["22.02.95", "31.01.95", "24.02.95"]),
        is(1995, 2, 22, DayFirst, false)
    );
    assert_eq!(
        read(["12/31/26", "12/30/26", "12/30/26"]),
        is(2026, 12, 31, MonthFirst, false)
    );
    assert_eq!(
        read(["20121110", "20121111", "20121112"]),
        is(2012, 11, 10, YearFirst, false)
    );
    // The name of the month leaves nothing open.
    for day in [
        "31 Dec 2026",
        "31-DEC-26",
        "December 31, 2026",
        "2026 Dec 31",
        "31 Dec 2026 10:15",
    ] {
        assert_eq!(read([day; 3]), is(2026, 12, 31, DayFirst, false), "{day}");
    }
    for day in [
        "31 Dez 2026",
        "31 De 2026",
        "32 Dec 2026",
        "31 Dec",
        "31 Dec 2026 in all",
        "0031 Dec 2026",
        "31.12.1066",
    ] {
        assert_eq!(read([day; 3]), None, "{day}");
    }
}

#[test]
fn a_text_over_several_rows() {
    let file =
        "Account 4711\n\nTransaction date,Value date,Description,Withdrawals (SGD),Deposits (SGD)
18/12/2026,19/12/2026,DEBIT PURCHASE,6.66,
,,15/12/26 CAR BANK
,,FOR: 6.66 SGD
17/12/2026,17/12/2026,TRANSFER,,20.00
,,RE-2026-0815
Total,,,6.66,20.00
";
    let (proposal, read) = found(file);
    assert_eq!(
        (amounts(&read), read.currency.as_str()),
        (vec![-666, 2_000], "SGD")
    );
    assert_eq!(
        read.lines[0].texts,
        ["DEBIT PURCHASE", "15/12/26 CAR BANK", "FOR: 6.66 SGD"]
    );
    assert_eq!(read.lines[1].texts, ["TRANSFER", "RE-2026-0815"]);
    assert_eq!(
        (
            proposal.columns.foot,
            proposal.unsure.len(),
            read.notes.len()
        ),
        (1, 0, 2)
    );
    // Next time without a total: the last line is not taken for one.
    let next = file
        .replace("Total,,,6.66,20.00\n", "")
        .replace(",,RE-2026-0815\n", "");
    let at = next.find("17/12").unwrap();
    assert_eq!(
        table(next.as_bytes(), &proposal.columns, 9),
        Err(Error::Damaged(at))
    );
    // What is no line is not left out, but told.
    let odd = file.replace("\n17/12", "\nPending,\n17/12");
    let proposal = columns(odd.as_bytes(), "EUR").unwrap();
    assert_eq!(proposal.unsure, ["rows"]);
    let at = odd.find("Pending").unwrap();
    assert_eq!(
        table(odd.as_bytes(), &proposal.columns, 9),
        Err(Error::Damaged(at))
    );
}

#[test]
fn whose_name_and_account_it_is() {
    let file = "IBAN/BBAN;Naam;Datum;Bedrag;Tegenrekening IBAN/BBAN;Naam tegenpartij;Naam uiteindelijke partij;Omschrijving
NL77RABO0311467415;Eigenaar;31-12-2026;1,00;DE89370400440532013000;Muster GmbH;;RE-2026-0815
NL91ABNA0417164300;Eigenaar;31-12-2026;2,00;DE02120300000000202051;Meier;;RE-2026-0816
";
    let (proposal, _) = found(file);
    assert_eq!(
        (proposal.columns.party, proposal.columns.name),
        (Some(4), Some(5))
    );
    assert_eq!(
        (&proposal.unsure[..], &proposal.rest[..]),
        (&["amount"][..], &[0, 1][..])
    );
    // From one account to another: which of them is ours the table does not say.
    let file = "Data;Rachunek zrodlowy;Rachunek docelowy;Kwota;Opis
31.12.2026;DE89370400440532013000;NL77RABO0311467415;-1,00;RE-2026-0815
30.12.2026;NL77RABO0311467415;DE02120300000000202051;2,00;RE-2026-0816
";
    let (proposal, _) = found(file);
    assert_eq!(
        (
            proposal.columns.party,
            &proposal.unsure[..],
            &proposal.rest[..]
        ),
        (None, &["party"][..], &[1, 2][..])
    );
}

#[test]
fn which_currency_the_amount_is_in() {
    // Another column says what it was abroad: that is not what was paid.
    let file = "Datum,Empfänger,Verwendungszweck,Betrag (EUR),Betrag (Fremdwährung),Fremdwährung
2026-12-01,Shop,,-59.99,-65.00,USD
2026-12-02,Muster GmbH,,10.00,,
";
    let (proposal, read) = found(file);
    assert_eq!(
        (&proposal.columns.amount, proposal.columns.currencies),
        (&Amount::One(3), None)
    );
    assert_eq!(
        (amounts(&read), read.lines[0].currency.as_str()),
        (vec![-5_999, 1_000], "EUR")
    );
    // Nothing is in it this time, but the head says what will be.
    assert_eq!(proposal.columns.texts, [2]);
    let (proposal, read) = found(
        "Date;Text;Credit in CHF;Debit in CHF;Balance in CHF\n31.12.2026;account;;-5;7881.98\n",
    );
    assert_eq!(
        (read.currency.as_str(), amounts(&read), proposal.proven),
        ("CHF", vec![-500], false)
    );
    assert_eq!(proposal.columns.amount, Amount::Two { into: 2, out: 3 });
    // Three places, or thousands.
    let file = b"Date;Text;Amount\n2026-12-31;some text;-1.234\n";
    assert_eq!(columns(file, "KWD").unwrap().unsure, ["point"]);
    assert_eq!(columns(file, "EUR").unwrap().unsure, [""; 0]);
    // One balance alone proves nothing.
    assert_eq!(
        (read.opening, read.closing, read.adds_up()),
        (None, Some(788_198), None)
    );
}

#[test]
fn two_columns_of_which_one_is_empty_or_nobody_says_which() {
    // Only money that went out: it is not taken for money that came in.
    let (proposal, read) =
        found("Date;Details;Withdrawals;Deposits\n31/12/2026;SHOP;6.66;\n31/12/2026;BANK;1.00;\n");
    assert_eq!(
        (&proposal.columns.amount, &proposal.unsure[..]),
        (&Amount::Two { into: 3, out: 2 }, &[][..])
    );
    assert_eq!(amounts(&read), [-666, -100]);
    // Without heads both ways can be.
    let (proposal, read) = found("31.12.2026;SHOP;;6,66\n31.12.2026;SALARY;1000,00;\n");
    assert_eq!(
        (amounts(&read), &proposal.unsure[..]),
        (vec![-666, 100_000], &["amount"][..])
    );
}
