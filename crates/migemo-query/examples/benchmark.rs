use std::hint::black_box;
use std::time::Instant;

use migemo_query::{Dictionary, RegexSyntax};
use regex::Regex;

fn nanos<T>(mut run: impl FnMut() -> T) -> f64 {
    nanos_with_setup(|| (), |_| run())
}

fn nanos_with_setup<S, T>(mut setup: impl FnMut() -> S, mut run: impl FnMut(&S) -> T) -> f64 {
    let mut samples = [0.; 5];
    for sample in &mut samples {
        let start = Instant::now();
        let mut elapsed = 0;
        let mut count = 0;
        while start.elapsed().as_millis() < 10 {
            let state = setup();
            let timer = Instant::now();
            let result = black_box(run(&state));
            elapsed += timer.elapsed().as_nanos();
            drop(result);
            count += 1;
        }
        *sample = elapsed as f64 / f64::from(count);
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
    let line = "朝の光が窓から差し込み、静かな部屋に鳥の声が響いた。";
    let japanese = line.repeat(4096);
    let ascii = "The quick brown fox jumps over the lazy dog. ".repeat(8192);
    let stations = "東京駅前と東京湾、東京都駅前。".repeat(4096);
    println!(
        "query             bytes  query(ns) to_regex(ns) first/warm find(ns)  Japanese(us) direct/regex  ASCII(us) direct/regex  stations(us) direct"
    );
    for input in [
        "s",
        "ka",
        "ken",
        "kensa",
        "kensaku",
        "toukyou",
        "nihongo",
        "rust",
        "xyzzy",
        "toukyou eki",
        "toukyou eki mae",
    ] {
        let query = dictionary.query(input);
        let pattern = query.to_regex(RegexSyntax::Perl);
        let regex = Regex::new(&pattern).unwrap();
        let build = nanos(|| dictionary.query(black_box(input)));
        let render = nanos(|| query.to_regex(RegexSyntax::Perl));
        let first = nanos_with_setup(|| dictionary.query(input), |fresh| fresh.find(black_box(line)));
        black_box(query.find(line));
        const BATCH: u32 = 100;
        let warm = nanos(|| {
            for _ in 0..BATCH {
                black_box(query.find(black_box(line)));
            }
        }) / f64::from(BATCH);
        print!(
            "{input:16} {:6} {build:10.0} {render:12.0} {first:9.0}/{warm:6.0}",
            pattern.len()
        );
        for (name, text) in [("Japanese", &japanese), ("ASCII", &ascii)] {
            assert!(
                query.find_iter(text).eq(regex.find_iter(text).map(|m| m.range())),
                "{input} in {name}"
            );
            let direct = nanos(|| consume(query.find_iter(black_box(text))));
            let compiled = nanos(|| consume(regex.find_iter(black_box(text)).map(|m| m.range())));
            print!("       {:8.1}/{:8.1}", direct / 1e3, compiled / 1e3);
        }
        assert_eq!(
            query.find(&stations).map(|m| m.start),
            regex.find(&stations).map(|m| m.start()),
            "{input} in stations"
        );
        let direct = nanos(|| consume(query.find_iter(black_box(&stations))));
        println!("        {:8.1}", direct / 1e3);
    }
}
