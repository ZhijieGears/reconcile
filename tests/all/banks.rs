//! Files with places for everything, and those with tags: each made up by the book of its format.

use jiff::civil::date;
use reconcile::{Days, Error, Limit, Statement, qif, statements};

fn read(file: &str) -> Vec<Statement> {
    statements(file.as_bytes(), 1000).unwrap()
}

/// A record of this width with texts at their places, counted from 1.
fn row(width: usize, texts: &[(usize, &str)]) -> String {
    let mut all = vec![' '; width];
    for (at, text) in texts {
        all.splice(at - 1..at - 1 + text.chars().count(), text.chars());
    }
    assert_eq!(all.len(), width);
    all.into_iter().collect::<String>() + "\r\n"
}

fn damaged(file: &str) -> usize {
    match statements(file.as_bytes(), 1000) {
        Err(Error::Damaged(at)) => at,
        other => panic!("{other:?}\n{file}"),
    }
}

/// Without any one of its records a file is damaged, or does not add up.
fn every_record_counts(file: &str, but_the_last: bool) {
    let rows: Vec<&str> = file.split_inclusive('\n').collect();
    for n in 0..rows.len() - usize::from(but_the_last) {
        let mut less = rows.clone();
        let out = less.remove(n);
        // Texts only are missed by nobody but where records are counted.
        let read = statements(less.concat().as_bytes(), 1000);
        let is_seen = read.map_or(true, |all| all.iter().any(|s| s.adds_up() != Some(true)));
        assert!(is_seen, "{out}");
    }
}

/// Cut or with any byte changed: no more than an error.
#[test]
fn spoilt_files_end_nothing() {
    let mut now = 4_711_u64;
    let mut dice = |below: usize| {
        now ^= now << 13;
        now ^= now >> 7;
        now ^= now << 17;
        (now % below as u64) as usize
    };
    let files = [
        cfonb(),
        norma43(),
        coda(),
        BAI2.to_owned(),
        OFX.to_owned(),
        QIF.to_owned(),
    ];
    for n in 0..12_000 {
        let mut file = files[n % files.len()].clone().into_bytes();
        for _ in 0..=dice(4) {
            let at = dice(file.len());
            file[at] = if dice(2) == 0 {
                dice(256) as u8
            } else {
                b"0/<>,^&\n"[dice(8)]
            };
        }
        if dice(3) == 0 {
            file.truncate(dice(file.len()));
        }
        let _ = statements(&file, 100);
        let _ = qif(&file, "EUR", None, 100);
    }
}

fn cfonb() -> String {
    let base = |code: &'static str, more: &[(usize, &str)]| {
        let mut all = vec![
            (1, code),
            (3, "30004"),
            (12, "00813"),
            (17, "EUR2"),
            (22, "00012345678"),
        ];
        all.extend(more);
        row(120, &all)
    };
    [
        // 1000.00 there; 1 19.00 in with {A-I}, 250.05 out with {J-R}: the last digit is 5, N.
        base("01", &[(35, "301126"), (91, "0000000010000{")]),
        base(
            "04",
            &[
                (33, "05"),
                (35, "011226"),
                (43, "021226"),
                (49, "VIR SEPA MUSTER SARL"),
                (82, "0000000"),
                (91, "0000000001190{"),
                (105, "REF-BANK-1"),
            ],
        ),
        base("05", &[(35, "011226"), (46, "NPYMUSTER SARL, PARIS")]),
        base("05", &[(35, "011226"), (46, "NBENOUS")]),
        base(
            "05",
            &[(35, "011226"), (46, "CPYFR7630006000011234567890189")],
        ),
        base(
            "05",
            &[
                (35, "011226"),
                (
                    46,
                    "LCCFACTURE RE-2026-0815 ET TEXTE QUI EST PLUS LONG QUE LES SOIXANTE-DIX",
                ),
            ],
        ),
        base("05", &[(35, "011226"), (46, "LC2CARACTERES")]),
        base("05", &[(35, "011226"), (46, "RCNE2E-4711"), (84, "SALA")]),
        base("05", &[(35, "011226"), (46, "LCSRF18539007547034")]),
        base("05", &[(35, "011226"), (46, "MMOUSD200000000013000")]),
        base(
            "04",
            &[
                (33, "11"),
                (35, "021226"),
                (41, "04"),
                (43, "021226"),
                (49, "REJET PRLV"),
                (82, "1234567"),
                (91, "0000000002500N"),
            ],
        ),
        base("05", &[(35, "021226"), (46, "NPYCLIENT")]),
        base("07", &[(35, "021226"), (91, "0000000008689E")]),
    ]
    .concat()
}

#[test]
fn cfonb_is_read() {
    let file = cfonb();
    let all = read(&file);
    let [one] = &all[..] else { panic!("{all:?}") };
    assert_eq!(
        (
            one.account.as_str(),
            one.currency.as_str(),
            one.opening,
            one.closing,
            one.adds_up()
        ),
        (
            "30004 00813 00012345678",
            "EUR",
            Some(100_000),
            Some(86_895),
            Some(true)
        )
    );
    assert_eq!(
        (one.from, one.to),
        (Some(date(2026, 11, 30)), Some(date(2026, 12, 2)))
    );
    let [paid, back] = &one.lines[..] else {
        panic!("{one:?}")
    };
    assert_eq!(
        (paid.amount, paid.booked, paid.valued),
        (11_900, Some(date(2026, 12, 1)), Some(date(2026, 12, 2)))
    );
    assert_eq!(
        (paid.name.as_str(), paid.party.as_str(), paid.sort.as_str()),
        ("MUSTER SARL, PARIS", "FR7630006000011234567890189", "05")
    );
    assert_eq!(paid.numbers, ["REF-BANK-1", "E2E-4711", "RF18539007547034"]);
    assert_eq!(
        paid.texts,
        [
            "VIR SEPA MUSTER SARL",
            "SALA",
            "FACTURE RE-2026-0815 ET TEXTE QUI EST PLUS LONG QUE LES SOIXANTE-DIX CARACTERES"
        ]
    );
    assert_eq!(paid.original, Some((13_000, "USD".to_owned())));
    assert_eq!(
        (
            back.amount,
            back.reversal,
            back.reason.as_str(),
            back.name.as_str()
        ),
        (-25_005, true, "04", "CLIENT")
    );
    // All in one line, and with other ends of lines.
    assert_eq!(read(&file.replace("\r\n", "")), all);
    assert_eq!(read(&file.replace("\r\n", "\n\n")), all);

    for (from, to) in [
        ("0000000001190{", "0000000001190x"),
        ("\r\n0430004    00813EUR2", "\r\n0430004    00813USD2"),
        ("011226", "321226"),
        ("MMOUSD2", "MMOUSDx"),
        ("\r\n07", "\r\n09"),
    ] {
        assert!(damaged(&file.replacen(from, to, 1)) > 0, "{to}");
    }
    let end = file.find("\r\n07").unwrap() + 2;
    assert_eq!(damaged(&file[..end]), end);
    let less = file.replace("0000000001190{", "0000000001191{");
    assert_eq!(read(&less)[0].adds_up(), Some(false));
}

fn norma43() -> String {
    [
        row(
            80,
            &[
                (1, "11"),
                (3, "0049"),
                (7, "1500"),
                (11, "0123456789"),
                (21, "261201"),
                (27, "261202"),
                (33, "2"),
                (34, "00000000100000"),
                (48, "9783"),
                (52, "EMPRESA EJEMPLO SL"),
            ],
        ),
        row(
            80,
            &[
                (1, "22"),
                (7, "1500"),
                (11, "261201"),
                (17, "261202"),
                (23, "02"),
                (25, "007"),
                (28, "2"),
                (29, "00000000011900"),
                (43, "0000004711"),
                (53, "000000000000"),
                (65, "RE-2026-0815"),
            ],
        ),
        row(
            80,
            &[
                (1, "2301"),
                (5, "TRANSFERENCIA DE CLIENTE MUY LARGO SOC"),
                (43, "IEDAD LIMITADA"),
            ],
        ),
        row(80, &[(1, "2401"), (5, "840"), (8, "00000000013000")]),
        row(
            80,
            &[
                (1, "22"),
                (7, "1500"),
                (11, "261202"),
                (17, "261202"),
                (23, "14"),
                (25, "123"),
                (28, "1"),
                (29, "00000000025005"),
                (43, "0000000000"),
            ],
        ),
        row(
            80,
            &[
                (1, "33"),
                (3, "0049"),
                (7, "1500"),
                (11, "0123456789"),
                (21, "00001"),
                (26, "00000000025005"),
                (40, "00001"),
                (45, "00000000011900"),
                (59, "2"),
                (60, "00000000086895"),
                (74, "978"),
            ],
        ),
        row(80, &[(1, "88"), (3, "999999999999999999"), (21, "000006")]),
    ]
    .concat()
}

#[test]
fn norma43_is_read() {
    let file = norma43();
    let all = read(&file);
    let [one] = &all[..] else { panic!("{all:?}") };
    assert_eq!(
        (
            one.account.as_str(),
            one.currency.as_str(),
            one.opening,
            one.closing,
            one.sums,
            one.adds_up()
        ),
        (
            "0049 1500 0123456789",
            "EUR",
            Some(100_000),
            Some(86_895),
            Some(true),
            Some(true)
        )
    );
    assert_eq!(
        (one.from, one.to),
        (Some(date(2026, 12, 1)), Some(date(2026, 12, 2)))
    );
    let [paid, back] = &one.lines[..] else {
        panic!("{one:?}")
    };
    assert_eq!(
        (paid.amount, paid.booked, paid.valued, paid.sort.as_str()),
        (
            11_900,
            Some(date(2026, 12, 1)),
            Some(date(2026, 12, 2)),
            "02/007"
        )
    );
    assert_eq!(paid.numbers, ["0000004711", "RE-2026-0815"]);
    assert_eq!(
        paid.texts,
        ["TRANSFERENCIA DE CLIENTE MUY LARGO SOCIEDAD LIMITADA"]
    );
    assert_eq!(paid.original, Some((13_000, "USD".to_owned())));
    assert_eq!(
        (back.amount, back.reversal, back.reason.as_str()),
        (-25_005, true, "14")
    );
    // An overdrawn account, and blanks cut off at the end.
    let trimmed: String = file
        .lines()
        .map(|l| format!("{}\n", l.trim_end()))
        .collect();
    assert_eq!(read(&trimmed), all);

    // Without the last record nobody can tell whether there were more accounts.
    every_record_counts(&file, true);
    let less = file.replace("000006  ", "000007  ");
    assert_eq!(read(&less)[0].adds_up(), Some(false));
    // One line less, and the balance made right: the bank counted two.
    let counted = file.replace("0000100000000025005", "0000200000000025005");
    assert_eq!(
        (read(&counted)[0].sums, read(&counted)[0].adds_up()),
        (Some(false), Some(false))
    );
    for (from, to) in [
        ("9783", "9993"),
        ("22    1500261201", "22    1500261301"),
        ("0072000", "0073000"),
        ("\r\n33", "\r\n44"),
    ] {
        assert!(file.contains(from) || from == "0072000", "{from}");
        if file.contains(from) {
            damaged(&file.replacen(from, to, 1));
        }
    }
}

fn coda() -> String {
    let movement = |code: &str, seq: &str, detail: &str, more: &[(usize, &str)]| {
        let mut all = vec![(1, code), (3, seq), (7, detail)];
        all.extend(more);
        row(128, &all)
    };
    [
        row(
            128,
            &[
                (1, "0000002122630005"),
                (25, "FILE000001"),
                (35, "EXEMPLE SA"),
                (61, "TESTBEBB"),
                (72, "00123456789"),
                (84, "00000"),
                (128, "2"),
            ],
        ),
        row(
            128,
            &[
                (1, "12012BE68539007547034"),
                (40, "EUR"),
                (43, "0"),
                (44, "000000001000000"),
                (59, "011226"),
                (65, "EXEMPLE SA"),
                (91, "COMPTE A VUE"),
                (126, "007"),
            ],
        ),
        // Paid with the number of the invoice as its payee wanted it.
        movement(
            "21",
            "0001",
            "0000",
            &[
                (11, "BANK-REF-1"),
                (32, "0"),
                (33, "000000000119000"),
                (48, "021226"),
                (54, "00150000"),
                (62, "1"),
                (63, "101123456789002"),
                (116, "021226"),
                (125, "01 0"),
            ],
        ),
        movement("22", "0001", "0000", &[(64, "E2E-4711"), (126, "1 1")]),
        movement(
            "23",
            "0001",
            "0000",
            &[
                (11, "BE43068999999501"),
                (45, "EUR"),
                (48, "MUSTER ET FILS SOCIETE ANONYME DE BR"),
                (126, "0 1"),
            ],
        ),
        movement(
            "31",
            "0001",
            "0000",
            &[
                (11, "BANK-REF-1"),
                (32, "00150000"),
                (40, "1"),
                (41, "001MUSTER ET FILS SOCIETE ANONYME DE BRUXELLES"),
                (126, "1 0"),
            ],
        ),
        movement(
            "32",
            "0001",
            "0000",
            &[(11, " RUE EXEMPLE 1"), (46, "1000 BRUXELLES"), (126, "0 0")],
        ),
        // Three payments of 100.00, 100.00 and 50.05 in one.
        movement(
            "21",
            "0002",
            "0000",
            &[
                (11, "BANK-REF-2"),
                (32, "1"),
                (33, "000000000250050"),
                (48, "021226"),
                (54, "10107000"),
                (62, "0"),
                (63, "SALAIRES"),
                (116, "021226"),
                (125, "01 0"),
            ],
        ),
        movement(
            "21",
            "0002",
            "0001",
            &[
                (11, "BANK-REF-2"),
                (32, "1"),
                (33, "000000000200000"),
                (48, "021226"),
                (54, "70107000"),
                (62, "0"),
                (63, "DEUX"),
                (116, "021226"),
                (125, "00 0"),
            ],
        ),
        movement(
            "21",
            "0002",
            "0002",
            &[
                (11, "BANK-REF-2"),
                (32, "1"),
                (33, "000000000100000"),
                (48, "021226"),
                (54, "90107000"),
                (62, "0"),
                (63, "UN"),
                (116, "021226"),
                (125, "00 0"),
            ],
        ),
        movement(
            "21",
            "0002",
            "0003",
            &[
                (11, "BANK-REF-2"),
                (32, "1"),
                (33, "000000000100000"),
                (48, "021226"),
                (54, "90107000"),
                (62, "0"),
                (63, "AUTRE"),
                (116, "021226"),
                (125, "00 0"),
            ],
        ),
        movement(
            "21",
            "0002",
            "0004",
            &[
                (11, "BANK-REF-2"),
                (32, "1"),
                (33, "000000000050050"),
                (48, "021226"),
                (54, "50107000"),
                (62, "0"),
                (63, "TROIS"),
                (116, "021226"),
                (125, "00 0"),
            ],
        ),
        // A debit that came back.
        movement(
            "21",
            "0003",
            "0000",
            &[
                (11, "BANK-REF-3"),
                (32, "1"),
                (33, "000000000010000"),
                (48, "021226"),
                (54, "00503000"),
                (62, "1"),
                (63, "127021226112BE12ZZZ0123456789                  MANDAT"),
                (116, "021226"),
                (125, "01 0"),
            ],
        ),
        movement(
            "22",
            "0003",
            "0000",
            &[(11, "-1"), (40, "RE-2026-0816"), (126, "1 0")],
        ),
        movement("23", "0003", "0000", &[(121, "3MD06"), (126, "0 0")]),
        row(128, &[(1, "4 00010000"), (33, "OUVERT DEMAIN"), (128, "0")]),
        row(
            128,
            &[
                (1, "8012BE68539007547034"),
                (39, "EUR"),
                (42, "0"),
                (43, "000000000858950"),
                (58, "021226"),
                (128, "0"),
            ],
        ),
        row(
            128,
            &[
                (1, "9"),
                (17, "000015"),
                (23, "000000000260050"),
                (38, "000000000119000"),
                (128, "2"),
            ],
        ),
    ]
    .concat()
}

#[test]
fn coda_is_read() {
    let file = coda();
    let all = read(&file);
    let [one] = &all[..] else { panic!("{all:?}") };
    assert_eq!(
        (
            one.account.as_str(),
            one.currency.as_str(),
            one.number.as_str()
        ),
        ("BE68539007547034", "EUR", "007")
    );
    assert_eq!(
        (one.opening, one.closing, one.sums, one.adds_up()),
        (Some(100_000), Some(85_895), Some(true), Some(true))
    );
    assert_eq!(
        (one.from, one.to),
        (Some(date(2026, 12, 1)), Some(date(2026, 12, 2)))
    );
    assert_eq!(one.notes, ["OUVERT DEMAIN"]);
    let [paid, wages, back] = &one.lines[..] else {
        panic!("{one:?}")
    };
    assert_eq!(
        (paid.amount, paid.booked, paid.sort.as_str()),
        (11_900, Some(date(2026, 12, 2)), "0150000")
    );
    assert_eq!(paid.numbers, ["BANK-REF-1", "E2E-4711", "123456789002"]);
    assert_eq!(
        (paid.name.as_str(), paid.party.as_str()),
        (
            "MUSTER ET FILS SOCIETE ANONYME DE BRUXELLES",
            "BE43068999999501"
        )
    );
    assert_eq!(paid.texts, ["RUE EXEMPLE 1 1000 BRUXELLES"]);
    // Instead of the 200.00 the two it is made of.
    let parts: Vec<_> = wages
        .parts
        .iter()
        .map(|p| (p.amount, p.texts[0].as_str()))
        .collect();
    assert_eq!(
        parts,
        [(-10_000, "UN"), (-10_000, "AUTRE"), (-5_005, "TROIS")]
    );
    assert_eq!(one.payments().len(), 5);
    assert_eq!(
        (back.amount, back.reversal, back.reason.as_str()),
        (-1_000, true, "MD06")
    );
    assert_eq!(
        back.texts,
        ["BE12ZZZ0123456789", "MANDAT-1", "RE-2026-0816"]
    );

    // A message about nothing that was paid is not counted.
    let from = file.find("4 00010000").unwrap();
    every_record_counts(&format!("{}{}", &file[..from], &file[from + 130..]), false);
    // The same twice in a file.
    assert_eq!(read(&format!("{file}{file}")).len(), 2);
    for (from, to) in [
        ("EUR", "EU "),
        ("000000000119000", "00000000011900x"),
        ("\r\n8012", "\r\n7012"),
        ("021226001500", "321326001500"),
    ] {
        damaged(&file.replacen(from, to, 1));
    }
}

/// From the parts of the book: funds free on several days, a text over several records.
const BAI2: &str = "01,122099999,123456789,261203,0200,1,,,2/
02,031001234,122099999,1,261202,2359,,2/
03,0123456789,USD,010,+100000,,,015,86895,,,/
88,100,11900,1,,400,25005,1,/
16,165,11900,V,261203,,BANK-1,RE-2026-0815,DEPOSIT, 1/2 OF IT
88,AND THE REST
16,475,20005,S,20005/
88,0,0,0,4711/
16,555,5000,D,2,0,2500,1,2500,,,ITEM RETURNED/
16,890,,,,,STATEMENT FEE WAIVED/
49,260705,9/
98,260705,1,11/
02,031001234,122099999,2,261201,2359,JPY,2/
03,0123456790,,010,100,,/
49,100,2/
98,100,1,4/
99,260805,2,17/
";

#[test]
fn bai2_is_read() {
    let all = read(BAI2);
    let [one, two] = &all[..] else {
        panic!("{all:?}")
    };
    assert_eq!(
        (
            one.account.as_str(),
            one.currency.as_str(),
            one.opening,
            one.closing
        ),
        ("0123456789", "USD", Some(100_000), Some(86_895))
    );
    assert_eq!(
        (one.sums, one.adds_up(), one.to),
        (Some(true), Some(true), Some(date(2026, 12, 2)))
    );
    assert_eq!(one.notes, ["STATEMENT FEE WAIVED"]);
    let [paid, check, returned] = &one.lines[..] else {
        panic!("{one:?}")
    };
    assert_eq!(
        (paid.amount, paid.booked, paid.valued, paid.sort.as_str()),
        (
            11_900,
            Some(date(2026, 12, 2)),
            Some(date(2026, 12, 3)),
            "165"
        )
    );
    assert_eq!(
        (&paid.numbers[..], &paid.texts[..]),
        (
            &["BANK-1".to_owned(), "RE-2026-0815".into()][..],
            &["DEPOSIT, 1/2 OF IT AND THE REST".to_owned()][..]
        )
    );
    assert_eq!(
        (check.amount, &check.numbers[..]),
        (-20_005, &["4711".to_owned()][..])
    );
    assert_eq!(
        (returned.amount, &returned.texts[..]),
        (-5_000, &["ITEM RETURNED".to_owned()][..])
    );
    // Its group is to be taken away; the currency is that of the group.
    assert_eq!(
        (
            two.currency.as_str(),
            two.opening,
            &two.notes[..],
            two.adds_up()
        ),
        ("JPY", Some(100), &["deletion".to_owned()][..], Some(true))
    );

    every_record_counts(BAI2, false);
    for (from, to) in [
        ("16,165,11900", "16,165,119.00"),
        ("16,165", "16,065"),
        ("1,261202", "9,261202"),
        (",USD", ",usd"),
        ("V,261203", "V,261303"),
        ("D,2,", "D,9,"),
    ] {
        assert!(damaged(&BAI2.replacen(from, to, 1)) > 0);
    }
    assert_eq!(damaged("01,1,2,261203,0200,1,,,2/\n"), 26);
}

const OFX: &str = "OFXHEADER:100
DATA:OFXSGML
VERSION:102
CHARSET:1252

<OFX><SIGNONMSGSRSV1><SONRS><STATUS><CODE>0<SEVERITY>INFO</STATUS><DTSERVER>20261203<LANGUAGE>ENG</SONRS></SIGNONMSGSRSV1>
<BANKMSGSRSV1><STMTTRNRS><TRNUID>1<STATUS><CODE>0<SEVERITY>INFO</STATUS>
<STMTRS><CURDEF>USD<BANKACCTFROM><BANKID>121099999<ACCTID>999988<ACCTTYPE>CHECKING</BANKACCTFROM>
<BANKTRANLIST><DTSTART>20261201<DTEND>20261202235959.000[-5:EST]
<STMTTRN><TRNTYPE>CREDIT<DTPOSTED>20261201120000[-5:EST]<TRNAMT>119.00<FITID>F-1<NAME>Muster & Sons<MEMO>RE-2026-0815 &amp; more</STMTTRN>
<STMTTRN><TRNTYPE>CHECK<DTPOSTED>20261202<DTAVAIL>20261203<TRNAMT>-250,05<FITID>F-2<CHECKNUM>1025<PAYEE><NAME>Joe<ADDR1>1 Main St</PAYEE>
<BANKACCTTO><BANKID>321<ACCTID>777<ACCTTYPE>SAVINGS</BANKACCTTO></STMTTRN>
<STMTTRN><TRNTYPE>DEBIT<DTPOSTED>20261202<TRNAMT>-12.50<FITID>F-3<CORRECTFITID>F-0<CORRECTACTION>DELETE<CURRENCY><CURRATE>1.08<CURSYM>EUR</CURRENCY></STMTTRN>
</BANKTRANLIST><LEDGERBAL><BALAMT>868.95<DTASOF>20261202</LEDGERBAL><AVAILBAL><BALAMT>1.00<DTASOF>20261202</AVAILBAL></STMTRS></STMTTRNRS></BANKMSGSRSV1>
</OFX>
";

#[test]
fn ofx_is_read() {
    let all = read(OFX);
    let [one] = &all[..] else { panic!("{all:?}") };
    assert_eq!(
        (
            one.account.as_str(),
            one.currency.as_str(),
            one.opening,
            one.closing,
            one.adds_up()
        ),
        ("121099999 999988", "USD", None, Some(86_895), None)
    );
    assert_eq!(
        (one.from, one.to),
        (Some(date(2026, 12, 1)), Some(date(2026, 12, 2)))
    );
    let [paid, check, away] = &one.lines[..] else {
        panic!("{one:?}")
    };
    assert_eq!(
        (
            paid.amount,
            paid.booked,
            paid.name.as_str(),
            paid.sort.as_str()
        ),
        (11_900, Some(date(2026, 12, 1)), "Muster & Sons", "CREDIT")
    );
    assert_eq!(
        (&paid.numbers[..], &paid.texts[..]),
        (
            &["F-1".to_owned()][..],
            &["RE-2026-0815 & more".to_owned()][..]
        )
    );
    assert_eq!(
        (
            check.amount,
            check.valued,
            check.name.as_str(),
            check.party.as_str()
        ),
        (-25_005, Some(date(2026, 12, 3)), "Joe", "321 777")
    );
    assert_eq!(check.numbers, ["1025", "F-2"]);
    assert_eq!(
        (
            away.currency.as_str(),
            away.reversal,
            away.reason.as_str(),
            &away.numbers[..]
        ),
        ("EUR", true, "DELETE", &["F-3".to_owned(), "F-0".into()][..])
    );

    // The same in XML says the same.
    let xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<?OFX OFXHEADER=\"200\" VERSION=\"220\"?>\n<OFX><CREDITCARDMSGSRSV1><CCSTMTTRNRS><CCSTMTRS>
<CURDEF>EUR</CURDEF><CCACCTFROM><ACCTID>4711</ACCTID></CCACCTFROM><BANKTRANLIST><!-- <STMTTRN> --><STMTTRN><TRNTYPE>DEBIT</TRNTYPE>
<DTPOSTED>20261201</DTPOSTED><TRNAMT>-5.00</TRNAMT><FITID>1</FITID><NAME><![CDATA[A <b> & C]]></NAME><MEMO/></STMTTRN></BANKTRANLIST>
<BANKTRANLISTP><STMTTRNP><TRNTYPE>DEBIT</TRNTYPE><DTTRAN>20261202</DTTRAN><TRNAMT>-6.00</TRNAMT><NAME>B</NAME></STMTTRNP></BANKTRANLISTP>
</CCSTMTRS></CCSTMTTRNRS></CREDITCARDMSGSRSV1></OFX>";
    let all = read(xml);
    let lines: Vec<_> = all[0]
        .lines
        .iter()
        .map(|l| (l.amount, l.name.as_str(), l.pending))
        .collect();
    assert_eq!(
        (all[0].account.as_str(), lines),
        ("4711", vec![(-500, "A <b> & C", false), (-600, "B", true)])
    );

    // Cut anywhere it is not read.
    let end = OFX.find("</OFX>").unwrap();
    for cut in (300..end).step_by(7) {
        assert!(statements(&OFX.as_bytes()[..cut], 100).is_err(), "{cut}");
    }
    for (from, to) in [
        ("119.00", "1l9.00"),
        ("20261202<DTA", "20261302<DTA"),
        (
            "</STMTTRN>\n<STMTTRN><TRNTYPE>CHECK",
            "<STMTTRN><TRNTYPE>CHECK",
        ),
        ("<CURDEF>USD", ""),
        ("<TRNAMT>-250,05", ""),
    ] {
        damaged(&OFX.replacen(from, to, 1));
    }
    // Shares only.
    let shares = "OFXHEADER:100\n<OFX><INVSTMTMSGSRSV1><INVSTMTTRNRS><INVSTMTRS><CURDEF>USD</INVSTMTRS></INVSTMTTRNRS></INVSTMTMSGSRSV1></OFX>";
    assert_eq!(statements(shares.as_bytes(), 9), Err(Error::UnknownFormat));
    for file in [OFX, BAI2, &cfonb(), &norma43(), &coda()] {
        assert_eq!(
            statements(file.as_bytes(), 1),
            Err(Error::TooLarge(Limit::Entries))
        );
    }
}

const QIF: &str = "!Option:AutoSwitch
!Account
NChecking
TBank
^
!Clear:AutoSwitch
!Type:Bank
D12/ 1'26
T1,000.00
POpening Balance
L[Checking]
^
D12/ 2'26
T-1,250.05
CX
N1025
PCar Bank
MRE-2026-0815
LAuto
SAuto:Loan
EInterest
$-250.05
^
D12/13'26
T119.00
PMuster
";

#[test]
fn qif_is_read() {
    // The thirteenth says which is the month.
    let all = qif(QIF.as_bytes(), "USD", None, 100).unwrap();
    let [one] = &all[..] else { panic!("{all:?}") };
    assert_eq!(
        (
            one.account.as_str(),
            one.currency.as_str(),
            one.opening,
            one.closing
        ),
        ("Checking", "USD", Some(100_000), None)
    );
    let [car, paid] = &one.lines[..] else {
        panic!("{one:?}")
    };
    assert_eq!(
        (car.amount, car.booked, car.name.as_str(), car.sort.as_str()),
        (-125_005, Some(date(2026, 12, 2)), "Car Bank", "Auto")
    );
    assert_eq!(
        (&car.numbers[..], &car.texts[..]),
        (
            &["1025".to_owned()][..],
            &[
                "RE-2026-0815".to_owned(),
                "Auto:Loan".into(),
                "Interest".into()
            ][..]
        )
    );
    // The last one without its end.
    assert_eq!(
        (paid.amount, paid.booked),
        (11_900, Some(date(2026, 12, 13)))
    );

    // Without it, both can be: it is asked for, not guessed.
    let open = QIF.replace("12/13'26", "12/11'26");
    assert_eq!(
        qif(open.as_bytes(), "USD", None, 100),
        Err(Error::Unclear("days"))
    );
    let all = qif(open.as_bytes(), "USD", Some(Days::DayFirst), 100).unwrap();
    assert_eq!(all[0].lines[0].booked, Some(date(2026, 2, 12)));
    // Wrongly said it cannot be.
    assert!(matches!(
        qif(QIF.as_bytes(), "USD", Some(Days::DayFirst), 100),
        Err(Error::Damaged(_))
    ));

    let one = |date: &str| {
        let file = format!("!Type:Cash\nD{date}\nT1\n^\n");
        qif(file.as_bytes(), "EUR", Some(Days::DayFirst), 9).map(|all| all[0].lines[0].booked)
    };
    for (text, is) in [
        ("31.12.2026", date(2026, 12, 31)),
        ("1/ 2/99", date(1999, 2, 1)),
        ("31122026", date(2026, 12, 31)),
        ("31-12-2026 10:15", date(2026, 12, 31)),
    ] {
        assert_eq!(one(text), Ok(Some(is)), "{text}");
    }
    for text in [
        "",
        "31.12",
        "31.13.2026",
        "31.12.2026x",
        "2026-12-31",
        "1.2.3.4",
        "311220261",
        "-1.2.2026",
    ] {
        assert!(one(text).is_err(), "{text}");
    }
    let bad = |file: &str, currency: &str| qif(file.as_bytes(), currency, None, 1).unwrap_err();
    assert_eq!(bad(QIF, "USD"), Error::TooLarge(Limit::Entries));
    assert_eq!(bad(QIF, "usd"), Error::BadRules("currency"));
    assert_eq!(bad("Dx\n", "USD"), Error::UnknownFormat);
    assert_eq!(
        bad("!Type:Bank\nD2026-01-01\nTx\n^\n", "USD"),
        Error::Damaged(11)
    );
    assert_eq!(bad("!Type:Bank\nDsoon\nT1\n^\n", "USD"), Error::Damaged(11));
    // 1,234 of a currency with three digits behind the point can be both.
    assert_eq!(
        bad("!Type:Bank\nD2026-01-31\nT1,234\n^\n", "KWD"),
        Error::Damaged(11)
    );
    // Lists of shares are none of an account.
    assert_eq!(
        qif(b"!Type:Invst\nD1/2/26\nNBuy\n^\n", "USD", None, 9),
        Ok(vec![])
    );
}

/// What was added to the readers of camt, MT940 and MT942.
#[test]
fn what_banks_count_and_say_besides() {
    let mt942 = |count: &str| {
        format!(
            ":20:X\n:25:DE1\n:28C:1\n:34F:EUR0,\n:61:261202C119,00NTRFNONREF\n:86:/RTRN/AC04/NAME/Muster/REMI/RE-1001\n:61:261202D20,00NTRFNONREF\n:90D:1EUR20,00\n:90C:{count}EUR119,00\n:86:end of the day\n-\n"
        )
    };
    let one = &read(&mt942("1"))[0];
    assert_eq!(
        (one.adds_up(), one.sums, &one.notes[..]),
        (Some(true), Some(true), &["end of the day".to_owned()][..])
    );
    let back = &one.lines[0];
    assert_eq!((back.reversal, back.reason.as_str()), (true, "AC04"));
    assert!(back.entry(date(2026, 1, 1)).back);
    assert_eq!(read(&mt942("2"))[0].adds_up(), Some(false));

    let camt = |count: &str| {
        format!("<Document><BkToCstmrAcctRpt><Rpt><Id>1</Id><FrToDt><FrDtTm>2026-12-01T00:00:00</FrDtTm><ToDtTm>2026-12-02T00:00:00</ToDtTm></FrToDt>
<Acct><Id><IBAN>DE1</IBAN></Id><Ccy>EUR</Ccy></Acct>
<TxsSummry><TtlCdtNtries><NbOfNtries>{count}</NbOfNtries><Sum>119.00</Sum></TtlCdtNtries></TxsSummry>
<Ntry><Amt Ccy=\"EUR\">119.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><Sts>BOOK</Sts><NtryDtls><TxDtls>
<AmtDtls><InstdAmt><Amt Ccy=\"USD\">130.00</Amt></InstdAmt></AmtDtls>
<RltdPties><Dbtr><Nm>We</Nm></Dbtr><Cdtr><Nm>Muster</Nm></Cdtr></RltdPties>
<RtrInf><Rsn><Cd>AC04</Cd></Rsn><AddtlInf>closed</AddtlInf></RtrInf></TxDtls></NtryDtls></Ntry>
<AddtlRptInf>see you</AddtlRptInf></Rpt></BkToCstmrAcctRpt></Document>")
    };
    let one = &read(&camt("1"))[0];
    assert_eq!(
        (one.adds_up(), one.from, one.to),
        (Some(true), Some(date(2026, 12, 1)), Some(date(2026, 12, 2)))
    );
    assert_eq!(one.notes, ["see you"]);
    let back = &one.lines[0];
    // What we sent came back: the other side is whom it was sent to.
    assert_eq!(
        (
            back.reversal,
            back.reason.as_str(),
            back.name.as_str(),
            &back.texts[..]
        ),
        (true, "AC04", "Muster", &["closed".to_owned()][..])
    );
    assert_eq!(back.original, Some((13_000, "USD".to_owned())));
    assert_eq!(
        back.entry(date(2026, 12, 2)).also,
        [(13_000, "USD".to_owned())]
    );
    assert_eq!(read(&camt("2"))[0].adds_up(), Some(false));
}
