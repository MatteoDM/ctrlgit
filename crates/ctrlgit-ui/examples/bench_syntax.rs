//! How long the syntax colours of real files take: loading the grammars, the first line of a
//! language (its regexes compiled), and whole files on one thread and on all of them.
//!
//! `cargo run --release -p ctrlgit-ui --example bench_syntax [files...]`
//!
//! An example rather than an ignored test: with `heap-count`, as the benchmarks run, the test
//! binary counts every allocation on one shared atomic, which makes threads that allocate as
//! much as the highlighter wait on each other and the parallel numbers look worse than in the app.

use ctrlgit_ui::syntax::{
    document_lines, highlight_lines, highlight_lines_on, highlight_lines_showing,
    highlight_threads, syntax_for, syntaxes,
};
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn main() {
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let started = Instant::now();
    let set = syntaxes();
    println!("grammars loaded: {:.1} ms", ms(started.elapsed()));
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if files.is_empty() {
        files = [
            "crates/ctrlgit-core/src/ai.rs",
            "crates/ctrlgit-ui/src/inspector/diff_view.rs",
            "Cargo.lock",
            "scripts/bench_repos.py",
            "docs/reviews/GIT_SEMANTICS_AUDIT.md",
        ]
        .iter()
        .map(|p| root.join(p))
        .collect();
    }
    let threads = highlight_threads();
    for file in files {
        let Ok(text) = std::fs::read_to_string(&file) else {
            println!("{}: unreadable", file.display());
            continue;
        };
        let name = file.to_string_lossy().to_string();
        let Some(syntax) = syntax_for(set, &name, text.lines().next().unwrap_or("")) else {
            println!("{name}: no grammar");
            continue;
        };
        let lines = document_lines(&text);
        let started = Instant::now();
        highlight_lines(&text, &lines[..1.min(lines.len())], syntax);
        let first = started.elapsed();
        let one = highlight_lines(&text, &lines, syntax);
        let median = |threads: usize| {
            let mut runs: Vec<_> = (0..7)
                .map(|_| {
                    let started = Instant::now();
                    let found = highlight_lines_on(&text, &lines, syntax, threads);
                    let elapsed = started.elapsed();
                    assert!(
                        found == one,
                        "{threads} threads coloured {name} differently"
                    );
                    elapsed
                })
                .collect();
            runs.sort();
            runs[runs.len() / 2]
        };
        let (single, parallel) = (median(1), median(threads));
        // When the first lines' colours are shown, as the app does, on all the threads.
        let started = Instant::now();
        let mut shown = None;
        highlight_lines_showing(&text, &lines, syntax, threads, &mut |first| {
            shown.get_or_insert((started.elapsed(), first.len()));
        });
        let shown = match shown {
            Some((at, count)) => format!(", the first {count} lines shown after {:.1} ms", ms(at)),
            None => String::new(),
        };
        println!(
            "{} ({}, {} lines): first line {:.1} ms, whole file {:.1} ms on one thread ({:.0} ms per 10 000 lines), {:.1} ms on {threads}{shown}",
            file.file_name().unwrap_or_default().to_string_lossy(),
            syntax.name,
            lines.len(),
            ms(first),
            ms(single),
            ms(single) * 10_000.0 / lines.len().max(1) as f64,
            ms(parallel),
        );
    }
}
