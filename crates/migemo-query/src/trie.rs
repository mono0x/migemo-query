use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::hash::{BuildHasherDefault, Hasher};

/// 候補の単語を登録し、文字の並びと照合するトライ
#[derive(Debug, Clone)]
pub struct Trie {
    /// 親ノードの番号と文字の組から、子ノードの番号を求める
    children: HashMap<u64, u32, BuildHasherDefault<KeyHasher>>,
    /// そのノードで終わる単語があるか
    ends: Vec<bool>,
    /// 先頭になりうる文字の、下位16ビットの集合
    first_chars: Vec<u64>,
    /// ほかの単語で始まる単語を無視するか。最短の一致だけが必要な場合に使う
    shortest_only: bool,
}

impl Trie {
    pub fn new(shortest_only: bool) -> Self {
        const INITIAL_EDGES: usize = 28;
        let mut ends = Vec::with_capacity(INITIAL_EDGES + 1);
        ends.push(false);
        Self {
            children: HashMap::with_capacity_and_hasher(INITIAL_EDGES, Default::default()),
            ends,
            first_chars: vec![0; 1024],
            shortest_only,
        }
    }

    pub fn insert(&mut self, mut word: impl Iterator<Item = char>) {
        let Some(first) = word.next() else {
            return;
        };
        let (index, bit) = first_char_bit(first);
        self.first_chars[index] |= bit;
        let mut node = 0;
        for c in std::iter::once(first).chain(word) {
            let added = self.ends.len() as u32;
            node = match self.children.entry(child_key(node, c)) {
                Entry::Occupied(entry) => *entry.get(),
                Entry::Vacant(entry) => {
                    self.ends.push(false);
                    *entry.insert(added)
                }
            };
            if self.shortest_only && self.ends[node as usize] {
                return;
            }
        }
        self.ends[node as usize] = true;
    }

    pub fn node_count(&self) -> usize {
        self.ends.len()
    }

    /// nodeで終わる単語があるか
    pub fn is_end(&self, node: u32) -> bool {
        self.ends[node as usize]
    }

    /// 親ノードと文字の組と、子ノードの番号を、親ノード、文字の順に並べて返す
    pub fn sorted_edges(&self) -> Vec<(EdgeKey, u32)> {
        let mut edges = Vec::with_capacity(self.children.len());
        edges.extend(
            self.children
                .iter()
                .map(|(&key, &child)| (EdgeKey(key), child))
                .filter(|(key, _)| !(self.shortest_only && self.is_end(key.parent()))),
        );
        edges.sort_unstable();
        edges
    }

    /// 単語の先頭を最大Nバイトずつ集める。短い単語の残りはNoneで埋める
    #[cfg(feature = "simd")]
    pub fn byte_prefixes<const N: usize>(&self, limit: usize) -> Option<Vec<[Option<u8>; N]>> {
        let first_chars: u32 = self.first_chars.iter().map(|bits| bits.count_ones()).sum();
        if first_chars as usize > limit {
            return None;
        }
        let edges = self.sorted_edges();
        let mut prefixes = Vec::new();
        let mut pending = vec![(0, [None; N], 0)];
        while let Some((node, prefix, len)) = pending.pop() {
            if len == N || self.is_end(node) {
                prefixes.push(prefix);
                continue;
            }
            let start = edges.partition_point(|(key, _)| key.parent() < node);
            for &(key, child) in edges[start..].iter().take_while(|(key, _)| key.parent() == node) {
                let mut longer = prefix;
                let mut end = len;
                for &byte in key.char().encode_utf8(&mut [0; 4]).as_bytes() {
                    longer[end] = Some(byte);
                    end += 1;
                    if end == N {
                        break;
                    }
                }
                pending.push((child, longer, end));
            }
        }
        Some(prefixes)
    }

    pub fn may_start_with(&self, c: char) -> bool {
        let (index, bit) = first_char_bit(c);
        self.first_chars[index] & bit != 0
    }

    /// charsの先頭から一致する単語を短い順に探し、文字数と、一致の直後まで進めたイテレータを返す
    pub fn matches<I: Iterator<Item = char> + Clone>(&self, mut chars: I) -> impl Iterator<Item = (usize, I)> {
        let mut node = 0;
        let mut len = 0;
        std::iter::from_fn(move || {
            loop {
                node = *self.children.get(&child_key(node, chars.next()?))?;
                len += 1;
                if self.ends[node as usize] {
                    return Some((len, chars.clone()));
                }
            }
        })
        .fuse()
    }
}

/// `child_key`の値。親ノードと文字に分けて比べるより速く並べ替えられるように、1つの整数のまま持つ
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct EdgeKey(u64);

impl EdgeKey {
    pub fn parent(self) -> u32 {
        (self.0 >> 32) as u32
    }

    pub fn char(self) -> char {
        char::from_u32(self.0 as u32).expect("the lower half of a key is a char")
    }
}

fn child_key(parent: u32, c: char) -> u64 {
    u64::from(parent) << 32 | u64::from(c)
}

fn first_char_bit(c: char) -> (usize, u64) {
    let low = c as usize & 0xFFFF;
    (low / 64, 1 << (low % 64))
}

/// `child_key`のハッシュ値を、128ビットの積の上位と下位を混ぜて求める
#[derive(Debug, Default)]
struct KeyHasher(u64);

impl Hasher for KeyHasher {
    fn write_u64(&mut self, key: u64) {
        // 値は円周率の小数部による。偏りのない奇数であればほかの値でもよい
        let product = u128::from(key) * 0x243F_6A88_85A3_08D3;
        self.0 = product as u64 ^ (product >> 64) as u64;
    }

    fn write(&mut self, _: &[u8]) {
        unreachable!("keys are always u64");
    }

    fn finish(&self) -> u64 {
        self.0
    }
}
