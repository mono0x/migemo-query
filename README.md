# migemo-query

ローマ字のまま日本語を検索する Migemo の Rust ライブラリです。JavaScript からは WASM で使えます。

ローマ字の検索語を展開し、次のどちらの方法でも日本語を探せます。

- 直接照合: 展開した候補を、文字列や独自のデータ構造とそのまま照合します。正規表現のコンパイルが要らないので、候補の多い短い入力でもすぐに検索を始められます。
- 正規表現: エディタや既存の検索機能に渡せる正規表現を作ります。Rust、JavaScript、Vim、Emacs の記法に対応しています。候補の少ない検索語で長い文章を探す場合は、正規表現エンジンのほうが速いこともあります。

自作のコードでは `unsafe` を禁止しています。

## 辞書

次の辞書は配布ファイルをそのまま読み込めます。

- [yet-another-migemo-dict v0.6](https://github.com/oguna/yet-another-migemo-dict/releases/tag/v0.6)
- [migemo-compact-dict-latest v0.2](https://github.com/oguna/migemo-compact-dict-latest/releases/tag/v0.2)

`migemo-compact-dict-latest` v0.2 では、読みの「ー」と「\」が同じ値で記録されています。読み込み時に直前の文字やトライの並び順から「ー」を復元するため、`ko-hi-` で「珈琲」を検索できます。

### 別のプロジェクトで辞書を作る

辞書を作るプロジェクトの隣にこのリポジトリを置き、作成側の `Cargo.toml` に次の依存関係を追加します。

```toml
[dependencies]
migemo-query-builder = { path = "../migemo-query/crates/migemo-query-builder" }
```

`write_dictionary` に書き込み先と、読みと単語の組を渡します。読みは順不同で、同じ読みの単語は入力順に保存されます。

```rust
use std::{fs, io};

fn main() -> io::Result<()> {
    let entries = [("けんさく", "検索"), ("こーひー", "珈琲"), ("けんさく", "研削")];
    let mut bytes = Vec::new();
    migemo_query_builder::write_dictionary(&mut bytes, entries)?;
    fs::write("migemo-compact-dict", bytes)
}
```

読みには英大文字を除く印字可能な ASCII、ひらがな（ぁ〜ゖ）、長音符（ー）が使えます。読みにほかの文字を含めたり、読みや単語に空文字列を渡したりすると、`InvalidInput` エラーになります。

`migemo-query` は検索語を小文字に変換してから辞書を引きます。たとえば、`DOS` で「ドス」を検索するには、読みを `dos` にします。単語には英大文字も使えます。

## Rust で使う

```rust
let bytes = std::fs::read("migemo-compact-dict")?;
let dictionary = migemo_query::Dictionary::from_bytes(&bytes)?;

let query = dictionary.query("kensaku");
assert_eq!(query.find("全文検索"), Some(6..12));

let pattern = query.to_regex(migemo_query::RegexSyntax::Perl);
let regex = regex::Regex::new(&pattern)?;
assert!(regex.is_match("全文検索"));
```

- `find` と `find_iter` は、一致した範囲をバイト位置で返します。
- `match_prefix` は `char` のイテレータの先頭から照合します。rope など、`&str` として連続していないデータに使えます。
- `to_regex` は、同じ箇所に一致する正規表現を返します。記法は `RegexSyntax` の `Perl`、`Vim`、`Emacs` から選びます。Rust の `regex` crate と JavaScript では `Perl` を使います。
- `query` は、同じ位置から始まる候補のうち最短のものに一致します。一致した箇所を強調する場合などは、`query_longest` で最長のものに一致させられます。JavaScript では `queryLongest` です。ただし正規表現は長くなり、`s` のような短い入力では Vim が `Pattern too long` のエラーを出すことがあります。Neovim では使えます。
- `toukyouEki` や `toukyou eki` のように大文字や空白で区切った語は、「東京駅」のように続けて現れる箇所と一致します。離れた位置にある語も探す場合は、語ごとに `query` を呼びます。
- 大文字と小文字、全角と半角などは区別します。区別しない場合は、照合する文字列を先に正規化し、同じ正規化を辞書にも指定します。

```rust
let dictionary = migemo_query::Dictionary::from_bytes(&bytes)?
    .with_normalizer(|text| text.to_lowercase().into())
    // 「えん」から「n」のように、英字だけの単語に一致するのを防ぐ
    .filter_words(|word| !word.is_ascii());
```

コマンドラインで試すには、次のように実行します。

```sh
cargo run --release --example search -- migemo-compact-dict kensaku < README.md
```

### SIMD

候補の少ない検索語の `find`、`find_iter`、`is_match` では SIMD を使います。候補の多い検索語や SIMD を使えない環境では、自動で1文字ずつの照合に切り替わり、どちらでも結果は同じです。`match_prefix` では使いません。

SIMD が不要なら、既定で有効な `simd` feature を外すと依存する crate がなくなります。

```toml
migemo-query = { path = "...", default-features = false }
```

## JavaScript で使う

`mise run wasm` で `pkg/` に出力します。`index.js` は、環境が SIMD に対応していれば `simd/`、していなければ `scalar/` の WASM を読み込みます。

```js
import { Dictionary, RegexSyntax } from "./pkg/index.js";

const response = await fetch("migemo-compact-dict");
const dictionary = new Dictionary(new Uint8Array(await response.arrayBuffer()));

const query = dictionary.query("kensaku");

// 直接照合
query.isMatch("全文検索"); // true
query.findAll("全文検索"); // Uint32Array [2, 4]

// 正規表現
new RegExp(query.toRegex(), "u").test("全文検索"); // true。u か v フラグが必要
query.toRegex(RegexSyntax.Vim); // Vim に渡す文字列
```

どちらかに決めて使う場合や、WASM の読み込み方を変える場合は、`pkg/simd/migemo_query_wasm.js` か `pkg/scalar/migemo_query_wasm.js` を直接読み込み、`await init()` を呼んでから使います。

`findAll` は、JavaScript の文字列での開始位置と終了位置を交互に並べて返します。文字列を渡すたびに変換が必要なので、短い行を何度も渡すより、まとめて渡すほうが速くなります。

## 謝辞

辞書の形式は oguna 氏の [migemo-compact-dict](https://github.com/oguna/migemo-compact-dict) に準拠しています。動作の比較には、同氏の [rustmigemo](https://github.com/oguna/rustmigemo) を使いました。

## ライセンス

[MIT License](LICENSE) です。辞書は含みません。辞書を同梱して配布する場合は、辞書のライセンスに従ってください。
