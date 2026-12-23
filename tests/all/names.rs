use reconcile::alike;

#[test]
fn the_same_name_in_other_clothes() {
    for (a, b) in [
        ("Miller GmbH & Co", "MILLER GMBH"),
        ("Müller GmbH", "Mueller G.m.b.H."),
        ("Müller", "MULLER"),
        ("Bäckerei Weiß KG", "BAECKEREI WEISS"),
        ("Smith, John", "John Smith"),
        ("Société Générale S.A.", "SOCIETE GENERALE SA"),
        ("The Example Company, Inc.", "Example Co"),
        ("Łódź Sp. z o.o.", "LODZ SP Z O O"),
        ("北京示例科技有限公司", "北京示例科技"),
        ("株式会社サンプル", "サンプル"),
        ("Ünal Ticaret Ltd. Şti.", "UNAL TICARET LTD STI"),
        ("e\u{301}cole", "École"),
    ] {
        assert_eq!((alike(a, b), alike(b, a)), (100, 100), "{a} {b}");
    }
}

#[test]
fn names_that_are_nearly_the_same() {
    for (a, b) in [
        ("Schmidt Metallbau GmbH", "SCHMITD METALLBAU"),
        ("Muster Metallverarbeitung GmbH", "MUSTER METALLVERARBEI"),
        ("Example Logistics", "EXAMPLE LOGISTICS BERLIN"),
        ("Johansson Transport", "Johanson Transport"),
    ] {
        let how = alike(a, b);
        assert!((85..100).contains(&how), "{a} {b} {how}");
        assert_eq!(how, alike(b, a));
    }
}

#[test]
fn names_of_others() {
    for (a, b) in [
        ("Müller Metallbau GmbH", "Müller Gartenbau GmbH"),
        ("Muster GmbH", "Beispiel GmbH"),
        ("Example Ltd", "Sample Ltd"),
        ("A & B", "C & D"),
        ("Customer 12", "Customer 13"),
        ("Anna Schmidt", "Peter Schmidt"),
    ] {
        let how = alike(a, b);
        assert!(how < 85, "{a} {b} {how}");
    }
}

#[test]
fn what_is_no_name_is_like_nothing() {
    for (a, b) in [
        ("", ""),
        ("DE89370400440532013000", "DE89370400440532013000"),
        ("...", "..."),
        ("4711", "4711"),
    ] {
        assert_eq!(alike(a, b), 0, "{a}");
    }
    // Only a form: then it counts.
    assert_eq!(alike("AG", "ag"), 100);
    let long = "Muster ".repeat(10_000);
    assert_eq!(alike(&long, &long), 100);
}
