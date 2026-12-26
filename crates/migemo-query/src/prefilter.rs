use fearless_simd::{Level, dispatch, prelude::*, u8x16};

use crate::trie::Trie;

const LANES: usize = 16;
const BATCH: usize = LANES * 2;
/// 先頭の種類がこれより多いと、確かめる位置が増えて1文字ずつ照合するより遅くなる
const MAX_PREFIXES: usize = 32;

/// 単語が始まりうる位置を、SIMDでまとめて絞り込む
///
/// 単語の先頭を8組に分け、組ごとに1ビットを割り当てる。各バイトの上位4ビットと下位4ビットから
/// 組の集合を表引きし、すべてに共通する組が残った位置だけを候補とする。
#[derive(Debug, Clone)]
pub struct Prefilter {
    level: Level,
    offsets: [usize; 2],
    /// 位置`offsets[i]`のバイトの下位4ビットがxになる組は`low[i][x]`
    low: [[u8; 16]; 2],
    high: [[u8; 16]; 2],
}

impl Prefilter {
    pub const MIN_LEN: usize = LANES + 1;

    /// 1文字ずつ照合するほうが速い場合や、SIMDを使えない環境ではNoneを返す
    pub fn new(trie: &Trie) -> Option<Self> {
        let level = Level::new();
        // SSE2には表引きの命令がなく、1要素ずつの処理になる
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        level.as_sse4_2()?;
        if level.is_fallback() {
            return None;
        }
        let prefixes = trie.byte_prefixes::<6>(MAX_PREFIXES)?;
        // かなや漢字は先頭バイトが共通しやすいので、できれば2文字分の末尾バイトを調べる
        let (offsets, pairs) = [[2, 5], [1, 2], [0, 1]].into_iter().find_map(|offsets| {
            if offsets[0] != 0 && prefixes.iter().any(|prefix| prefix[offsets[1]].is_none()) {
                return None;
            }
            let mut pairs: Vec<_> = prefixes.iter().map(|prefix| offsets.map(|i| prefix[i])).collect();
            pairs.sort_unstable();
            pairs.dedup();
            (pairs.len() <= MAX_PREFIXES).then_some((offsets, pairs))
        })?;
        let mut low = [[0; 16]; 2];
        let mut high = [[0; 16]; 2];
        // 並べ替えてあるので、似た先頭が同じ組に入り、無関係な位置が残りにくい
        for (index, pair) in pairs.iter().enumerate() {
            let bit = 1 << (index * 8 / pairs.len());
            for i in 0..2 {
                if let Some(byte) = pair[i] {
                    low[i][usize::from(byte & 0xF)] |= bit;
                    high[i][usize::from(byte >> 4)] |= bit;
                } else {
                    // 単語が短ければ、その先は何が続いてもよい
                    low[i].iter_mut().chain(&mut high[i]).for_each(|groups| *groups |= bit);
                }
            }
        }
        Some(Self {
            level,
            offsets,
            low,
            high,
        })
    }

    /// from以降で単語が始まりうる位置を順にmatch_atへ渡し、最初に得られた結果を返す
    ///
    /// 末尾に残った部分は1文字ずつ照合するため、その開始位置を`Err`で返す。
    pub fn find<T>(&self, text: &str, from: usize, match_at: impl Fn(usize) -> Option<T>) -> Result<T, usize> {
        dispatch!(self.level, simd => self.find_with(simd, text, from, match_at))
    }

    #[inline(always)]
    fn candidates<S: Simd>(&self, simd: S, window: &[u8]) -> u8x16<S> {
        let nibble = u8x16::splat(simd, 0xF);
        let mut groups = u8x16::splat(simd, 0xFF);
        for (i, &offset) in self.offsets.iter().enumerate() {
            let bytes = u8x16::from_slice(simd, &window[offset..][..LANES]);
            let low = u8x16::from_slice(simd, &self.low[i]);
            let high = u8x16::from_slice(simd, &self.high[i]);
            groups = groups & low.swizzle_dyn(bytes & nibble) & high.swizzle_dyn(bytes >> 4);
        }
        groups
    }

    #[inline(always)]
    fn find_with<S: Simd, T>(
        &self,
        simd: S,
        text: &str,
        from: usize,
        match_at: impl Fn(usize) -> Option<T>,
    ) -> Result<T, usize> {
        let bytes = text.as_bytes();
        let mut position = from;
        let zero = u8x16::splat(simd, 0);
        let verify = |position: usize, mut starts: u32| {
            while starts != 0 {
                let start = position + starts.trailing_zeros() as usize;
                if text.is_char_boundary(start)
                    && let Some(found) = match_at(start)
                {
                    return Some(found);
                }
                starts &= starts - 1;
            }
            None
        };
        let lookahead = self.offsets[1];
        while let Some(window) = bytes.get(position..position + BATCH + lookahead) {
            let first = self.candidates(simd, window);
            let second = self.candidates(simd, &window[LANES..]);
            if !(first | second).simd_eq(zero).all_true() {
                let empty = first.simd_eq(zero).to_bitmask() | (second.simd_eq(zero).to_bitmask() << LANES);
                if let Some(found) = verify(position, !empty as u32) {
                    return Ok(found);
                }
            }
            position += BATCH;
        }
        if let Some(window) = bytes.get(position..position + LANES + lookahead) {
            let empty = self.candidates(simd, window).simd_eq(zero).to_bitmask();
            if let Some(found) = verify(position, u32::from(!empty as u16)) {
                return Ok(found);
            }
            position += LANES;
        }
        Err(text.ceil_char_boundary(position))
    }
}
