use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct Dictionary(migemo_query::Dictionary);

#[wasm_bindgen]
impl Dictionary {
    /// `migemo-compact-dict`形式の辞書を読み込む
    #[wasm_bindgen(constructor)]
    pub fn new(bytes: &[u8]) -> Result<Dictionary, JsError> {
        Ok(Self(migemo_query::Dictionary::from_bytes(bytes)?))
    }

    /// 検索語を展開する
    pub fn query(&self, input: &str) -> Query {
        Query(self.0.query(input))
    }

    /// 同じ位置から始まる、最長の候補に一致する検索語に展開する
    #[wasm_bindgen(js_name = queryLongest)]
    pub fn query_longest(&self, input: &str) -> Query {
        Query(self.0.query_longest(input))
    }
}

#[wasm_bindgen]
#[derive(Clone, Copy)]
pub enum RegexSyntax {
    Perl,
    Vim,
    Emacs,
}

#[wasm_bindgen]
pub struct Query(migemo_query::Query);

#[wasm_bindgen]
impl Query {
    #[wasm_bindgen(js_name = isMatch)]
    pub fn is_match(&self, text: &str) -> bool {
        self.0.is_match(text)
    }

    /// 同じ箇所に一致する正規表現を返す。記法を省くと、`u`か`v`フラグを付けたJavaScriptで使える
    #[wasm_bindgen(js_name = toRegex)]
    pub fn to_regex(&self, syntax: Option<RegexSyntax>) -> String {
        self.0.to_regex(match syntax {
            None | Some(RegexSyntax::Perl) => migemo_query::RegexSyntax::Perl,
            Some(RegexSyntax::Vim) => migemo_query::RegexSyntax::Vim,
            Some(RegexSyntax::Emacs) => migemo_query::RegexSyntax::Emacs,
        })
    }

    /// 一致した箇所を、JavaScriptの文字列での開始位置と終了位置を交互に並べた配列で返す
    #[wasm_bindgen(js_name = findAll)]
    pub fn find_all(&self, text: &str) -> Vec<u32> {
        let mut offsets = Vec::new();
        let mut end = 0;
        let mut utf16_end = 0;
        for range in self.0.find_iter(text) {
            for position in [range.start, range.end] {
                utf16_end += text[end..position].encode_utf16().count() as u32;
                end = position;
                offsets.push(utf16_end);
            }
        }
        offsets
    }
}
