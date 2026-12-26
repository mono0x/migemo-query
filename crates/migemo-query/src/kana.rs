//! ひらがな、カタカナ、全角、半角の表記の変換

use std::sync::LazyLock;

pub fn to_katakana(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            'ぁ'..='ゖ' => shift(c, 0x60),
            _ => c,
        })
        .collect()
}

pub fn to_fullwidth_ascii(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '!'..='~' => shift(c, 0xFEE0),
            _ => c,
        })
        .collect()
}

pub fn to_halfwidth(text: &str) -> String {
    // U+FF61からU+FF9Fまでの半角文字に、この順で対応する
    const FULLWIDTH: &str = "。「」、・ヲァィゥェォャュョッーアイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワン゛゜";
    static HALFWIDTH: LazyLock<[Option<char>; 256]> = LazyLock::new(|| {
        let mut table = [None; 256];
        for (full, half) in FULLWIDTH.chars().zip('｡'..='ﾟ') {
            table[full as usize - 0x3000] = Some(half);
        }
        table
    });
    let halfwidth = |c: char| HALFWIDTH.get((c as usize).wrapping_sub(0x3000)).copied().flatten();
    let mut result = String::new();
    for c in text.chars() {
        if let '！'..='～' = c {
            result.push(shift(c, -0xFEE0));
        } else if let Some(half) = halfwidth(c) {
            result.push(half);
        } else if c == 'ヴ' {
            result.push_str("ｳﾞ");
        } else if let 'ガ'..='ポ' = c {
            // 濁音は清音の1つ後、半濁音は2つ後に並ぶ
            let (base, mark) = match halfwidth(shift(c, -1)) {
                Some(half) => (Some(half), 'ﾞ'),
                None => (halfwidth(shift(c, -2)), 'ﾟ'),
            };
            result.extend(base);
            result.push(mark);
        } else {
            result.push(c);
        }
    }
    result
}

fn shift(c: char, offset: i32) -> char {
    c.to_u32_offset(offset)
}

trait Offset {
    fn to_u32_offset(self, offset: i32) -> char;
}

impl Offset for char {
    fn to_u32_offset(self, offset: i32) -> char {
        (self as u32)
            .checked_add_signed(offset)
            .and_then(char::from_u32)
            .unwrap_or(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convert_between_forms() {
        assert_eq!(to_katakana("けんさくー"), "ケンサクー");
        assert_eq!(to_fullwidth_ascii("Abc-1"), "Ａｂｃ－１");
        assert_eq!(to_halfwidth("Ａ１。"), "A1｡");
        assert_eq!(to_halfwidth("ガヂヅドバパボポヴッー"), "ｶﾞﾁﾞﾂﾞﾄﾞﾊﾞﾊﾟﾎﾞﾎﾟｳﾞｯｰ");
    }
}
