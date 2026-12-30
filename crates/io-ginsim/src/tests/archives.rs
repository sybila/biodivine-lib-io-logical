//! Tests of archives, and of the files in them.

use super::{check_writing, codes, document};
use crate::archive::write_archive;
use crate::{GinsimModel, InitialState, ReadOptions};

const MODEL: &str = "GINsim-data/regulatoryGraph.ginml";
const INITIAL: &str = "GINsim-data/initialState";

fn archive(files: &[(&str, &str)]) -> Vec<u8> {
    write_archive(
        files
            .iter()
            .map(|(name, content)| (*name, content.as_bytes())),
    )
}

/// An archive with the variables `A` and `B` and with the given file for the initial states.
fn with_initial_states(content: &str) -> Vec<u8> {
    let model = document("<node id=\"A\"/><node id=\"B\"/>");
    archive(&[(MODEL, &model), (INITIAL, content)])
}

#[test]
fn other_files_are_kept_exactly() {
    let model = document("<node id=\"A\"/>");
    let files = [
        ("GINsim-data/mutant", "<mutants/>\r\n"),
        (MODEL, &model),
        ("GINsim-data/reg2dyn_parameters", "not XML"),
        ("GINsim-data/", ""),
        ("other/é \\ name", "\0\u{1}"),
    ];
    let mut model = GinsimModel::read_bytes(&archive(&files))
        .expect("valid")
        .into_value();
    let mut variable = model.variables()[0].clone();
    variable.set_max_level(2);
    model.set_variable(variable).expect("it exists");
    check_writing(&model);

    let entries: Vec<_> = model
        .other_entries()
        .iter()
        .map(|e| (e.name(), e.content()))
        .collect();
    let others = files.iter().filter(|(name, _)| *name != MODEL);
    let others: Vec<_> = others
        .map(|(name, content)| (*name, content.as_bytes()))
        .collect();
    assert_eq!(entries, others);
}

#[test]
fn the_model_document_can_have_another_name() {
    let text = document("<node id=\"A\"/>");
    let model = GinsimModel::read_bytes(&archive(&[("my.ginml", &text), ("b", "")]));
    let model = model.expect("valid").into_value();
    assert_eq!(model.variables().len(), 1);
    assert_eq!(model.other_entries().len(), 1);
    check_writing(&model);

    for files in [&[("a", "")][..], &[("a.ginml", &text), ("b.ginml", &text)]] {
        let result = GinsimModel::read_bytes(&archive(files));
        assert_eq!(codes(result).1, ["missing-model-document"]);
    }
}

#[test]
fn damaged_archives_are_errors() {
    let valid = with_initial_states("<initialStates/>");
    for bytes in [
        &valid[..valid.len() / 2],
        b"PK",
        b"PK\x03\x04 not an archive",
    ] {
        assert_eq!(codes(GinsimModel::read_bytes(bytes)).1, ["invalid-archive"]);
    }
    // The checksum of the content is wrong.
    let mut damaged = archive(&[(MODEL, "<gxl/>"), ("a", "")]);
    let checksum = 14;
    damaged[checksum] ^= 1;
    let central = damaged
        .windows(4)
        .position(|w| w == b"PK\x01\x02")
        .expect("a directory");
    damaged[central + 16] ^= 1;
    assert_eq!(
        codes(GinsimModel::read_bytes(&damaged)).1,
        ["invalid-archive"]
    );
}

#[test]
fn archives_have_limits_that_can_be_changed() {
    let bytes = with_initial_states(&" ".repeat(100_000));
    let limits = ReadOptions::default();
    for (options, is_valid) in [
        (limits.clone(), true),
        (limits.clone().with_max_entries(2), true),
        (limits.clone().with_max_entries(1), false),
        (limits.clone().with_max_total_bytes(200_000), true),
        (limits.clone().with_max_total_bytes(100_000), false),
        (limits.with_max_total_bytes(u64::MAX), true),
    ] {
        let result = GinsimModel::read_bytes_with(&bytes, &options);
        assert_eq!(result.is_ok(), is_valid, "{options:?}");
        if let Err(error) = result {
            assert_eq!(error.first().code(), "archive-limit-exceeded");
        }
    }
}

#[test]
fn unknown_elements_between_initial_states_are_kept() {
    let bytes = with_initial_states(
        r#"<initialStates><input name="on" value="A;1"/><custom value="A;1 X;1"/></initialStates>"#,
    );
    let parsed = GinsimModel::read_bytes(&bytes).expect("valid");
    assert_eq!(parsed.warnings(), []);
    let mut model = parsed.into_value();
    let input = InitialState::new("off", [("A", vec![0])]).expect("valid");
    model.set_initial_input_states([input]).expect("valid");
    let names: Vec<_> = model
        .initial_states
        .child_elements()
        .map(|e| e.name())
        .collect();
    assert_eq!(names, ["input", "custom"]);
    model.remove_variable("A").expect("the variable exists");
    let custom = model.unknown_elements().next().expect("the element exists");
    assert_eq!(custom.attribute("value"), Some("A;1 X;1"));
}

#[test]
fn initial_states_can_be_read_and_replaced() {
    let bytes = with_initial_states(
        r#"<initialStates>
             <initialState name="one" value="A;0 B;1;2 "/>
             <initialState value=""/>
             <input name="on" value="B;1"/>
           </initialStates>"#,
    );
    let parsed = GinsimModel::read_bytes(&bytes).expect("valid");
    assert_eq!(parsed.warnings(), []);
    let mut model = parsed.into_value();
    check_writing(&model);
    let one = InitialState::new("one", [("A", vec![0]), ("B", vec![1, 2])]).expect("valid");
    let empty = InitialState::new("", Vec::<(String, Vec<u32>)>::new()).expect("valid");
    let on = InitialState::new("on", [("B", vec![1])]).expect("valid");
    assert_eq!(
        model.initial_states().collect::<Vec<_>>(),
        [one.clone(), empty]
    );
    assert_eq!(
        model.initial_input_states().collect::<Vec<_>>(),
        std::slice::from_ref(&on)
    );
    assert!(model.other_entries().is_empty());

    model
        .set_initial_states([on.clone()])
        .expect("the variables exist");
    model
        .set_initial_input_states([one.clone(), on.clone()])
        .expect("the variables exist");
    check_writing(&model);
    assert_eq!(
        model.initial_states().collect::<Vec<_>>(),
        std::slice::from_ref(&on)
    );
    assert_eq!(model.initial_input_states().collect::<Vec<_>>(), [one, on]);

    // An archive without initial states does not have the file.
    model.set_initial_states([]).expect("valid");
    model.set_initial_input_states([]).expect("valid");
    assert_eq!(model.initial_states().count(), 0);
    let bytes = model.write_bytes();
    assert!(
        !bytes
            .windows(INITIAL.len())
            .any(|name| name == INITIAL.as_bytes())
    );
}

#[test]
fn invalid_parts_of_initial_states_are_ignored_and_kept() {
    let bytes = with_initial_states(
        "<initialStates note=\"n\">text<initialState name=\"s\" value=\"A;x B;1 A X;1 ;2\"/>\
         <custom/></initialStates>",
    );
    let parsed = GinsimModel::read_bytes(&bytes).expect("only warnings");
    let messages: Vec<_> = parsed.warnings().iter().map(|w| w.message()).collect();
    let form = "expected a variable and its levels, separated by `;`";
    let expected = [
        format!("`A;x` in the initial state `s`: {form}"),
        format!("`A` in the initial state `s`: {form}"),
        "`X;1` in the initial state `s`: the variable does not exist".to_owned(),
        format!("`;2` in the initial state `s`: {form}"),
    ];
    assert_eq!(messages, expected);
    let mut model = parsed.into_value();
    check_writing(&model);
    let state = model.initial_states().next().expect("it is kept");
    assert_eq!(
        state.levels().map(|(id, _)| id).collect::<Vec<_>>(),
        ["B", "X"]
    );
    assert_eq!(
        model.unknown_elements().next().map(|e| e.name()),
        Some("custom")
    );

    // Text and unknown elements do not disturb the removal of a variable.
    model.remove_variable("B");
    check_writing(&model);
    let state = model.initial_states().next().expect("it is kept");
    assert_eq!(state.levels().count(), 1);
}

#[test]
fn a_file_with_unreadable_initial_states_is_kept_until_it_is_replaced() {
    for content in ["", "<initialStates>", "<other/>"] {
        let parsed = GinsimModel::read_bytes(&with_initial_states(content));
        let parsed = parsed.expect("only warnings");
        assert_eq!(parsed.warnings().len(), 1);
        assert_eq!(parsed.warnings()[0].code(), "invalid-initial-state");
        let mut model = parsed.into_value();
        assert_eq!(model.other_entries()[0].name(), INITIAL);
        assert_eq!(model.other_entries()[0].content(), content.as_bytes());
        check_writing(&model);

        let state = InitialState::new("s", [("A", vec![1])]).expect("valid");
        model
            .set_initial_states([state])
            .expect("the variable exists");
        assert!(model.other_entries().is_empty());
        check_writing(&model);
    }
}
