//! What is kept as JSON and read again.

use reconcile::{Assign, Doubt, Entry, Kind, Outcome, Rules, reconcile};

use crate::entry;

fn again<T: serde::Serialize + serde::de::DeserializeOwned>(one: &T) -> T {
    serde_json::from_str(&serde_json::to_string(one).unwrap()).unwrap()
}

#[test]
fn what_is_kept_is_the_same_again() {
    let left = [entry(1_000, 0, &["RE-1001"], &[], &["Muster"])];
    let right = [entry(900, 3, &[], &["RE-1001"], &["Muster"])];
    assert_eq!(again(&left[0]), left[0]);
    let rules = Rules {
        partial: true,
        ..Rules::default()
    };
    assert_eq!(again(&rules), rules);
    let out: Outcome = reconcile(&left, &right, &rules).unwrap();
    assert_eq!(again(&out), out);
    let assign = Assign {
        to: "4711".into(),
        comes: Some(true),
        ..Assign::default()
    };
    assert_eq!(again(&assign), assign);
    // What is new in a later version has its usual value.
    let few: Entry =
        serde_json::from_str(r#"{"amount":5,"currency":"EUR","date":"2026-12-01"}"#).unwrap();
    assert_eq!((few.amount, few.numbers.len()), (5, 0));
    assert_eq!(
        serde_json::from_str::<Rules>("{}").unwrap(),
        Rules::default()
    );
}

/// The names are those of `code`.
#[test]
fn the_names_are_the_codes() {
    for doubt in [
        Doubt::Several,
        Doubt::Party,
        Doubt::Number,
        Doubt::Back,
        Doubt::NoNumber,
    ] {
        assert_eq!(serde_json::to_value(doubt).unwrap(), doubt.code());
    }
    for kind in [Kind::Discount, Kind::Late, Kind::Small] {
        assert_eq!(serde_json::to_value(kind).unwrap(), kind.code());
    }
}

#[cfg(feature = "statements")]
#[test]
fn a_description_of_a_table_is_kept() {
    let file = "Datum;Text;Betrag;Saldo\n01.12.2026;RE-1001;12,50;100,00\n02.12.2026;RE-1002;1.007,50;1.107,50\n";
    let found = reconcile::columns(file.as_bytes(), "EUR").unwrap().columns;
    let kept = again(&found);
    assert_eq!(kept, found);
    let read = reconcile::table(file.as_bytes(), &kept, 10).unwrap();
    assert_eq!(again(&read), read);
}
