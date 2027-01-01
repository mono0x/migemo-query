use std::ops::Range;
use std::str::Chars;
#[cfg(feature = "simd")]
use std::sync::OnceLock;

#[cfg(feature = "simd")]
use crate::prefilter::Prefilter;
use crate::regex_syntax::RegexSyntax;
use crate::trie::Trie;

/// 展開済みの検索語
///
/// 大文字と小文字、全角と半角などの違いは吸収しない。区別しない場合は、照合する文字列を先に正規化し、
/// 同じ正規化を[`Dictionary::with_normalizer`](crate::Dictionary::with_normalizer)にも渡す。
#[derive(Debug, Clone)]
pub struct Query {
    /// 入力を区切った語ごとの候補。この順に続く箇所と一致する
    tokens: Vec<Trie>,
    /// 同じ位置から始まる一致のうち、最短ではなく最長のものを選ぶか
    longest: bool,
    /// 最初の語が始まりうる位置を絞り込む。使わないほうが速ければNone
    #[cfg(feature = "simd")]
    prefilter: OnceLock<Option<Prefilter>>,
}

impl Query {
    pub(crate) fn new(tokens: Vec<Trie>, longest: bool) -> Self {
        Self {
            #[cfg(feature = "simd")]
            prefilter: OnceLock::new(),
            tokens,
            longest,
        }
    }

    /// 最初に一致する箇所をバイト位置で返す
    pub fn find(&self, text: &str) -> Option<Range<usize>> {
        self.find_from(text, 0)
    }

    /// 重ならない一致箇所を先頭から順に返す
    pub fn find_iter<'q, 't>(&'q self, text: &'t str) -> FindIter<'q, 't> {
        FindIter {
            query: self,
            text,
            position: 0,
        }
    }

    pub fn is_match(&self, text: &str) -> bool {
        self.find(text).is_some()
    }

    /// charsの先頭から一致すれば、一致の直後まで進めたイテレータを返す
    ///
    /// ropeやバイト列に正規化した索引など、`&str`として連続していないデータの照合に使う。
    pub fn match_prefix<I: Iterator<Item = char> + Clone>(&self, chars: I) -> Option<I> {
        let (last, leading) = self.tokens.split_last()?;
        let (first, middle) = match leading {
            [] => return self.select(last.matches(chars)).map(|(_, rest)| rest),
            [first] => return self.match_last(last, first.matches(chars)),
            [first, middle @ ..] => (first, middle),
        };
        // 前の語の一致が長いほうだけ次の語へ続くことがあるので、終わりうる位置をすべて残す
        let mut positions: Vec<_> = first.matches(chars).collect();
        for token in middle {
            let mut next: Vec<(usize, I)> = positions
                .into_iter()
                .flat_map(|(start, chars)| token.matches(chars).map(move |(len, rest)| (start + len, rest)))
                .collect();
            next.sort_by_key(|&(position, _)| position);
            next.dedup_by_key(|&mut (position, _)| position);
            positions = next;
        }
        self.match_last(last, positions.into_iter())
    }

    fn match_last<I: Iterator<Item = char> + Clone>(
        &self,
        last: &Trie,
        starts: impl Iterator<Item = (usize, I)>,
    ) -> Option<I> {
        let ends =
            starts.filter_map(|(start, chars)| self.select(last.matches(chars)).map(|(len, rest)| (start + len, rest)));
        if self.longest {
            ends.max_by_key(|&(end, _)| end)
        } else {
            ends.min_by_key(|&(end, _)| end)
        }
        .map(|(_, rest)| rest)
    }

    /// 短い順に並んだ一致から、返すものを選ぶ
    fn select<T>(&self, mut matches: impl Iterator<Item = T>) -> Option<T> {
        if self.longest { matches.last() } else { matches.next() }
    }

    /// 同じ箇所に一致する正規表現を返す
    ///
    /// 検索語が複数の語からなる場合、一致の終わりは[`find`](Self::find)と異なることがある。
    pub fn to_regex(&self, syntax: RegexSyntax) -> String {
        if self.tokens.is_empty() {
            return syntax.never_matches().to_string();
        }
        let mut pattern = String::new();
        for token in &self.tokens {
            syntax.write(token, self.longest, &mut pattern);
        }
        pattern
    }

    fn find_from(&self, text: &str, from: usize) -> Option<Range<usize>> {
        #[cfg(feature = "simd")]
        if text.len() - from >= Prefilter::MIN_LEN
            && let Some(prefilter) = self
                .prefilter
                .get_or_init(|| self.tokens.first().and_then(Prefilter::new))
        {
            return match prefilter.find(text, from, |start| self.match_at(text, text[start..].chars())) {
                Ok(found) => Some(found),
                Err(rest) => self.find_by_char(text, rest),
            };
        }
        self.find_by_char(text, from)
    }

    fn find_by_char(&self, text: &str, from: usize) -> Option<Range<usize>> {
        let first = self.tokens.first()?;
        let mut chars = text[from..].chars();
        loop {
            let start = chars.clone();
            if first.may_start_with(chars.next()?)
                && let Some(range) = self.match_at(text, start)
            {
                return Some(range);
            }
        }
    }

    /// textの末尾まで続くcharsの先頭から一致すれば、text内の範囲を返す
    fn match_at(&self, text: &str, chars: Chars) -> Option<Range<usize>> {
        let start = text.len() - chars.as_str().len();
        let rest = self.match_prefix(chars)?;
        Some(start..text.len() - rest.as_str().len())
    }
}

/// [`Query::find_iter`]が返すイテレータ
#[derive(Debug, Clone)]
pub struct FindIter<'q, 't> {
    query: &'q Query,
    text: &'t str,
    position: usize,
}

impl Iterator for FindIter<'_, '_> {
    type Item = Range<usize>;

    fn next(&mut self) -> Option<Range<usize>> {
        let found = self.query.find_from(self.text, self.position)?;
        self.position = found.end;
        Some(found)
    }
}

#[cfg(all(test, feature = "simd"))]
mod tests {
    use super::*;

    #[test]
    fn scan_matches_scalar_at_window_boundaries() {
        for word in ["a", "ab", "abc", "abcde", "abcdef", "もも", "𠮷野"] {
            let mut trie = Trie::new(true);
            trie.insert(word.chars());
            let query = Query::new(vec![trie], false);
            for len in 16..=70 {
                for start in 0..=len - word.len() {
                    let text = format!("{}{word}{}", "x".repeat(start), "x".repeat(len - start - word.len()));
                    assert_eq!(query.find(&text), query.find_by_char(&text, 0), "{text}");
                }
            }
        }
    }

    #[test]
    fn scan_mixed_text_with_overlapping_candidates() {
        let mut trie = Trie::new(false);
        for word in ["もも", "もも色", "𠮷野", "abcdefg"] {
            trie.insert(word.chars());
        }
        let query = Query::new(vec![trie], true);
        let text = "らりるれろもも色もも𠮷野abcdefg".repeat(5) + &"もらもり".repeat(10);
        for (from, _) in text.char_indices() {
            assert_eq!(query.find_from(&text, from), query.find_by_char(&text, from));
        }
        #[cfg(target_arch = "aarch64")]
        assert!(query.prefilter.get().unwrap().is_some());
    }

    #[test]
    fn scan_matches_scalar_when_prefixes_share_groups() {
        let words: Vec<_> = (0..32).map(|i| format!("{i:02}")).collect();
        for count in 9..=words.len() {
            let mut trie = Trie::new(true);
            for word in &words[..count] {
                trie.insert(word.chars());
            }
            let query = Query::new(vec![trie], false);
            for (start, word) in words[..count].iter().enumerate() {
                let text = format!("{}{word}{}", "x".repeat(start), "x".repeat(32));
                assert_eq!(
                    query.find(&text),
                    query.find_by_char(&text, 0),
                    "count={count}, word={word}"
                );
            }
            #[cfg(target_arch = "aarch64")]
            assert!(query.prefilter.get().unwrap().is_some());
        }
    }

    #[test]
    fn scan_many_words_with_a_common_first_character() {
        let mut trie = Trie::new(true);
        for c in 'ぁ'..='ん' {
            trie.insert(['朝', c].into_iter());
        }
        let query = Query::new(vec![trie], false);
        let text = format!("{}朝ん{}", "朝日".repeat(10), "𠮷".repeat(10));
        assert_eq!(query.find(&text), Some(60..66));
    }
}
