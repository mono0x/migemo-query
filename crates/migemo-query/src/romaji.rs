//! ローマ字からひらがなへの変換
//!
//! 日本語IMEで一般的なつづりを、子音ごとの段の表と、促音・撥音の規則で表す。

use std::sync::LazyLock;

/// ローマ字をひらがなに変換する。末尾が入力の途中なら、続きうる読みをすべて返す
pub fn to_hiragana(romaji: &str) -> Vec<String> {
    let mut kana = String::new();
    let mut rest = romaji;
    while let Some(first) = rest.chars().next() {
        let after_first = &rest[first.len_utf8()..];
        if starts_with_sokuon(rest) {
            kana.push('っ');
            rest = after_first;
            continue;
        }
        let mut endings = completions(rest, !kana.ends_with('っ'));
        if !endings.is_empty() {
            for ending in &mut endings {
                ending.insert_str(0, &kana);
            }
            return endings;
        }
        if let Some((syllable, consumed)) = leading_syllable(rest) {
            kana.push_str(syllable);
            rest = &rest[consumed..];
        } else {
            kana.push(first);
            rest = after_first;
        }
    }
    vec![kana]
}

/// 「kk」や「tch」のように、先頭の子音が「っ」になるか
fn starts_with_sokuon(romaji: &str) -> bool {
    match romaji.as_bytes() {
        [first, second, ..] => (first == second && is_consonant(*first)) || romaji.starts_with("tc"),
        _ => false,
    }
}

/// 「ん」になるnは、重ねても「っ」にならないので除く
fn is_consonant(byte: u8) -> bool {
    byte.is_ascii_lowercase() && !b"aiueon".contains(&byte)
}

/// 入力の途中なら、続きを補った読みをすべて返す。途中でなければ空を返す
fn completions(romaji: &str, allows_sokuon: bool) -> Vec<String> {
    if !syllables(romaji).any(|(key, _)| key.len() > romaji.len() && key.starts_with(romaji)) {
        return Vec::new();
    }
    let continued = || {
        syllables(romaji)
            .filter(|(key, _)| key.starts_with(romaji))
            .map(|(_, kana)| kana)
    };
    let mut endings: Vec<String> = continued().map(str::to_string).collect();
    if romaji == "n" {
        endings.push("ん".to_string());
    }
    // 「gak」から「がっこう」も探せるように、次に同じ子音を重ねた場合も含める
    if allows_sokuon
        && let [byte] = romaji.as_bytes()
        && is_consonant(*byte)
    {
        endings.extend(continued().map(|kana| format!("っ{kana}")));
    }
    endings.sort_unstable();
    endings.dedup();
    endings
}

/// 先頭の音のかなと、使った文字数を返す
fn leading_syllable(romaji: &str) -> Option<(&'static str, usize)> {
    let longest = syllables(romaji)
        .filter(|(key, _)| romaji.starts_with(key))
        .max_by_key(|(key, _)| key.len())
        .map(|(key, kana)| (kana, key.len()));
    longest.or_else(|| romaji.starts_with('n').then_some(("ん", 1)))
}

fn syllables(romaji: &str) -> impl Iterator<Item = (&'static str, &'static str)> {
    debug_assert!(!romaji.is_empty());
    type Row = Vec<(String, &'static str)>;
    static SYLLABLES: LazyLock<[Row; 256]> = LazyLock::new(|| {
        let rows = ROWS.iter().flat_map(|(consonant, row)| {
            "aiueo"
                .chars()
                .zip(row)
                .filter(|(_, kana)| !kana.is_empty())
                .map(move |(vowel, &kana)| (format!("{consonant}{vowel}"), kana))
        });
        let mut table = std::array::from_fn(|_| Vec::new());
        for (key, kana) in rows.chain(OTHERS.iter().map(|&(key, kana)| (key.to_string(), kana))) {
            table[key.as_bytes()[0] as usize].push((key, kana));
        }
        table
    });
    SYLLABLES[romaji.as_bytes()[0] as usize]
        .iter()
        .map(|(key, kana)| (key.as_str(), *kana))
}

/// 子音と、それにa、i、u、e、oを続けたときのかな。空文字列は対応する音がないことを表す
#[rustfmt::skip]
const ROWS: &[(&str, [&str; 5])] = &[
    ("",   ["あ", "い", "う", "え", "お"]),
    ("k",  ["か", "き", "く", "け", "こ"]),
    ("s",  ["さ", "し", "す", "せ", "そ"]),
    ("t",  ["た", "ち", "つ", "て", "と"]),
    ("n",  ["な", "に", "ぬ", "ね", "の"]),
    ("h",  ["は", "ひ", "ふ", "へ", "ほ"]),
    ("m",  ["ま", "み", "む", "め", "も"]),
    ("y",  ["や", "", "ゆ", "いぇ", "よ"]),
    ("r",  ["ら", "り", "る", "れ", "ろ"]),
    ("w",  ["わ", "うぃ", "う", "うぇ", "を"]),
    ("g",  ["が", "ぎ", "ぐ", "げ", "ご"]),
    ("z",  ["ざ", "じ", "ず", "ぜ", "ぞ"]),
    ("d",  ["だ", "ぢ", "づ", "で", "ど"]),
    ("b",  ["ば", "び", "ぶ", "べ", "ぼ"]),
    ("p",  ["ぱ", "ぴ", "ぷ", "ぺ", "ぽ"]),
    ("c",  ["か", "し", "く", "せ", "こ"]),
    ("f",  ["ふぁ", "ふぃ", "ふ", "ふぇ", "ふぉ"]),
    ("j",  ["じゃ", "じ", "じゅ", "じぇ", "じょ"]),
    ("q",  ["くぁ", "くぃ", "く", "くぇ", "くぉ"]),
    ("v",  ["ゔぁ", "ゔぃ", "ゔ", "ゔぇ", "ゔぉ"]),
    ("ky", ["きゃ", "きぃ", "きゅ", "きぇ", "きょ"]),
    ("sy", ["しゃ", "しぃ", "しゅ", "しぇ", "しょ"]),
    ("sh", ["しゃ", "し", "しゅ", "しぇ", "しょ"]),
    ("ty", ["ちゃ", "ちぃ", "ちゅ", "ちぇ", "ちょ"]),
    ("ch", ["ちゃ", "ち", "ちゅ", "ちぇ", "ちょ"]),
    ("cy", ["ちゃ", "ちぃ", "ちゅ", "ちぇ", "ちょ"]),
    ("ny", ["にゃ", "にぃ", "にゅ", "にぇ", "にょ"]),
    ("hy", ["ひゃ", "ひぃ", "ひゅ", "ひぇ", "ひょ"]),
    ("my", ["みゃ", "みぃ", "みゅ", "みぇ", "みょ"]),
    ("ry", ["りゃ", "りぃ", "りゅ", "りぇ", "りょ"]),
    ("gy", ["ぎゃ", "ぎぃ", "ぎゅ", "ぎぇ", "ぎょ"]),
    ("zy", ["じゃ", "じぃ", "じゅ", "じぇ", "じょ"]),
    ("jy", ["じゃ", "じぃ", "じゅ", "じぇ", "じょ"]),
    ("dy", ["ぢゃ", "ぢぃ", "ぢゅ", "ぢぇ", "ぢょ"]),
    ("by", ["びゃ", "びぃ", "びゅ", "びぇ", "びょ"]),
    ("py", ["ぴゃ", "ぴぃ", "ぴゅ", "ぴぇ", "ぴょ"]),
    ("fy", ["ふゃ", "ふぃ", "ふゅ", "ふぇ", "ふょ"]),
    ("vy", ["ゔゃ", "ゔぃ", "ゔゅ", "ゔぇ", "ゔょ"]),
    ("ts", ["つぁ", "つぃ", "つ", "つぇ", "つぉ"]),
    ("th", ["てゃ", "てぃ", "てゅ", "てぇ", "てょ"]),
    ("dh", ["でゃ", "でぃ", "でゅ", "でぇ", "でょ"]),
    ("tw", ["とぁ", "とぃ", "とぅ", "とぇ", "とぉ"]),
    ("dw", ["どぁ", "どぃ", "どぅ", "どぇ", "どぉ"]),
    ("kw", ["くぁ", "くぃ", "くぅ", "くぇ", "くぉ"]),
    ("gw", ["ぐぁ", "ぐぃ", "ぐぅ", "ぐぇ", "ぐぉ"]),
    ("sw", ["すぁ", "すぃ", "すぅ", "すぇ", "すぉ"]),
    ("wh", ["うぁ", "うぃ", "う", "うぇ", "うぉ"]),
    ("wy", ["", "ゐ", "", "ゑ", ""]),
    ("x",  ["ぁ", "ぃ", "ぅ", "ぇ", "ぉ"]),
    ("l",  ["ぁ", "ぃ", "ぅ", "ぇ", "ぉ"]),
    ("xy", ["ゃ", "ぃ", "ゅ", "ぇ", "ょ"]),
    ("ly", ["ゃ", "ぃ", "ゅ", "ぇ", "ょ"]),
    ("xt", ["", "", "っ", "", ""]),
    ("lt", ["", "", "っ", "", ""]),
    ("xts", ["", "", "っ", "", ""]),
    ("lts", ["", "", "っ", "", ""]),
    ("xk", ["ゕ", "", "", "ゖ", ""]),
    ("lk", ["ゕ", "", "", "ゖ", ""]),
    ("xw", ["ゎ", "", "", "", ""]),
    ("lw", ["ゎ", "", "", "", ""]),
];

#[rustfmt::skip]
const OTHERS: &[(&str, &str)] = &[
    ("nn", "ん"), ("n'", "ん"), ("xn", "ん"),
    ("-", "ー"), ("~", "〜"), (",", "、"), (".", "。"), ("[", "「"), ("]", "」"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convert_complete_romaji() {
        for (romaji, hiragana) in [
            ("", ""),
            ("nihongo", "にほんご"),
            ("hon'ya", "ほんや"),
            ("zannnenn", "ざんねん"),
            ("zasshi", "ざっし"),
            ("matcha", "まっちゃ"),
            ("ra-menn", "らーめん"),
            ("paxthi", "ぱxてぃ"),
            ("漢ji", "漢じ"),
        ] {
            assert_eq!(to_hiragana(romaji), [hiragana], "{romaji}");
        }
    }

    #[test]
    fn complete_partial_romaji() {
        assert_eq!(to_hiragana("ry"), ["りぃ", "りぇ", "りゃ", "りゅ", "りょ"]);
        assert_eq!(to_hiragana("shupp").len(), 10);
        let contains = |romaji, hiragana: &str| to_hiragana(romaji).iter().any(|reading| reading == hiragana);
        assert!(contains("gak", "がく"));
        assert!(contains("gak", "がっこ"));
        assert!(contains("matc", "まっち"));
        assert!(contains("hon", "ほん"));
        assert!(contains("hon", "ほの"));
    }
}
