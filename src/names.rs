//! Names of people and companies that are written in more ways than one.

/// A letter of Latin script without what is put on it, large; what is no letter stays.
fn bare(letter: char, out: &mut String) {
    let plain = match letter {
        'À'..='Æ' | 'à'..='æ' | 'Ā'..='ą' | 'Ǎ' | 'ǎ' | 'Ạ'..='ặ' => 'A',
        'Ç' | 'ç' | 'Ć'..='č' => 'C',
        'Ð' | 'ð' | 'Ď'..='đ' => 'D',
        'È'..='Ë' | 'è'..='ë' | 'Ē'..='ě' | 'Ẹ'..='ệ' => 'E',
        'Ĝ'..='ģ' | 'Ǧ' | 'ǧ' => 'G',
        'Ĥ'..='ħ' => 'H',
        'Ì'..='Ï' | 'ì'..='ï' | 'Ĩ'..='ı' | 'Ỉ'..='ị' => 'I',
        'Ĵ' | 'ĵ' => 'J',
        'Ķ' | 'ķ' => 'K',
        'Ĺ'..='ł' => 'L',
        'Ñ' | 'ñ' | 'Ń'..='ň' => 'N',
        'Ò'..='Ö' | 'Ø' | 'ò'..='ö' | 'ø' | 'Ō'..='œ' | 'Ơ' | 'ơ' | 'Ọ'..='ợ' => 'O',
        'Ŕ'..='ř' => 'R',
        'Ś'..='š' | 'Ș' | 'ș' => 'S',
        'ß' | 'ẞ' => {
            out.push_str("SS");
            return;
        }
        'Ţ'..='ŧ' | 'Ț' | 'ț' => 'T',
        'Ù'..='Ü' | 'ù'..='ü' | 'Ũ'..='ų' | 'Ư' | 'ư' | 'Ụ'..='ự' => 'U',
        'Ŵ' | 'ŵ' => 'W',
        'Ý' | 'ý' | 'ÿ' | 'Ŷ'..='Ÿ' | 'Ỳ'..='ỹ' => 'Y',
        'Ź'..='ž' => 'Z',
        // Marks that stand behind their letter.
        '\u{300}'..='\u{36F}' => return,
        _ => {
            out.extend(super::keys::narrow(letter).to_uppercase());
            return;
        }
    };
    out.push(plain);
}

/// A text in large letters without what is put on them.
pub(crate) fn large(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    text.trim()
        .chars()
        .for_each(|letter| bare(letter, &mut out));
    out
}

/// What a company is by law, and words that only join: they come and go. In the order of the alphabet.
#[rustfmt::skip]
const FORMS: &[&str] = &[
    "AB", "AD", "AG", "AKTIENGESELLSCHAFT", "AND", "AO", "APS", "AS", "ASA", "BHD", "BV", "BVBA", "CIA", "CO", "COMPANY", "CORP",
    "CORPORATION", "CV", "DOO", "EHF", "EIRELI", "EK", "EOOD", "ET", "EURL", "EV", "GBR", "GMBH", "HAFTUNGSBESCHRANKT", "HB",
    "HF", "INC", "INCORPORATED", "JSC", "KB", "KFT", "KG", "KGAA", "KK", "LDA", "LIMITADA", "LIMITED", "LLC", "LLP", "LP", "LTD",
    "LTDA", "MBH", "NV", "NYRT", "OG", "OHG", "OOD", "OOO", "OY", "OYJ", "PAO", "PLC", "PLLC", "PT", "PTE", "PTY", "PVT", "SA",
    "SAPA", "SARL", "SAS", "SASU", "SCI", "SCRL", "SDN", "SE", "SL", "SLL", "SLU", "SNC", "SP", "SPA", "SPOL", "SPZOO", "SRL",
    "SRO", "THE", "UG", "UND", "VOF", "Y", "ZOO", "ZRT", "АО", "ЗАО", "И", "ООО", "ПАО",
];

/// The same in languages that put no space between words: at the front or at the end.
const JOINED: [&str; 8] = [
    "股份有限公司",
    "有限责任公司",
    "有限公司",
    "株式会社",
    "有限会社",
    "合同会社",
    "주식회사",
    "유한회사",
];

/// Words of a name that are looked at, and letters of a word: names are not longer.
const WORDS: usize = 12;
const LETTERS: usize = 32;

/// Names less alike than this are clearly not the same: not even one long word of them is.
pub(crate) const STRANGE: u8 = 45;

/// A name taken apart: its words large and bare, without the forms of companies.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Name {
    /// In the order of the alphabet.
    words: Vec<Vec<char>>,
}

impl Name {
    /// None if it is no name: a number, an account, nothing.
    pub fn new(text: &str) -> Option<Self> {
        let mut large = String::with_capacity(text.len());
        for letter in text.chars().take(200) {
            bare(letter, &mut large);
        }
        // `S.A.` is `SA`, `G. m. b. H.` as well; `Dr. No` stays two words.
        let mut words: Vec<String> = Vec::new();
        let mut short = false;
        for piece in large.split(|c: char| !c.is_alphanumeric()) {
            let one = piece.chars().count() == 1 && piece.chars().all(char::is_alphabetic);
            match words.last_mut() {
                Some(last) if one && short => last.push_str(piece),
                _ if piece.is_empty() => continue,
                _ => words.push(piece.to_owned()),
            }
            short = one;
        }
        let letters = |w: &String| w.chars().filter(|c| c.is_alphabetic()).count();
        let digits: usize = words
            .iter()
            .map(|w| w.chars().filter(|c| c.is_numeric()).count())
            .sum();
        if words.iter().map(letters).sum::<usize>() < digits.max(2) {
            return None;
        }
        for word in &mut words {
            for form in JOINED {
                let rest = word.strip_suffix(form).or_else(|| word.strip_prefix(form));
                if let Some(rest) = rest.filter(|r| !r.is_empty()) {
                    *word = rest.to_owned();
                    break;
                }
            }
        }
        let is_form = |w: &String| FORMS.binary_search(&w.as_str()).is_ok();
        if !words.iter().all(is_form) {
            words.retain(|w| !is_form(w));
        }
        // `Mueller` is `Müller`, `Møller` near to it.
        let mut words: Vec<Vec<char>> = words
            .iter()
            .take(WORDS)
            .map(|w| {
                let mut all: Vec<char> = Vec::new();
                for letter in w.chars().take(LETTERS) {
                    if letter == 'E' && all.len() > 1 && matches!(all.last(), Some('A' | 'O' | 'U'))
                    {
                        continue;
                    }
                    all.push(letter);
                }
                all
            })
            .collect();
        words.sort_unstable();
        Some(Self { words })
    }

    /// The same for all ways to write it that only differ in case, accents, order, signs and form of company.
    pub fn key(&self) -> String {
        let mut out = String::new();
        for word in &self.words {
            // No number and no other party is written with it.
            out.push(' ');
            out.extend(word);
        }
        out
    }

    /// Whether it is written in letters that go with those of the other: `Müller` and `ミュラー` cannot be compared.
    pub fn can_compare(&self, other: &Self) -> bool {
        let latin = |name: &Self| {
            let mut letters = name.words.iter().flatten();
            letters.any(char::is_ascii_alphabetic)
        };
        latin(self) == latin(other)
    }

    /// Whether they have a word in common that is not a short one.
    pub fn shares_word(&self, other: &Self) -> bool {
        let long = |w: &&Vec<char>| w.len() > 3 || w.iter().any(|c| *c > '\u{2E80}');
        let mut mine = self.words.iter().filter(long);
        mine.any(|w| other.words.binary_search(w).is_ok())
    }

    /// How alike, of 100.
    pub fn alike(&self, other: &Self) -> u8 {
        if self == other {
            return 100;
        }
        let (short, long) = if self.words.len() <= other.words.len() {
            (self, other)
        } else {
            (other, self)
        };
        // Each word of the one with fewer of them, with the one that is most like it.
        let mut free: Vec<bool> = vec![true; long.words.len()];
        let (mut same, mut all) = (0.0, 0.0);
        for word in &short.words {
            let mut best = (0.0, 0);
            for (n, other) in long.words.iter().enumerate() {
                if free.get(n) == Some(&true) {
                    let how = words(word, other);
                    if how > best.0 {
                        best = (how, n);
                    }
                }
            }
            if let (true, Some(place)) = (best.0 > 0.0, free.get_mut(best.1)) {
                *place = false;
            }
            // A long word says more than a short one.
            let weight = (word.len() as f32).max(2.0);
            same += best.0 * weight;
            all += weight;
        }
        // What only one of them has counts a third: names are cut off, and branches put behind them.
        let rest: usize = long
            .words
            .iter()
            .zip(&free)
            .filter(|(_, f)| **f)
            .map(|(w, _)| w.len())
            .sum();
        all += rest as f32 / 3.0;
        if all == 0.0 {
            return 0;
        }
        // Alike is not the same: 100 is only for that.
        ((same / all * 100.0) as u8).min(99)
    }
}

/// How alike two words are, from 0 to 1: letters that have to be changed, put in, left out, or put the other way round.
fn words(a: &[char], b: &[char]) -> f32 {
    if a == b {
        return 1.0;
    }
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    // The first letter for the whole, a word cut off.
    if long.starts_with(short) {
        return match short.len() {
            0 => 0.0,
            1 => 0.6,
            2 => 0.7,
            3 => 0.8,
            _ => 0.92,
        };
    }
    // Of short words every letter counts.
    let most = match long.len() {
        0..=3 => return 0.0,
        4..=5 => 1,
        6..=9 => 2,
        _ => 3,
    };
    if long.len() - short.len() > most {
        return 0.0;
    }
    let apart = apart(short, long);
    if apart > most {
        return 0.0;
    }
    1.0 - apart as f32 / long.len() as f32
}

fn apart(a: &[char], b: &[char]) -> usize {
    let mut rows = [[0_usize; LETTERS + 1]; 3];
    let at = |row: &[usize; LETTERS + 1], n: usize| row.get(n).copied().unwrap_or(usize::MAX / 2);
    if let Some(row) = rows.first_mut() {
        row.iter_mut().enumerate().for_each(|(n, r)| *r = n);
    }
    for (i, x) in a.iter().enumerate() {
        let [last, now, before] = &mut rows;
        // `last` is the row above, `before` the one above that.
        if let Some(first) = now.first_mut() {
            *first = i + 1;
        }
        for (j, y) in b.iter().enumerate() {
            let mut best = (at(last, j) + usize::from(x != y))
                .min(at(last, j + 1) + 1)
                .min(at(now, j) + 1);
            let turned = i > 0 && j > 0 && a.get(i - 1) == Some(y) && b.get(j - 1) == Some(x);
            if turned {
                best = best.min(at(before, j - 1) + 1);
            }
            if let Some(place) = now.get_mut(j + 1) {
                *place = best;
            }
        }
        // Above is what was now; before is what was above.
        std::mem::swap(before, last);
        std::mem::swap(last, now);
    }
    at(&rows[0], b.len())
}

/// How alike two names are, of 100: 100 if they only differ in case, accents, the order of the words, signs, and what the company is by law, as `Miller GmbH & Co.` and `MILLER GMBH`; from 85 on they are probably meant to be the same. 0 if one of them is no name.
///
/// **It is a hint and no proof**: `Meyer` and `Meier` are alike and other people.
pub fn alike(a: &str, b: &str) -> u8 {
    match (Name::new(a), Name::new(b)) {
        (Some(a), Some(b)) => a.alike(&b),
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_forms_are_in_order() {
        assert!(FORMS.is_sorted());
    }

    #[test]
    fn letters_apart() {
        let count = |a: &str, b: &str| {
            let of = |t: &str| t.chars().collect::<Vec<_>>();
            apart(&of(a), &of(b))
        };
        // Damerau and Levenshtein's distance, neighbours changed once: by hand.
        for (a, b, wanted) in [
            ("KITTEN", "SITTING", 3),
            ("CA", "AC", 1),
            ("ABCD", "ABCD", 0),
            ("", "ABC", 3),
            ("MAIER", "MEIER", 1),
            ("SCHMIDT", "SCHMITD", 1),
            ("ABCDEF", "BADCFE", 3),
        ] {
            assert_eq!(count(a, b), wanted, "{a} {b}");
        }
    }
}
