//! 標準入力から、検索語に一致する行を表示する
//!
//! cargo run --release --example search -- <辞書> <検索語> < <ファイル>

use std::error::Error;
use std::io;

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let (Some(path), Some(input)) = (args.next(), args.next()) else {
        return Err("usage: search <dictionary> <query>".into());
    };
    let dictionary = migemo_query::Dictionary::from_bytes(&std::fs::read(path)?)?;
    let query = dictionary.query(&input);
    for line in io::stdin().lines() {
        let line = line?;
        if query.is_match(&line) {
            println!("{line}");
        }
    }
    Ok(())
}
