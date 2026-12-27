//! `migemo-compact-dict` 形式の辞書を作る。

use std::collections::VecDeque;
use std::io::{self, ErrorKind, Write};

/// 読みと単語の組を受け取り、`migemo-compact-dict` 形式で書き出す。
///
/// 読みは順不同で、同じ読みの単語は入力順に保存する。
/// 読みには英大文字を除く印字可能な ASCII、ひらがな（ぁ〜ゖ）、長音符（ー）を使える。
/// 単語には英大文字も使える。
///
/// 読みにほかの文字が含まれる場合や、読みか単語が空の場合は
/// [`ErrorKind::InvalidInput`] を返す。
pub fn write_dictionary<K: AsRef<str>, V: AsRef<str>>(
    mut output: impl Write,
    entries: impl IntoIterator<Item = (K, V)>,
) -> io::Result<()> {
    let mut readings = Vec::new();
    let mut words = Vec::new();
    for (index, (reading, word)) in entries.into_iter().enumerate() {
        let (reading, word) = (reading.as_ref(), word.as_ref());
        if reading.is_empty() || word.is_empty() {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                format!("entry {}: empty reading or word ({reading:?}, {word:?})", index + 1),
            ));
        }
        let mut labels = Vec::new();
        for c in reading.chars() {
            labels.push(match c {
                ' '..='~' if !c.is_ascii_uppercase() => c as u8,
                'ぁ'..='ゖ' => (c as u32 - 0x3040 + 0xA0) as u8,
                'ー' => 0xF7,
                _ => {
                    return Err(io::Error::new(
                        ErrorKind::InvalidInput,
                        format!(
                            "entry {}: unsupported character {c:?} in reading {reading:?}",
                            index + 1
                        ),
                    ));
                }
            });
        }
        readings.push((labels, index));
        words.push((word.encode_utf16().collect(), index));
    }

    let keys = Trie::build(readings, b' ');
    let values = Trie::build(words, u16::from(b' '));
    let mut mapping: Vec<_> = keys.nodes.into_iter().zip(values.nodes).collect();
    mapping.sort_by_key(|&(key, _)| key);

    // 読みのノードごとに0を置き、その読みの単語の数だけ1を続ける。
    let mut bits = vec![false; keys.labels.len() - 1 + mapping.len()];
    for (index, &(key, _)) in mapping.iter().enumerate() {
        bits[key + index] = true;
    }

    write_number(&mut output, keys.labels.len())?;
    output.write_all(&keys.labels)?;
    write_bits(&mut output, &keys.shape)?;
    write_number(&mut output, values.labels.len())?;
    for label in values.labels {
        output.write_all(&label.to_be_bytes())?;
    }
    write_bits(&mut output, &values.shape)?;
    write_bits(&mut output, &bits)?;
    write_number(&mut output, mapping.len())?;
    for (_, node) in mapping {
        write_number(&mut output, node)?;
    }
    Ok(())
}

struct Trie<T> {
    labels: Vec<T>,
    shape: Vec<bool>,
    /// 入力順に並べた各文字列の末尾のノード番号
    nodes: Vec<usize>,
}

impl<T: Copy + Ord> Trie<T> {
    fn build(mut strings: Vec<(Vec<T>, usize)>, padding: T) -> Self {
        strings.sort_unstable();
        // ノード番号は1から始まり、根にもラベルの領域がある。
        let mut labels = vec![padding; 2];
        let mut shape = vec![true];
        let mut nodes = vec![0; strings.len()];
        let mut queue = VecDeque::from([(strings.as_slice(), 0)]);
        for node in 1.. {
            let Some((mut group, depth)) = queue.pop_front() else {
                break;
            };
            shape.push(false);
            // 接頭辞が同じ文字列のうち、このノードで終わるものが先頭に並ぶ。
            while let Some((text, index)) = group.first() {
                if text.len() != depth {
                    break;
                }
                nodes[*index] = node;
                group = &group[1..];
            }
            for child in group.chunk_by(|a, b| a.0[depth] == b.0[depth]) {
                labels.push(child[0].0[depth]);
                shape.push(true);
                queue.push_back((child, depth + 1));
            }
        }
        Self { labels, shape, nodes }
    }
}

fn write_number(output: &mut impl Write, number: usize) -> io::Result<()> {
    let value = u32::try_from(number).map_err(|_| io::Error::new(ErrorKind::InvalidInput, "dictionary too large"))?;
    output.write_all(&value.to_be_bytes())
}

fn write_bits(output: &mut impl Write, bits: &[bool]) -> io::Result<()> {
    write_number(output, bits.len())?;
    for chunk in bits.chunks(64) {
        let word = chunk
            .iter()
            .enumerate()
            .fold(0, |word, (i, &bit)| word | u64::from(bit) << i);
        output.write_all(&word.to_be_bytes())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_entry_layout() {
        let mut bytes = Vec::new();
        write_dictionary(&mut bytes, [("あ", "亜")]).unwrap();
        let expected = [
            &[0, 0, 0, 3, 0x20, 0x20, 0xA2][..],
            &[0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 5],
            &[0, 0, 0, 3, 0, 0x20, 0, 0x20, 0x4E, 0x9C],
            &[0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 5],
            &[0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 4],
            &[0, 0, 0, 1, 0, 0, 0, 2],
        ]
        .concat();
        assert_eq!(bytes, expected);
    }

    #[test]
    fn shared_word_layout() {
        let mut bytes = Vec::new();
        write_dictionary(&mut bytes, [("b", "乙"), ("a", "甲"), ("b", "甲")]).unwrap();
        // 読みのノードは a, b、単語のノードは 乙, 甲 の順で、どちらも2番から始まる。
        let expected = [
            &[0, 0, 0, 4, 0x20, 0x20, b'a', b'b'][..],
            &[0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0b001101],
            &[0, 0, 0, 4, 0, 0x20, 0, 0x20, 0x4E, 0x59, 0x75, 0x32],
            &[0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0b001101],
            &[0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0b110100],
            &[0, 0, 0, 3, 0, 0, 0, 3, 0, 0, 0, 2, 0, 0, 0, 3],
        ]
        .concat();
        assert_eq!(bytes, expected);
    }

    #[test]
    fn invalid_entries_leave_output_untouched() {
        for entry in [
            ("", "字"),
            ("じ", ""),
            ("じ\t", "字"),
            ("ジ", "字"),
            ("DOS", "ドス"),
            ("aZ", "字"),
        ] {
            let mut bytes = Vec::new();
            let error = write_dictionary(&mut bytes, [("あ", "亜"), entry]).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::InvalidInput);
            assert!(error.to_string().contains("entry 2"));
            assert!(bytes.is_empty());
        }
    }
}
