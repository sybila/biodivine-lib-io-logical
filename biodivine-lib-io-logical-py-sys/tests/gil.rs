//! The GIL is released around parsing: while one thread parses a large model, another thread
//! gets the interpreter.
//!
//! The mechanism is `Python::detach` in every `parse`/`read_*`/`write_*`/conversion entry point;
//! this test is the behavioural proof for parsing. It sizes the input so that a debug build needs
//! seconds to parse it: if the parse held the GIL, the second thread could not run its small
//! piece of Python within the timeout.

mod common;

use std::sync::mpsc;
use std::time::{Duration, Instant};

use pyo3::prelude::*;

/// A BooleanNet text of `n` rules.
fn big_input(n: usize) -> String {
    let mut text = String::with_capacity(n * 16);
    for i in 0..n {
        text.push_str(&format!("A{i}* = A{}\n", (i + 1) % n));
    }
    text
}

/// Parsing a large model releases the GIL: a second thread runs Python while the first parses.
#[test]
fn parsing_releases_the_gil() {
    // Sized so that a debug build needs seconds to parse it (measured: about one second per
    // million rules); the discrimination of this test needs the parse to still run when the
    // probe looks for the interpreter.
    let input = big_input(2_500_000);

    let (started_tx, started_rx) = mpsc::channel::<()>();
    let (finished_tx, finished_rx) = mpsc::channel::<()>();

    // The parsing thread: parses with the interpreter attached; the parse itself must release
    // the GIL.
    let parse_input = input.clone();
    let parser = std::thread::spawn(move || {
        Python::attach(|py| {
            let io = common::io_module(py);
            let _ = started_tx.send(());
            let globals = pyo3::types::PyDict::new(py);
            globals.set_item("io", &io).unwrap();
            globals.set_item("text", &parse_input).unwrap();
            py.run(
                &std::ffi::CString::new("io.BooleannetModel.parse(text)").unwrap(),
                Some(&globals),
                None,
            )
            .expect("the big input parses");
        });
        let _ = finished_tx.send(());
    });

    // Wait until the parse is under way, then give it a head start.
    started_rx.recv().expect("the parser started");
    std::thread::sleep(Duration::from_millis(150));

    // The probe thread: it can only run Python while the parser is not holding the GIL.
    let (probe_tx, probe_rx) = mpsc::channel::<()>();
    let probe = std::thread::spawn(move || {
        Python::attach(|py| {
            py.run(c"sum(range(100))", None, None)
                .expect("a trivial evaluation")
        });
        let _ = probe_tx.send(());
    });

    let deadline = Instant::now() + Duration::from_secs(2);
    let probe_ran = probe_rx.recv_timeout(deadline.saturating_duration_since(Instant::now()));
    assert!(
        probe_ran.is_ok(),
        "the probe thread did not get the interpreter within 2 s: the parse holds the GIL"
    );

    parser.join().expect("the parser thread finished");
    let _ = finished_rx.recv();
    probe.join().expect("the probe thread finished");
}
