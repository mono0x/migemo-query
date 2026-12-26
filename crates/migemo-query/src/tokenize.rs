/// 入力を、別々に展開する語に区切る
///
/// 空白に加えて、文字の種類が変わる位置でも区切る。`toukyouEki`のように大文字で始めた語も分かれる。
pub fn tokenize(input: &str) -> impl Iterator<Item = &str> {
    input.split_whitespace().flat_map(|mut word| {
        std::iter::from_fn(move || {
            let (token, rest) = word.split_at(token_len(word));
            word = rest;
            (!token.is_empty()).then_some(token)
        })
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Upper,
    Lower,
    Digit,
    Other,
}

fn token_len(word: &str) -> usize {
    let mut current = None;
    for (i, c) in word.char_indices() {
        let kind = match c {
            // 長音の「-」と「ん」を区切る「'」は、前の語の続きとして扱う
            '-' | '\'' => current.unwrap_or(Kind::Lower),
            'A'..='Z' => Kind::Upper,
            'a'..='z' => Kind::Lower,
            '0'..='9' => Kind::Digit,
            _ => Kind::Other,
        };
        let is_capitalized = i == 1 && current == Some(Kind::Upper) && kind == Kind::Lower;
        if current.is_some_and(|current| current != kind) && !is_capitalized {
            return i;
        }
        current = Some(kind);
    }
    word.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_where_character_kind_changes() {
        for (input, tokens) in [
            (" \n", &[] as &[&str]),
            ("eki mae", &["eki", "mae"]),
            ("KaigiShiryou", &["Kaigi", "Shiryou"]),
            ("PDFshiryou", &["PDF", "shiryou"]),
            ("kaigi2026", &["kaigi", "2026"]),
            ("会議shiryou.pdf", &["会議", "shiryou", ".", "pdf"]),
            ("RA-MENya", &["RA-MEN", "ya"]),
            ("hon'ya", &["hon'ya"]),
        ] {
            assert_eq!(tokenize(input).collect::<Vec<_>>(), tokens, "{input}");
        }
    }
}
