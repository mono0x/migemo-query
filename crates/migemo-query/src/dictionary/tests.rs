use std::collections::BTreeMap;

use super::*;
use crate::RegexSyntax;

/// 木の形のビット列とラベルを、辞書と同じ幅優先の順で作る。戻り値の最後は、語ごとのノードの番号
fn build_trie(words: &[Vec<u16>]) -> (Vec<u16>, Vec<bool>, Vec<usize>) {
    let mut labels = vec![0, 0];
    let mut bits = vec![true, false];
    let mut prefixes = vec![Vec::new()];
    let mut i = 0;
    while i < prefixes.len() {
        let prefix = prefixes[i].clone();
        let mut next: Vec<u16> = words
            .iter()
            .filter(|word| word.starts_with(&prefix))
            .filter_map(|word| word.get(prefix.len()).copied())
            .collect();
        next.sort_unstable();
        next.dedup();
        for unit in next {
            labels.push(unit);
            bits.push(true);
            prefixes.push([prefix.as_slice(), &[unit]].concat());
        }
        bits.push(false);
        i += 1;
    }
    bits.pop();
    let nodes = words
        .iter()
        .map(|word| prefixes.iter().position(|prefix| prefix == word).unwrap() + 1)
        .collect();
    (labels, bits, nodes)
}

fn put_len(bytes: &mut Vec<u8>, len: usize) {
    bytes.extend((len as u32).to_be_bytes());
}

fn put_bits(bytes: &mut Vec<u8>, bits: &[bool]) {
    put_len(bytes, bits.len());
    for chunk in bits.chunks(64) {
        let word = chunk
            .iter()
            .enumerate()
            .fold(0, |word, (i, &bit)| word | u64::from(bit) << i);
        bytes.extend(word.to_be_bytes());
    }
}

fn build(entries: &[(&str, &[&str])]) -> Vec<u8> {
    let utf16 = |text: &str| text.encode_utf16().collect::<Vec<_>>();
    let keys: Vec<_> = entries.iter().map(|(key, _)| utf16(key)).collect();
    let words: Vec<_> = entries
        .iter()
        .flat_map(|(_, words)| words.iter().map(|word| utf16(word)))
        .collect();
    let (labels, shape, key_nodes) = build_trie(&keys);
    let (word_labels, word_shape, word_nodes) = build_trie(&words);
    let mut word_nodes = word_nodes.into_iter();
    let nodes: BTreeMap<usize, Vec<usize>> = key_nodes
        .into_iter()
        .zip(entries)
        .map(|(node, (_, words))| (node, word_nodes.by_ref().take(words.len()).collect()))
        .collect();

    let mut bytes = Vec::new();
    put_len(&mut bytes, labels.len());
    bytes.extend(labels.iter().map(|&label| match label {
        0x20..=0x7E | 0 => label as u8,
        0x30FC => 0xF7,
        _ => (label - 0x3040 + 0xA0) as u8,
    }));
    put_bits(&mut bytes, &shape);
    put_len(&mut bytes, word_labels.len());
    bytes.extend(word_labels.iter().flat_map(|label| label.to_be_bytes()));
    put_bits(&mut bytes, &word_shape);
    let mut mapping_bits = vec![false];
    for node in 1..labels.len() {
        mapping_bits.extend(nodes.get(&node).into_iter().flatten().map(|_| true));
        mapping_bits.push(false);
    }
    put_bits(&mut bytes, &mapping_bits[..mapping_bits.len() - 1]);
    put_len(&mut bytes, words.len());
    for node in nodes.values().flatten() {
        put_len(&mut bytes, *node);
    }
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
