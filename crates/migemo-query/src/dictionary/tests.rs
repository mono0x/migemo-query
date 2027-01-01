use super::*;
use crate::RegexSyntax;

fn build(entries: &[(&str, &[&str])]) -> Vec<u8> {
    let pairs = entries
        .iter()
        .flat_map(|&(reading, words)| words.iter().map(move |word| (reading, word)));
    let mut bytes = Vec::new();
    migemo_query_builder::write_dictionary(&mut bytes, pairs).unwrap();
    bytes
}

fn sample() -> Vec<u8> {
    build(&[
        ("けんさ", &["検査"]),
        ("けんさく", &["検索", "研削"]),
        ("けんさくまど", &["検索窓"]),
        ("こーひー", &["珈琲"]),
        ("とうきょう", &["東京"]),
        ("とうきょうと", &["東京都"]),
        ("えき", &["駅"]),
        ("しかる", &["𠮟る"]),
        ("し", &["詩"]),
        ("しじん", &["詩人"]),
        ("dos", &["ドス"]),
        ("あい", &["AI"]),
    ])
}

fn find<'t>(input: &str, text: &'t str) -> Vec<&'t str> {
    let dictionary = Dictionary::from_bytes(&sample()).unwrap();
    dictionary
        .query(input)
        .find_iter(text)
        .map(|range| &text[range])
        .collect()
}

#[test]
fn find_words_and_spellings() {
    assert_eq!(
        find(
            "kensaku",
            "検査と検索窓、けんさく、ケンサク、ｹﾝｻｸ、kensaku、ｋｅｎｓａｋｕ、研削"
        ),
        [
            "検索",
            "けんさく",
            "ケンサク",
            "ｹﾝｻｸ",
            "kensaku",
            "ｋｅｎｓａｋｕ",
            "研削"
        ]
    );
    assert_eq!(find("ko-hi-", "珈琲とコーヒー"), ["珈琲", "コーヒー"]);
    assert_eq!(find("DOS", "ドス"), ["ドス"]);
    assert_eq!(find("あい", "AIとai"), ["AI"]);
    assert_eq!(find("sikaru", "𠮟る"), ["𠮟る"]);
}

#[test]
fn find_from_partial_input() {
    assert_eq!(find("kens", "検査、検索、けんし"), ["検査", "検索", "けんし"]);
}

#[test]
fn shorter_words_are_kept_after_longer_ones() {
    assert_eq!(find("sh", "し、詩、詩人、しゃ"), ["し", "詩", "詩", "し"]);
}

#[test]
fn find_consecutive_tokens() {
    assert_eq!(find("toukyouEki", "東京と駅、東京駅、東京都駅"), ["東京駅", "東京都駅"]);
    assert_eq!(find("東京eki", "東京駅"), ["東京駅"]);
    assert_eq!(find("kensa2026", "検査2026"), ["検査2026"]);
}

#[test]
fn select_by_total_length_across_token_boundaries() {
    let dictionary = Dictionary::from_bytes(&build(&[("あ", &["甲", "甲乙"]), ("い", &["乙丙丁", "丙"])])).unwrap();
    for (input, text) in [("a i", "甲乙丙丁"), ("x a i", "x甲乙丙丁")] {
        let shortest = dictionary.query(input).find(text).unwrap();
        let longest = dictionary.query_longest(input).find(text).unwrap();
        assert_eq!(&text[shortest], text.strip_suffix('丁').unwrap());
        assert_eq!(&text[longest], text);
    }
}

#[test]
fn empty_input_matches_nothing() {
    assert!(find("", "検索").is_empty());
    assert!(find(" ", "検索").is_empty());
}

#[test]
fn regex_matches_the_same_text() {
    let dictionary = Dictionary::from_bytes(&sample()).unwrap();
    let text = "検査2026、検索窓、東京駅、東京都駅、𠮟る、詩人、し、ｹﾝｻｸ、a.b、C++、[x]、-";
    for input in [
        "k",
        "kensaku",
        "kensa2026",
        "sh",
        "sikaru",
        "toukyouEki",
        "a.b",
        "axb",
        "C++",
        "[x]",
        "-",
        "",
        " ",
    ] {
        let query = dictionary.query(input);
        let regex = regex::Regex::new(&query.to_regex(RegexSyntax::Perl)).unwrap();
        let expected: Vec<_> = query.find_iter(text).collect();
        assert_eq!(
            regex.find_iter(text).map(|m| m.range()).collect::<Vec<_>>(),
            expected,
            "{input}"
        );
    }
}

#[test]
fn regex_matches_ascii_punctuation_literally() {
    let dictionary = Dictionary::from_bytes(&sample()).unwrap();
    let text: String = ('!'..='~').filter(char::is_ascii_punctuation).collect();
    for (start, c) in text.char_indices() {
        let query = dictionary.query(&c.to_string());
        let regex = regex::Regex::new(&query.to_regex(RegexSyntax::Perl)).unwrap();
        let expected = std::iter::once(start..start + 1);
        assert!(query.find_iter(&text).eq(expected.clone()), "{c}");
        assert!(regex.find_iter(&text).map(|m| m.range()).eq(expected), "{c}");
    }
}

#[test]
fn regex_shares_common_prefixes() {
    let dictionary = Dictionary::from_bytes(&sample()).unwrap();
    assert_eq!(
        dictionary.query("kensa").to_regex(RegexSyntax::Perl),
        "(?:kensa|けんさ|ケンサ|検[査索]|研削|ｋｅｎｓａ|ｹﾝｻ)"
    );
    let long = "x".repeat(200_000);
    assert!(dictionary.query(&long).to_regex(RegexSyntax::Perl).contains(&long));
}

#[test]
fn longest_matches_start_at_the_same_positions() {
    let dictionary = Dictionary::from_bytes(&sample()).unwrap();
    let text = "詩人と詩、検索窓、検索、東京都駅、東京都";
    for (input, expected) in [
        ("sh", &["詩人", "詩"] as &[&str]),
        ("kensaku", &["検索窓", "検索"]),
        ("toukyou", &["東京都", "東京都"]),
        ("toukyouEki", &["東京都駅"]),
    ] {
        let query = dictionary.query_longest(input);
        let ranges: Vec<_> = query.find_iter(text).collect();
        assert_eq!(
            ranges.iter().map(|range| &text[range.clone()]).collect::<Vec<_>>(),
            expected
        );
        let starts = |ranges: &[Range<usize>]| ranges.iter().map(|range| range.start).collect::<Vec<_>>();
        assert_eq!(
            starts(&ranges),
            starts(&dictionary.query(input).find_iter(text).collect::<Vec<_>>())
        );
        let regex = regex::Regex::new(&query.to_regex(RegexSyntax::Perl)).unwrap();
        assert_eq!(regex.find_iter(text).map(|m| m.range()).collect::<Vec<_>>(), ranges);
    }
}

/// SIMDでまとめて調べる範囲の境目と末尾の、どこに一致があっても見つける
#[test]
fn find_at_any_offset() {
    let dictionary = Dictionary::from_bytes(&sample()).unwrap();
    for (input, word) in [("kensaku", "検索"), ("toukyouEki", "東京都駅"), ("x", "x")] {
        let query = dictionary.query(input);
        for padding in ["a", "é", "検", "𠮷"] {
            for before in 0..40 {
                for after in [0, 1, 20] {
                    let start = padding.repeat(before);
                    let text = format!("{start}{word}{}{word}", padding.repeat(after));
                    let first = start.len()..start.len() + word.len();
                    let second = text.len() - word.len()..text.len();
                    assert_eq!(query.find_iter(&text).collect::<Vec<_>>(), [first, second], "{text}");
                }
            }
        }
    }
}

#[test]
fn normalize_candidates() {
    let bytes = build(&[
        ("いーめーる", &["Eメール"]),
        ("えき", &["駅"]),
        ("えん", &["円", "N", "Ｎ"]),
        ("とうきょう", &["東京"]),
    ]);
    let dictionary = Dictionary::from_bytes(&bytes)
        .unwrap()
        .with_normalizer(|text| text.to_lowercase().into());
    let find = |input, text| dictionary.query(input).find(text).map(|range| &text[range]);
    assert_eq!(find("i-me-ru", "eメール"), Some("eメール"));
    assert_eq!(find("PDF", "a.pdf"), Some("pdf"));
    assert_eq!(find("toukyouEki", "東京駅"), Some("東京駅"));
    assert_eq!(find("toukyouEki", "東京eki"), Some("東京eki"));
    assert_eq!(find("en", "n.txt"), Some("n"));

    let dictionary = dictionary.filter_words(|word| !word.is_ascii());
    let find = |input, text| dictionary.query(input).find(text).map(|range| &text[range]);
    assert_eq!(find("en", "n.txt"), None);
    assert_eq!(find("en", "ｎ"), Some("ｎ"));
    assert_eq!(find("en", "円"), Some("円"));
    assert_eq!(find("en", "en"), Some("en"));
    assert_eq!(find("toukyou", "東京"), Some("東京"));
}

#[test]
fn regex_syntax_for_editors() {
    let dictionary = Dictionary::from_bytes(&sample()).unwrap();
    let regex = |input, syntax| dictionary.query(input).to_regex(syntax);
    assert_eq!(
        regex("kensa", RegexSyntax::Vim),
        r"\%(kensa\|けんさ\|ケンサ\|検[査索]\|研削\|ｋｅｎｓａ\|ｹﾝｻ\)"
    );
    assert_eq!(
        regex("kensa", RegexSyntax::Emacs),
        r"\(?:kensa\|けんさ\|ケンサ\|検[査索]\|研削\|ｋｅｎｓａ\|ｹﾝｻ\)"
    );
    assert!(regex("toukyouEki", RegexSyntax::Vim).contains(r"東京\%(\|都\)"));
    assert!(regex("toukyouEki", RegexSyntax::Emacs).contains(r"東京\(?:\|都\)"));
    assert_eq!(regex("(+*", RegexSyntax::Vim), r"\%((+\*\|（＋＊\)");
    assert_eq!(regex("(+*", RegexSyntax::Emacs), r"\(?:(\+\*\|（＋＊\)");
}

#[test]
fn match_characters_outside_str() {
    let dictionary = Dictionary::from_bytes(&sample()).unwrap();
    let pieces = ["全文検", "索する"];
    let chars = pieces.iter().flat_map(|piece| piece.chars());
    let query = dictionary.query("kensaku");
    assert!(query.match_prefix(chars.clone()).is_none());
    let rest = query.match_prefix(chars.skip(2)).unwrap();
    assert_eq!(rest.collect::<String>(), "する");
}

#[test]
fn read_legacy_latest_dictionary() {
    let mut bytes = build(&[("\\", &["円"]), ("ー", &["長音"]), ("こーひー", &["珈琲"])]);
    let label_count = u32::from_be_bytes(bytes[..4].try_into().unwrap()) as usize;
    for label in &mut bytes[4..4 + label_count] {
        if *label == 0xF7 {
            *label = b'\\';
        }
    }
    // 比較用に末尾の 0 を除いた辞書でも、長音符の格納方法は変わらない。
    let trimmed = Dictionary::from_bytes(&bytes).unwrap();
    assert!(trimmed.query("ko-hi-").is_match("珈琲"));

    let count = bytes.len() - 4 * (1 + 3);
    bytes[count..count + 4].copy_from_slice(&4u32.to_be_bytes());
    bytes.extend(0u32.to_be_bytes());

    let dictionary = Dictionary::from_bytes(&bytes).unwrap();
    assert!(dictionary.query("ko-hi-").is_match("珈琲"));
    assert!(dictionary.query("\\").is_match("円"));
    assert!(dictionary.query("ー").is_match("長音"));
}

#[test]
fn keep_literal_backslash_after_kana() {
    let bytes = build(&[("こ\\", &["記号"]), ("こー", &["長音"])]);
    let dictionary = Dictionary::from_bytes(&bytes).unwrap();
    assert!(dictionary.query("こ\\").is_match("記号"));
    assert!(!dictionary.query("こー").is_match("記号"));
}

#[test]
fn reject_invalid_word_nodes() {
    let mut bytes = build(&[("あ", &["亜"])]);
    let count = bytes.len() - 8;
    for nodes in [&[][..], &[0], &[2, 2], &[2, 0, 0], &[0, 0]] {
        bytes.truncate(count);
        bytes.extend((nodes.len() as u32).to_be_bytes());
        bytes.extend(nodes.iter().copied().flat_map(u32::to_be_bytes));
        assert!(Dictionary::from_bytes(&bytes).is_err(), "{nodes:?}");
    }
}

#[test]
fn reject_broken_dictionaries() {
    let bytes = sample();
    for len in 0..bytes.len() {
        assert!(Dictionary::from_bytes(&bytes[..len]).is_err());
    }
    // 1ビットの破損は検出できないこともあるが、panicや無限ループにはならない
    for i in 0..bytes.len() * 8 {
        let mut broken = bytes.clone();
        broken[i / 8] ^= 1 << (i % 8);
        if let Ok(dictionary) = Dictionary::from_bytes(&broken) {
            dictionary.query("kensakuS").is_match("検索し");
        }
    }
}

#[test]
fn regex_with_pruned_branches_and_punctuation() {
    let bytes = build(&[("あ", &["xyz", "x", "b", ".", "cd"])]);
    let dictionary = Dictionary::from_bytes(&bytes).unwrap();
    assert_eq!(
        dictionary.query("a").to_regex(RegexSyntax::Perl),
        r"(?:[abxあアａｱ]|\.|cd)"
    );
    assert_eq!(
        dictionary.query_longest("a").to_regex(RegexSyntax::Perl),
        r"(?:[abあアａｱ]|\.|cd|x(?:yz|))"
    );
}

#[test]
fn count_ones_across_byte_and_word_boundaries() {
    for word in [0, u64::MAX, 0x0123_4567_89ab_cdef] {
        for len in 0usize..=128 {
            let bits = Bits {
                words: vec![word; len.div_ceil(64)],
                len,
            };
            let mut expected = vec![1];
            let mut count = 1;
            for bit in 0..len {
                if word >> (bit % 64) & 1 == 0 {
                    expected.push(count);
                } else {
                    count += 1;
                }
            }
            let nodes = expected.len() - 1;
            assert_eq!(count_ones_before_nodes(&bits, nodes, 1).unwrap(), expected);
            if nodes > 0 {
                assert_eq!(count_ones_before_nodes(&bits, nodes - 1, 1), Err(InvalidDictionary));
            }
            expected.push(count);
            assert_eq!(count_ones_before_nodes(&bits, nodes + 1, 1).unwrap(), expected);
        }
    }
}

#[test]
fn shared_words_and_readings_across_bitmap_boundaries() {
    let mut entries: Vec<_> = (0..130).map(|i| (format!("a{i}"), format!("語{i}"))).collect();
    entries.push(("b".into(), "語1".into()));
    entries.push(("a1".into(), "一".into()));
    let mut bytes = Vec::new();
    migemo_query_builder::write_dictionary(&mut bytes, entries).unwrap();
    let dictionary = Dictionary::from_bytes(&bytes).unwrap();
    let words = |key: &str| {
        dictionary
            .words_with_prefix(key)
            .map(|word| word.iter().collect::<String>())
            .collect::<Vec<_>>()
    };
    assert_eq!(words("b"), ["語1"]);
    assert_eq!(&words("a1")[..2], ["語1", "一"]);
    for i in 10..130 {
        assert_eq!(words(&format!("a{i}"))[0], format!("語{i}"));
    }
}
