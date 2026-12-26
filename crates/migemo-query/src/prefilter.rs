use fearless_simd::{Level, dispatch, prelude::*, u8x16};

use crate::trie::Trie;

/// 単語の先頭から調べるバイト数。かなや漢字1文字に当たる
const PREFIX_LEN: usize = 3;
/// 1回に調べる開始位置の数
const LANES: usize = 16;
/// 先頭の種類がこれより多いと、確かめる位置が増えて1文字ずつ照合するより遅くなる
const MAX_PREFIXES: usize = 32;

/// 単語が始まりうる位置を、SIMDでまとめて絞り込む
///
/// 単語の先頭を8組に分け、組ごとに1ビットを割り当てる。各バイトの上位4ビットと下位4ビットから
/// 組の集合を表引きし、すべてに共通する組が残った位置だけを候補とする。
#[derive(Debug, Clone)]
pub struct Prefilter {
    level: Level,
    /// 先頭からiバイト目の下位4ビットがxになる組は`low[i][x]`
    low: [[u8; 16]; PREFIX_LEN],
    high: [[u8; 16]; PREFIX_LEN],
}

impl Prefilter {
    pub const MIN_LEN: usize = LANES + PREFIX_LEN - 1;

    /// 1文字ずつ照合するほうが速い場合や、SIMDを使えない環境ではNoneを返す
    pub fn new(trie: &Trie) -> Option<Self> {
        let level = Level::new();
        // SSE2には表引きの命令がなく、1要素ずつの処理になる
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        level.as_sse4_2()?;
        if level.is_fallback() {
            return None;
        }
        let prefixes = trie.byte_prefixes(PREFIX_LEN, MAX_PREFIXES)?;
        let mut low = [[0; 16]; PREFIX_LEN];
        let mut high = [[0; 16]; PREFIX_LEN];
        // 並べ替えてあるので、似た先頭が同じ組に入り、無関係な位置が残りにくい
        let group_len = prefixes.len().div_ceil(8);
        for (group, prefixes) in prefixes.chunks(group_len.max(1)).enumerate() {
            let bit = 1 << group;
            for prefix in prefixes {
                for i in 0..PREFIX_LEN {
                    if let Some(&byte) = prefix.get(i) {
                        low[i][usize::from(byte & 0xF)] |= bit;
                        high[i][usize::from(byte >> 4)] |= bit;
                    } else {
                        // 単語が短ければ、その先は何が続いてもよい
                        low[i].iter_mut().chain(&mut high[i]).for_each(|groups| *groups |= bit);
                    }
                }
            }
        }
        Some(Self { level, low, high })
    }

    /// from以降で単語が始まりうる位置を順にmatch_atへ渡し、最初に得られた結果を返す
    ///
    /// 末尾の16バイト前後は調べずに残し、そこまでに見つからなければ、残りの開始位置を`Err`で返す。
    pub fn find<T>(&self, text: &str, from: usize, match_at: impl Fn(usize) -> Option<T>) -> Result<T, usize> {
        dispatch!(self.level, simd => self.find_with(simd, text, from, match_at))
    }

    #[inline(always)]
    fn find_with<S: Simd, T>(
        &self,
        simd: S,
        text: &str,
        from: usize,
        match_at: impl Fn(usize) -> Option<T>,
    ) -> Result<T, usize> {
        let low = self.low.map(|table| u8x16::from_slice(simd, &table));
        let high = self.high.map(|table| u8x16::from_slice(simd, &table));
        let nibble = u8x16::splat(simd, 0xF);
        let bytes = text.as_bytes();
        let mut position = from;
        while let Some(window) = bytes.get(position..position + Self::MIN_LEN) {
            let mut groups = u8x16::splat(simd, 0xFF);
            for i in 0..PREFIX_LEN {
                let bytes = u8x16::from_slice(simd, &window[i..i + LANES]);
                groups = groups & low[i].swizzle_dyn(bytes & nibble) & high[i].swizzle_dyn(bytes >> 4);
            }
            let empty = groups.simd_eq(u8x16::splat(simd, 0));
            if !empty.all_true() {
                let mut starts = !empty.to_bitmask() & ((1 << LANES) - 1);
                while starts != 0 {
                    let start = position + starts.trailing_zeros() as usize;
                    if text.is_char_boundary(start)
                        && let Some(found) = match_at(start)
                    {
                        return Ok(found);
                    }
                    starts &= starts - 1;
                }
            }
            position += LANES;
        }
        Err(text.ceil_char_boundary(position))
    }
}
