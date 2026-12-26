//! ローマ字のまま日本語を検索するMigemoのライブラリ
//!
//! 検索語を展開した[`Query`]は、文字列と直接照合することも、正規表現に変換することもできる。
//!
//! ```no_run
//! let bytes = std::fs::read("migemo-compact-dict")?;
//! let dictionary = migemo_query::Dictionary::from_bytes(&bytes)?;
//! let query = dictionary.query("kensaku");
//! assert_eq!(query.find("全文検索"), Some(6..12));
//!
//! let pattern = query.to_regex(migemo_query::RegexSyntax::Perl);
//! assert!(regex::Regex::new(&pattern)?.is_match("全文検索"));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod dictionary;
mod kana;
#[cfg(feature = "simd")]
mod prefilter;
mod query;
mod regex_syntax;
mod romaji;
mod tokenize;
mod trie;

pub use dictionary::{Dictionary, InvalidDictionary};
pub use query::{FindIter, Query};
pub use regex_syntax::RegexSyntax;
