use std::borrow::Cow;
use std::error::Error;
use std::fmt;
use std::ops::Range;

use crate::query::Query;
use crate::trie::Trie;
use crate::{kana, romaji, tokenize::tokenize};

/// 読みから単語を求める辞書
///
/// ファイルでは圧縮されているトライと単語を、読み込み時に配列へ展開して持つ。
/// ノードの番号は根を1とし、浅い順、同じ深さでは左から順に付く。
#[derive(Debug)]
pub struct Dictionary {
    /// ノードに対応する読みの文字
    labels: Vec<u16>,
    /// ノードxの子は`first_child[x]..first_child[x + 1]`
    first_child: Vec<u32>,
    /// ノードxの単語は`first_word[x]..first_word[x + 1]`
    first_word: Vec<u32>,
    /// 単語iは`words[word_starts[i]..word_starts[i + 1]]`
    word_starts: Vec<u32>,
    words: Vec<char>,
    normalize: Normalizer,
}

type Normalizer = fn(&str) -> Cow<'_, str>;

/// 辞書の形式が正しくない
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidDictionary;

impl fmt::Display for InvalidDictionary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid Migemo dictionary")
    }
}

impl Error for InvalidDictionary {}

impl Dictionary {
    /// `migemo-compact-dict`形式の辞書を読み込む
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, InvalidDictionary> {
        let mut reader = Reader(bytes);
        let mut labels = reader.array(|[byte]| decode_label(byte))?;
        let first_child = first_children(&reader.bits()?, labels.len())?;
        restore_long_vowels(&mut labels, &first_child);
        let word_labels = reader.array(u16::from_be_bytes)?;
        let word_parents = parents(&first_children(&reader.bits()?, word_labels.len())?);
        let first_word = count_ones_before_nodes(&reader.bits()?, labels.len(), 0)?;
        let mut word_nodes = reader.array(u32::from_be_bytes)?;
        if !reader.0.is_empty() {
            return Err(InvalidDictionary);
        }
        let word_count = first_word[labels.len()] as usize;
        if word_nodes.len() != word_count {
            // migemo-compact-dict-latest v0.2 の配列末尾には、対応表から参照されない 0 が1件ある。
            if word_nodes.get(word_count..) != Some(&[0]) {
                return Err(InvalidDictionary);
            }
            word_nodes.pop();
        }

        let mut word_starts = Vec::with_capacity(word_nodes.len() + 1);
        let mut words = Vec::new();
        let mut utf16 = Vec::new();
        word_starts.push(0);
        for node in word_nodes {
            let mut node = node as usize;
            if node == 0 || node >= word_labels.len() {
                return Err(InvalidDictionary);
            }
            utf16.clear();
            while node > 1 {
                utf16.push(word_labels[node]);
                node = word_parents[node] as usize;
            }
            for c in char::decode_utf16(utf16.iter().rev().copied()) {
                words.push(c.map_err(|_| InvalidDictionary)?);
            }
            word_starts.push(u32::try_from(words.len()).map_err(|_| InvalidDictionary)?);
        }
        Ok(Self {
            labels,
            first_child,
            first_word,
            word_starts,
            words,
            normalize: |text| text.into(),
        })
    }

    /// 照合する文字列と同じ方法で、候補の単語を正規化する
    ///
    /// 辞書の単語はこの時点で正規化し、検索語とそのかな表記は展開時に正規化する。
    /// 検索語は正規化する前に区切るので、小文字にそろえても`toukyouEki`は2語として扱われる。
    pub fn with_normalizer(self, normalize: fn(&str) -> Cow<'_, str>) -> Self {
        let mut dictionary = self.map_words(|word| Some(normalize(word)));
        dictionary.normalize = normalize;
        dictionary
    }

    /// 条件を満たす単語だけを辞書に残す。検索語とそのかな表記は、条件によらず候補になる
    ///
    /// [`with_normalizer`](Self::with_normalizer)のあとに呼ぶと、正規化した単語で判定する。
    pub fn filter_words(self, keep: impl Fn(&str) -> bool) -> Self {
        self.map_words(|word| keep(word).then_some(word.into()))
    }

    fn map_words(mut self, map: impl Fn(&str) -> Option<Cow<'_, str>>) -> Self {
        let mut word_starts = vec![0];
        let mut words = Vec::with_capacity(self.words.len());
        let mut first_word = vec![0];
        for node in self.first_word.windows(2) {
            for word in node[0]..node[1] {
                let word: String = self.words[self.word_range(word as usize)].iter().collect();
                if let Some(mapped) = map(&word) {
                    words.extend(mapped.chars());
                    word_starts.push(u32::try_from(words.len()).expect("dictionary is too large"));
                }
            }
            first_word.push(word_starts.len() as u32 - 1);
        }
        self.word_starts = word_starts;
        self.words = words;
        self.first_word = first_word;
        self
    }

    /// 検索語を展開する。同じ位置から始まる候補のうち、最短のものに一致する
    ///
    /// 空白や大文字で区切った語は、この順に続く箇所と一致する。空の検索語はどの文字列にも一致しない。
    pub fn query(&self, input: &str) -> Query {
        self.build_query(input, false)
    }

    /// [`query`](Self::query)と同じ位置から始まる、最長の候補に一致する
    ///
    /// 「資」と「資料」の両方が候補なら、「資料」全体に一致する。
    /// 省ける候補が減って展開に時間がかかるので、一致した箇所を強調する場合などに使う。
    pub fn query_longest(&self, input: &str) -> Query {
        self.build_query(input, true)
    }

    fn build_query(&self, input: &str, longest: bool) -> Query {
        let mut tokens = tokenize(input).peekable();
        let tokens = std::iter::from_fn(|| {
            let token = tokens.next()?;
            // 最短の一致を探すなら最後の語は最短の候補だけでよいが、途中の語は長い候補のほうだけ次へ続くことがある
            Some(self.expand(token, !longest && tokens.peek().is_none()))
        });
        Query::new(tokens.collect(), longest)
    }

    fn expand(&self, token: &str, shortest_only: bool) -> Trie {
        let mut trie = Trie::new(shortest_only);
        let mut insert_text = |text: &str| trie.insert((self.normalize)(text).chars());
        insert_text(token);
        insert_text(&kana::to_fullwidth_ascii(token));
        insert_text(&kana::to_halfwidth(token));

        let lower = token.to_lowercase();
        let readings = romaji::to_hiragana(&lower);
        for reading in &readings {
            let katakana = kana::to_katakana(reading);
            insert_text(reading);
            insert_text(&katakana);
            insert_text(&kana::to_halfwidth(&katakana));
        }
        for key in readings.iter().chain((!readings.contains(&lower)).then_some(&lower)) {
            for word in self.words_with_prefix(key) {
                trie.insert(word.iter().copied());
            }
        }
        trie
    }

    /// 読みがkeyで始まる単語を、読みの短い順に列挙する
    fn words_with_prefix(&self, key: &str) -> impl Iterator<Item = &[char]> {
        let node = self.find_node(key).filter(|_| !key.is_empty());
        let level = node.map(|node| node..node + 1);
        std::iter::successors(level, |level| {
            // 同じ深さの子孫は番号が連続するので、範囲のまま次の深さへ進める
            Some(self.first_child[level.start] as usize..self.first_child[level.end] as usize)
        })
        .take_while(|level| !level.is_empty())
        .flat_map(|level| self.first_word[level.start] as usize..self.first_word[level.end] as usize)
        .map(|word| &self.words[self.word_range(word)])
    }

    fn word_range(&self, word: usize) -> Range<usize> {
        self.word_starts[word] as usize..self.word_starts[word + 1] as usize
    }

    fn find_node(&self, key: &str) -> Option<usize> {
        key.encode_utf16().try_fold(1, |node, unit| {
            let children = self.first_child[node] as usize..self.first_child[node + 1] as usize;
            let start = children.start;
            self.labels[children]
                .iter()
                .position(|&label| label == unit)
                .map(|i| start + i)
        })
    }
}

/// migemo-compact-dict-latest v0.2 では「ー」と「\」がともに 0x5C なので、根の子に 0x5C が2つある。
fn restore_long_vowels(labels: &mut [u16], first_child: &[u32]) {
    const BACKSLASH: u16 = b'\\' as u16;
    let root_children = &labels[first_child[1] as usize..first_child[2] as usize];
    if root_children.iter().filter(|&&label| label == BACKSLASH).count() != 2 {
        return;
    }
    // かなに続く場合や、兄弟の文字コード順が崩れる場合だけ「ー」に戻す。
    for (parent, range) in first_child.windows(2).enumerate() {
        let start = range[0] as usize;
        for node in start..range[1] as usize {
            if labels[node] == BACKSLASH
                && (labels[parent] >= 'ぁ' as u16 || (node > start && labels[node - 1] > BACKSLASH))
            {
                labels[node] = 'ー' as u16;
            }
        }
    }
}

/// 1バイトで表した読みの文字を戻す
fn decode_label(byte: u8) -> u16 {
    match byte {
        0x20..=0x7E => byte.into(),
        0xA1..=0xF6 => 0x3040 + u16::from(byte - 0xA0),
        0xF7 => 'ー' as u16,
        _ => 0,
    }
}

/// 木の形を表すビット列から、各ノードの最初の子の番号を求める
///
/// ビット列には、番号順に各ノードの子の数だけ1が並び、ノードの区切りに0が入る。
/// 先頭には、根を唯一の子とする番号0のノードがある。
fn first_children(bits: &Bits, node_count: usize) -> Result<Vec<u32>, InvalidDictionary> {
    let first_child = count_ones_before_nodes(bits, node_count, 1)?;
    let is_valid = node_count >= 2
        && first_child[1] == 2
        && first_child[node_count] as usize == node_count
        // 子の番号が親より大きければ、親をたどる処理も子孫を列挙する処理も必ず終わる
        && (0..node_count).all(|node| first_child[node] as usize > node);
    is_valid.then_some(first_child).ok_or(InvalidDictionary)
}

/// 0で区切ったノードごとに、それより前にある1の数をfirstに足して求める。最後の要素は全体の数になる
fn count_ones_before_nodes(bits: &Bits, node_count: usize, first: u32) -> Result<Vec<u32>, InvalidDictionary> {
    let mut counts = Vec::with_capacity(node_count + 1);
    counts.push(first);
    for (index, &word) in bits.words.iter().enumerate() {
        let start = index * 64;
        let len = (bits.len - start).min(64);
        let mut zeros = !word & (u64::MAX >> (64 - len));
        while zeros != 0 {
            if counts.len() > node_count {
                return Err(InvalidDictionary);
            }
            // 区切りの位置から、それまでに数えた0の個数を引くと、直前までの1の個数になる
            let position = start + zeros.trailing_zeros() as usize;
            let ones = position - (counts.len() - 1);
            counts.push(first + ones as u32);
            zeros &= zeros - 1;
        }
    }
    let ones = bits.len - (counts.len() - 1);
    counts.resize(node_count + 1, first.checked_add(ones as u32).ok_or(InvalidDictionary)?);
    Ok(counts)
}

fn parents(first_child: &[u32]) -> Vec<u32> {
    let mut parents = vec![0];
    for (node, range) in first_child.windows(2).enumerate() {
        parents.extend((range[0]..range[1]).map(|_| node as u32));
    }
    parents
}

/// 下位のビットから順に並ぶビット列
struct Bits {
    words: Vec<u64>,
    len: usize,
}

/// ビッグエンディアンの値を先頭から順に読む
struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    /// 要素数に続けて並ぶ値を読む
    fn array<const N: usize, T>(&mut self, decode: impl Fn([u8; N]) -> T) -> Result<Vec<T>, InvalidDictionary> {
        let len = self.len()?;
        self.values(len, decode)
    }

    fn bits(&mut self) -> Result<Bits, InvalidDictionary> {
        let len = self.len()?;
        let words = self.values(len.div_ceil(64), u64::from_be_bytes)?;
        Ok(Bits { words, len })
    }

    fn len(&mut self) -> Result<usize, InvalidDictionary> {
        let (bytes, rest) = self.0.split_first_chunk().ok_or(InvalidDictionary)?;
        self.0 = rest;
        Ok(u32::from_be_bytes(*bytes) as usize)
    }

    fn values<const N: usize, T>(
        &mut self,
        len: usize,
        decode: impl Fn([u8; N]) -> T,
    ) -> Result<Vec<T>, InvalidDictionary> {
        let size = len.checked_mul(N).ok_or(InvalidDictionary)?;
        let (bytes, rest) = self.0.split_at_checked(size).ok_or(InvalidDictionary)?;
        self.0 = rest;
        let (chunks, _) = bytes.as_chunks::<N>();
        Ok(chunks.iter().map(|&chunk| decode(chunk)).collect())
    }
}

#[cfg(test)]
mod tests;
