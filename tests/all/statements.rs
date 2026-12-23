use jiff::civil::date;
use reconcile::{Error, Limit, Line, Statement, statements};

fn read(file: &str) -> Vec<Statement> {
    statements(file.as_bytes(), 1000).unwrap()
}

const CAMT: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!-- made up -->
<Document xmlns="urn:iso:std:iso:20022:tech:xsd:camt.053.001.08">
<BkToCstmrStmt><GrpHdr><MsgId>M1</MsgId><CreDtTm>2026-01-05T18:00:00</CreDtTm></GrpHdr>
<Stmt><Id>ST-1</Id><ElctrncSeqNb>4</ElctrncSeqNb>
 <Acct><Id><IBAN>DE89370400440532013000</IBAN></Id><Ccy>EUR</Ccy><Ownr><Nm>We</Nm></Ownr></Acct>
 <Bal><Tp><CdOrPrtry><Cd>OPBD</Cd></CdOrPrtry></Tp><Amt Ccy="EUR">100.00</Amt><CdtDbtInd>DBIT</CdtDbtInd><Dt><Dt>2026-01-05</Dt></Dt></Bal>
 <Bal><Tp><CdOrPrtry><Cd>CLBD</Cd></CdOrPrtry></Tp><Amt Ccy="EUR">368.49</Amt><CdtDbtInd>CRDT</CdtDbtInd><Dt><Dt>2026-01-05</Dt></Dt></Bal>
 <Ntry><NtryRef>1</NtryRef><Amt Ccy="EUR">119.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><Sts><Cd>BOOK</Cd></Sts>
  <BookgDt><Dt>2026-01-05</Dt></BookgDt><ValDt><DtTm>2026-01-06T00:00:00+01:00</DtTm></ValDt><AcctSvcrRef>B-77</AcctSvcrRef>
  <BkTxCd><Domn><Cd>PMNT</Cd><Fmly><Cd>RCDT</Cd><SubFmlyCd>ESCT</SubFmlyCd></Fmly></Domn></BkTxCd>
  <NtryDtls><TxDtls><Refs><EndToEndId>NOTPROVIDED</EndToEndId><TxId>TX9</TxId></Refs>
   <RltdPties><Dbtr><Pty><Nm>M&#252;ller &amp; Sohn</Nm></Pty></Dbtr><DbtrAcct><Id><IBAN>FR7630006000011234567890189</IBAN></Id></DbtrAcct>
    <Cdtr><Pty><Nm>We</Nm></Pty></Cdtr></RltdPties>
   <RmtInf><Ustrd>Rechnung RE-2026-0815</Ustrd><Ustrd>vielen Dank</Ustrd>
    <Strd><RfrdDocInf><Nb>RE-2026-0815</Nb></RfrdDocInf><CdtrRefInf><Ref>RF18539007547034</Ref></CdtrRefInf></Strd></RmtInf>
  </TxDtls></NtryDtls></Ntry>
 <Ntry><Amt Ccy="EUR">350.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><Sts>BOOK</Sts><BookgDt><Dt>2026-01-05</Dt></BookgDt>
  <NtryDtls><Btch><NbOfTxs>2</NbOfTxs></Btch>
   <TxDtls><Refs><EndToEndId>E1</EndToEndId></Refs><Amt Ccy="EUR">150.00</Amt><RltdPties><Dbtr><Nm>One</Nm></Dbtr></RltdPties></TxDtls>
   <TxDtls><Refs><EndToEndId>E2</EndToEndId></Refs><AmtDtls><TxAmt><Amt Ccy="EUR">200.00</Amt></TxAmt></AmtDtls></TxDtls>
  </NtryDtls></Ntry>
 <Ntry><Amt Ccy="EUR">0.51</Amt><CdtDbtInd>DBIT</CdtDbtInd><RvslInd>true</RvslInd><Sts>BOOK</Sts><BookgDt><Dt>2026-01-05</Dt></BookgDt>
  <NtryDtls><TxDtls><RltdPties><Dbtr><Nm>Back To</Nm></Dbtr></RltdPties></TxDtls></NtryDtls><AddtlNtryInf><![CDATA[returned <1>]]></AddtlNtryInf></Ntry>
 <Ntry><Amt Ccy="EUR">9.99</Amt><CdtDbtInd>DBIT</CdtDbtInd><Sts><Cd>PDNG</Cd></Sts></Ntry>
</Stmt></BkToCstmrStmt></Document>"#;

#[test]
fn camt_is_read() {
    let all = read(CAMT);
    let [statement] = all.as_slice() else {
        panic!("{all:?}")
    };
    assert_eq!(
        (
            statement.account.as_str(),
            statement.currency.as_str(),
            statement.number.as_str()
        ),
        ("DE89370400440532013000", "EUR", "4")
    );
    assert_eq!(
        (statement.opening, statement.closing, statement.adds_up()),
        (Some(-10000), Some(36849), Some(true))
    );
    let [one, batch, back, pending] = statement.lines.as_slice() else {
        panic!()
    };
    let wanted = Line {
        amount: 11900,
        currency: "EUR".into(),
        booked: Some(date(2026, 1, 5)),
        valued: Some(date(2026, 1, 6)),
        numbers: ["TX9", "RF18539007547034", "RE-2026-0815", "1", "B-77"]
            .map(String::from)
            .to_vec(),
        texts: vec!["Rechnung RE-2026-0815 vielen Dank".into()],
        name: "Müller & Sohn".into(),
        party: "FR7630006000011234567890189".into(),
        sort: "PMNT/RCDT/ESCT".into(),
        ..Line::default()
    };
    assert_eq!(one, &wanted);
    assert_eq!(
        batch
            .parts
            .iter()
            .map(|p| (p.amount, p.numbers[0].as_str(), p.name.as_str()))
            .collect::<Vec<_>>(),
        [(15000, "E1", "One"), (20000, "E2", "")]
    );
    assert_eq!(
        (
            back.amount,
            back.reversal,
            back.name.as_str(),
            back.texts[0].as_str()
        ),
        (-51, true, "Back To", "returned <1>")
    );
    assert!(pending.pending && pending.amount == -999);
    assert_eq!(statement.payments().len(), 5);
    let entry = statement.payments()[1].entry(date(2026, 2, 2));
    assert_eq!(
        (entry.amount, entry.date, entry.parties),
        (15000, date(2026, 1, 5), vec!["One".to_owned()])
    );
    assert_eq!(pending.entry(date(2026, 2, 2)).date, date(2026, 2, 2));
}

#[test]
fn all_sorts_and_versions_of_camt_are_read() {
    for (sort, root, inner) in [
        ("052", "BkToCstmrAcctRpt", "Rpt"),
        ("054", "BkToCstmrDbtCdtNtfctn", "Ntfctn"),
    ] {
        let file = CAMT
            .replace("camt.053.001.08", &format!("camt.{sort}.001.02"))
            .replace("BkToCstmrStmt", root)
            .replace("<Stmt>", &format!("<{inner}>"))
            .replace("</Stmt>", &format!("</{inner}>"));
        assert_eq!(read(&file), read(CAMT));
    }
    // With a name in front of every element, and Latin letters of one byte.
    let file = CAMT
        .replace("</", "</c:")
        .replace("<Bk", "<c:Bk")
        .replace("&#252;", "ü")
        .replace("UTF-8", "ISO-8859-1");
    let file = file.split('<').collect::<Vec<_>>().join("<");
    let bytes: Vec<u8> = file
        .replace("</c:", "</")
        .replace("<c:", "<")
        .chars()
        .map(|c| c as u8)
        .collect();
    assert_eq!(statements(&bytes, 100).unwrap(), read(CAMT));
    // An account without lines, and two of them.
    let empty = "<Document><BkToCstmrStmt><Stmt><Id>7</Id><Acct><Id><Othr><Id>12345</Id></Othr></Id></Acct></Stmt><Stmt/><Stmt></Stmt></BkToCstmrStmt></Document>";
    let all = read(empty);
    assert_eq!(
        (
            all.len(),
            all[0].account.as_str(),
            all[0].number.as_str(),
            all[0].adds_up()
        ),
        (2, "12345", "7", None)
    );
}

const MT940: &str = "{1:F01BANKDEFFAXXX0000000000}{2:I940BANKDEFFXXXXN}{4:\r
:20:STARTUMS\r
:25:37040044/0532013000\r
:28C:00012/001\r
:60F:C251231EUR1000,00\r
:61:2601020102CR119,00NTRFNONREF//B4711\r
/OCMT/EUR119,00/\r
:86:166?00SEPA-UEBERWEISUNG?100599?20EREF+E2E-0815?21KREF+NONREF?22SVWZ+Rechnung Nr RE-2026-08?2315 vielen Dank?30COBADEFFXXX?31DE89370400440532013000?32MUSTER GMBH UND CO KG AUS ?33BERLIN\r
:61:2601021231D50,5NMSCREF9\r
:86:Card payment 4711 at the shop with a very long name that goes on i\r
n the next line\r
:62M:C260102EUR1068,50\r
-}\r
{1:F01BANKDEFFAXXX0000000000}{4:\r
:20:STARTUMS\r
:25:37040044/0532013000\r
:28C:00012/002\r
:60M:C260102EUR1068,50\r
:61:260102RC19,NRTIX1\r
:86:/TRTP/SEPA RETURN/IBAN/NL91ABNA0417164300/BIC/ABNANL2A/NAME/A. de Vries/REMI/USTD//Factuur 2026/11/EREF/KLANT-1\r
:62F:C260102EUR1049,50\r
:86:have a nice day\r
-}\r
";

#[test]
fn mt940_is_read() {
    let all = read(MT940);
    let [statement] = all.as_slice() else {
        panic!("{all:?}")
    };
    assert_eq!(
        (
            statement.account.as_str(),
            statement.currency.as_str(),
            statement.number.as_str()
        ),
        ("37040044/0532013000", "EUR", "00012")
    );
    assert_eq!(
        (statement.opening, statement.closing, statement.adds_up()),
        (Some(100_000), Some(104_950), Some(true))
    );
    let [one, card, back] = statement.lines.as_slice() else {
        panic!()
    };
    let wanted = Line {
        amount: 11900,
        currency: "EUR".into(),
        booked: Some(date(2026, 1, 2)),
        valued: Some(date(2026, 1, 2)),
        numbers: vec!["B4711".into(), "E2E-0815".into()],
        texts: vec![
            "/OCMT/EUR119,00/".into(),
            "Rechnung Nr RE-2026-0815 vielen Dank".into(),
        ],
        name: "MUSTER GMBH UND CO KG AUS BERLIN".into(),
        party: "DE89370400440532013000".into(),
        sort: "166".into(),
        ..Line::default()
    };
    assert_eq!(one, &wanted);
    // Booked on the last day of the year before.
    assert_eq!(
        (card.amount, card.booked, card.numbers.as_slice()),
        (-5050, Some(date(2025, 12, 31)), &["REF9".to_owned()][..])
    );
    assert_eq!(
        card.texts,
        ["Card payment 4711 at the shop with a very long name that goes on in the next line"]
    );
    assert_eq!(
        (
            back.amount,
            back.reversal,
            back.name.as_str(),
            back.party.as_str()
        ),
        (-1900, true, "A. de Vries", "NL91ABNA0417164300")
    );
    assert_eq!(
        (back.texts.as_slice(), back.numbers.as_slice()),
        (
            &["Factuur 2026/11".to_owned()][..],
            &["X1".to_owned(), "KLANT-1".to_owned()][..]
        )
    );
}

#[test]
fn mt942_says_its_currency_elsewhere() {
    let file = ":20:A\n:25:NL91ABNA0417164300\n:28C:1/1\n:34F:JPY0,\n:13D:2601021200+0100\n:61:260102ED1500,NTRFABC\n:61:260102C200,NTRFNONREF\n:90D:1JPY1500,\n-\n";
    let all = read(file);
    assert_eq!((all[0].currency.as_str(), all[0].adds_up()), ("JPY", None));
    assert_eq!(
        all[0]
            .lines
            .iter()
            .map(|l| (l.amount, l.pending))
            .collect::<Vec<_>>(),
        [(-1500, true), (200, false)]
    );
    // Two accounts in one file stay two.
    let two = format!("{file}{}", file.replace("NL91ABNA0417164300", "OTHER"));
    assert_eq!(read(&two).len(), 2);
}

#[test]
fn a_missing_line_is_noticed() {
    let start = MT940.find(":61:260102RC").unwrap();
    let end = MT940.find(":62F:").unwrap();
    let file = format!("{}{}", &MT940[..start], &MT940[end..]);
    assert_eq!(read(&file)[0].adds_up(), Some(false));
    let file = CAMT.replace("119.00", "119.01");
    assert_eq!(read(&file)[0].adds_up(), Some(false));
}

#[test]
fn files_that_are_none_are_errors() {
    for file in [
        "",
        "a;b;c\n1;2;3\n",
        "%PDF-1.7",
        "<html><body>:20:</body></html>",
        "<a/>",
    ] {
        assert_eq!(
            statements(file.as_bytes(), 10).unwrap_err(),
            Error::UnknownFormat,
            "{file}"
        );
    }
    for (from, to) in [
        ("119.00</Amt>", "119.001</Amt>"),
        ("119.00</Amt>", "abc</Amt>"),
        ("CRDT</CdtDbtInd><Sts>", "X</CdtDbtInd><Sts>"),
        ("&amp;", "&bad;"),
        ("</Stmt>", "</Stm>"),
        ("</Document>", ""),
        ("Ccy=\"EUR\">119", "Ccy=\"eur\">119"),
    ] {
        let error = statements(CAMT.replacen(from, to, 1).as_bytes(), 1000).unwrap_err();
        assert!(matches!(error, Error::Damaged(_)), "{from} {to} {error}");
    }
    for (from, to) in [
        ("C251231EUR1000,00", "X251231EUR1000,00"),
        ("CR119,00N", "XX119,00N"),
        ("260102D50", "261302D50"),
        (":60F:", ":60X:"),
    ] {
        let from = from.replace("260102D50", "2601021231D50");
        let to = to.replace("261302D50", "2613021231D50");
        let error = statements(MT940.replacen(&from, &to, 1).as_bytes(), 1000).unwrap_err();
        assert!(matches!(error, Error::Damaged(_)), "{from} {to} {error}");
    }
    for file in [CAMT, MT940] {
        assert_eq!(
            statements(file.as_bytes(), 2).unwrap_err(),
            Error::TooLarge(Limit::Entries)
        );
    }
    assert_eq!(statements(b"<\xFF>", 1).unwrap_err(), Error::Damaged(1));
    let deep = format!("{}{}", "<a>".repeat(100_000), "</a>".repeat(100_000));
    assert!(matches!(
        statements(deep.as_bytes(), 1),
        Err(Error::Damaged(_))
    ));
}

/// Cut anywhere, and with any byte changed: no more than an error.
#[test]
fn spoilt_files_end_nothing() {
    let mut now = 99_u64;
    let mut dice = |below: usize| {
        now ^= now << 13;
        now ^= now >> 7;
        now ^= now << 17;
        (now % below as u64) as usize
    };
    for n in 0..6000 {
        let mut file = if n % 2 == 0 { CAMT } else { MT940 }.as_bytes().to_vec();
        for _ in 0..=dice(4) {
            let at = dice(file.len());
            file[at] = if dice(2) == 0 {
                dice(256) as u8
            } else {
                b":<>/+?,&"[dice(8)]
            };
        }
        if dice(3) == 0 {
            file.truncate(dice(file.len()));
        }
        let _ = statements(&file, 100);
    }
}

/// As banks write it, not as the book says: from files they gave out.
#[test]
fn what_banks_do_is_understood() {
    let file = ":20:X\n:25:12345678/1020\n:28C:0/1\n:60F:C160229EUR1224,78\n\
:61:1602300301D000000000001,50N102EREF\nNL91ABNA0417164300\n:86:text that breaks at 2016-01-01T13\n:12:11 o'clock\n\
:61:110527D1213,28N0440121470966      W.P. Jansen\n:61:171011D10,S   X\n:62F:C160301EUR0,00\n-\n";
    let all = read(file);
    assert_eq!(all[0].adds_up(), Some(true));
    let [one, two, three] = all[0].lines.as_slice() else {
        panic!("{all:?}")
    };
    assert_eq!(
        (one.amount, one.valued, one.booked),
        (-150, Some(date(2016, 2, 29)), Some(date(2016, 3, 1)))
    );
    assert_eq!(
        (one.numbers.len(), one.party.as_str(), one.texts[0].as_str()),
        (
            0,
            "NL91ABNA0417164300",
            "text that breaks at 2016-01-01T13 :12:11 o'clock"
        )
    );
    assert_eq!(
        (two.numbers[0].as_str(), two.texts[0].as_str()),
        ("0121470966", "W.P. Jansen")
    );
    assert_eq!((three.amount, three.sort.as_str()), (-1000, "S"));
    // Without a currency it is that of the lines.
    let file = CAMT
        .replace("<Ccy>EUR</Ccy>", "")
        .replace("<Bal>", "<Other>")
        .replace("</Bal>", "</Other>");
    assert_eq!(
        (read(&file)[0].currency.as_str(), read(&file)[0].adds_up()),
        ("EUR", None)
    );
}

/// What breaks off or was damaged on the way is never read as if it were whole.
#[test]
fn damaged_files_are_not_read() {
    let file = ":20:X\n:25:DE1\n:28C:1/1\n:60F:C261201EUR10,00\n\
:61:2612021202C1440,50NTRFNONREF\n:86:text\n:62F:C261202EUR1450,50\n-\n";
    assert!(statements(file.as_bytes(), 9).is_ok());
    for end in 6..file.len() - 5 {
        let part = &file[..end];
        if part.ends_with("EUR1450,") || part.ends_with("EUR1450,5") {
            // Nothing says that a digit is missing, but it does not add up or is the same.
            continue;
        }
        assert!(statements(part.as_bytes(), 9).is_err(), "{part}");
    }
    for (from, to) in [
        ("1440,50N", "14x0,50N"),
        ("1440,50N", "14 40,50N"),
        ("1440,50N", "1440.50N"),
        ("1440,50N", "1440,5xN"),
        ("2612021202", "2612021341"),
        ("2612021202", "2613021202"),
        ("EUR10,00", "EUR10.00"),
        ("EUR10,00", "EUR-10,00"),
        ("60F:C", "60F:X"),
    ] {
        let bad = file.replace(from, to);
        assert!(statements(bad.as_bytes(), 9).is_err(), "{to}");
    }
}

/// What German banks and SWIFT say of a debit that comes back, each in its own way.
#[test]
fn what_was_returned_says_so() {
    let line = |mark: &str, sort: &str, about: &str| {
        let file = format!(
            ":20:X\n:25:DE89370400440532013000\n:28C:1/1\n:60F:C261201EUR100,00\n:61:2612021202{mark}58,00{sort}NONREF\n:86:{about}\n:62F:C261202EUR{},00\n-\n",
            if mark.contains('C') { 158 } else { 42 }
        );
        let line = statements(file.as_bytes(), 9)
            .unwrap()
            .remove(0)
            .lines
            .remove(0);
        (line.reversal, line.reason)
    };
    let sepa = "?00SEPA?20EREF+E2E-2002?21SVWZ+Rueckgabe AC04 Konto erloschen";
    for (mark, sort, about, is, reason) in [
        ("D", "NRTI", format!("109{sepa}"), true, "AC04"),
        // One of them is enough.
        ("D", "NMSC", format!("109{sepa}"), true, "AC04"),
        ("D", "NRTI", format!("805{sepa}"), true, "AC04"),
        ("D", "NMSC", format!("805{sepa}"), true, "AC04"),
        ("D", "NRTI", "Returned debit E2E-2002".to_owned(), true, ""),
        (
            "D",
            "NMSC",
            "Returned debit E2E-2002 MD06".to_owned(),
            true,
            "MD06",
        ),
        // Not every reason ends with a digit, nor is it always large.
        ("D", "NMSC", "Reversal focr".to_owned(), true, "FOCR"),
        // The reason only as a number.
        (
            "D",
            "NMSC",
            "109?00RETURN?20EREF+E2E-2002?34912".to_owned(),
            true,
            "MD06",
        ),
        (
            "D",
            "NMSC",
            "109?00RETURN?20EREF+E2E-2002?34914".to_owned(),
            true,
            "914",
        ),
        (
            "CR",
            "NMSC",
            "159?00RETOURE?20EREF+E2E-2002".to_owned(),
            true,
            "",
        ),
        // A debit itself, a word without a reason, a reason without a word.
        (
            "D",
            "NDDT",
            "105?00SEPA?20EREF+E2E-2002?34000".to_owned(),
            false,
            "",
        ),
        (
            "C",
            "NTRF",
            "166?00SEPA?20SVWZ+Retoure RE-2026-1001".to_owned(),
            false,
            "",
        ),
        (
            "C",
            "NTRF",
            "166?00SEPA?20SVWZ+Teil AC04 Motor".to_owned(),
            false,
            "",
        ),
        (
            "C",
            "NTRF",
            "109?00SEPA?20SVWZ+Muster".to_owned(),
            false,
            "",
        ),
    ] {
        let told = line(mark, sort, &about);
        assert_eq!((told.0, told.1.as_str()), (is, reason), "{sort} {about}");
    }
}
