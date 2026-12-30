use std::hint::black_box;
use std::time::Instant;

use migemo_query::{Dictionary, RegexSyntax};
use regex::Regex;

fn nanos<T>(mut run: impl FnMut() -> T) -> f64 {
    let mut samples = [0.; 5];
    for sample in &mut samples {
        let start = Instant::now();
        let mut count = 0;
        while start.elapsed().as_millis() < 10 {
            black_box(run());
            count += 1;
        }
        *sample = start.elapsed().as_nanos() as f64 / f64::from(count);
    }
    samples.sort_by(f64::total_cmp);
    samples[2]
}

fn consume(matches: impl Iterator<Item = std::ops::Range<usize>>) {
    for range in matches {
        black_box(range);
    }
}

fn main() {
    let path = std::env::args_os()
        .nth(1)
        .expect("cargo run --release --example benchmark -- <migemo-compact-dict>");
    let dictionary = Dictionary::from_bytes(&std::fs::read(path).unwrap()).unwrap();
    let japanese = "朝の光が窓から差し込み、静かな部屋に鳥の声が響いた。".repeat(4096);
    let ascii = "The quick brown fox jumps over the lazy dog. ".repeat(8192);
    println!("query    bytes  build+regex(ns)  Japanese(us) direct/regex  ASCII(us) direct/regex");
    for input in [
        "s", "ka", "ken", "kensa", "kensaku", "toukyou", "nihongo", "rust", "xyzzy",
    ] {
        let query = dictionary.query(input);
        let pattern = query.to_regex(RegexSyntax::Perl);
        let regex = Regex::new(&pattern).unwrap();
        let build = nanos(|| dictionary.query(black_box(input)).to_regex(RegexSyntax::Perl));
        print!("{input:8} {:5} {build:12.0}", pattern.len());
        for (name, text) in [("Japanese", &japanese), ("ASCII", &ascii)] {
            assert!(
                query.find_iter(text).eq(regex.find_iter(text).map(|m| m.range())),
                "{input} in {name}"
            );
            let direct = nanos(|| consume(query.find_iter(black_box(text))));
            let compiled = nanos(|| consume(regex.find_iter(black_box(text)).map(|m| m.range())));
            print!("       {:8.1}/{:8.1}", direct / 1e3, compiled / 1e3);
        }
        println!();
    }
}
