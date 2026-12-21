//! A fixed-seed fuzz test: no input from a file may panic, and every parsed model must satisfy
//! the round-trip guarantee. The seed is fixed, so the test is deterministic; the alphabet is
//! the set of characters the format is built from, which produces a high share of structurally
//! valid fragments. (The same approach as the round-trip test of the shared expression layer:
//! a randomized test with a fixed seed, no new dependency.)

use biodivine_lib_io_aeon::AeonModel;

/// A deterministic xorshift generator; the same one the shared expression layer uses.
struct XorShift(u64);

impl XorShift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

#[test]
fn no_input_panics_and_every_parsed_model_round_trips() {
    let mut rng = XorShift(0x1234_5678_9abc_def1);
    let alphabet: Vec<char> = "ab{}01!&|^=<>()$#:,-_? trueFalseβ\t ".chars().collect();
    let mut parsed = 0;
    for _ in 0..50_000 {
        let len = usize::try_from(rng.next() % 80).expect("at most 80");
        let text: String = (0..len)
            .map(|_| {
                let index = usize::try_from(rng.next() % alphabet.len() as u64)
                    .expect("within the alphabet");
                alphabet[index]
            })
            .collect();
        let model = match AeonModel::parse(&text) {
            Ok(parsed) => parsed.into_value(),
            Err(_) => continue, // a rejection is fine; a panic is not
        };
        parsed += 1;
        // The round trip of 3.3, and canonical printing.
        let printed = model.to_string();
        let again = AeonModel::parse(&printed)
            .unwrap_or_else(|error| {
                panic!(
                    "the printing {printed:?} of {text:?} must parse: {}",
                    error.first()
                )
            })
            .into_value();
        assert_eq!(again, model, "the round trip of {text:?} failed");
        assert_eq!(again.to_string(), printed);
    }
    // Sanity: the fuzz must produce some models, or it proves nothing.
    assert!(parsed > 100, "only {parsed} of 50 000 inputs parsed");
}
