//! The initial states and the inputs: the `initialState` entry beside the model document.

mod common;

use biodivine_lib_io_ginsim::GinsimModel;
use common::*;

#[test]
fn initial_states_and_inputs_are_read_with_their_assignments() {
    let ginml = minimal_ginml();
    let initial = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<initialStates>\n\
  <initialState name=\"initState_1\" value=\"A;1 B;0\"/>\n\
  <initialState name=\"initState_2\" value=\"A;0 B;1\"/>\n\
  <input name=\"input_1\" value=\"A;0\"/>\n\
</initialStates>\n";
    let model = read_ok(&archive(&[(GINML, &ginml), (INITIAL, initial)]));
    let conditions = model
        .initial_conditions()
        .expect("the archive holds initial states");

    assert_eq!(conditions.states().len(), 2);
    assert_eq!(conditions.states()[0].name(), Some("initState_1"));
    let assignments: Vec<(&str, u32)> = conditions.states()[0]
        .assignments()
        .iter()
        .map(|a| (a.variable(), a.level()))
        .collect();
    assert_eq!(assignments, [("A", 1), ("B", 0)]);
    assert_eq!(conditions.states()[0].value(), "A;1 B;0");

    assert_eq!(conditions.inputs().len(), 1);
    assert_eq!(conditions.inputs()[0].name(), Some("input_1"));

    // The entry itself is kept as bytes, beside the model document.
    assert_eq!(
        model.find_entry(INITIAL).unwrap().bytes(),
        initial.as_bytes()
    );
}

#[test]
fn an_initial_state_without_a_name_keeps_no_name() {
    let ginml = minimal_ginml();
    let initial = "<initialStates><initialState value=\"A;1\"/></initialStates>";
    let model = read_ok(&archive(&[(GINML, &ginml), (INITIAL, initial)]));
    let state = &model.initial_conditions().unwrap().states()[0];
    assert_eq!(state.name(), None);
    assert_eq!(state.assignments().len(), 1);
}

#[test]
fn an_empty_initial_states_entry_reads_as_no_states() {
    let ginml = minimal_ginml();
    let model = read_ok(&archive(&[
        (GINML, &ginml),
        (
            INITIAL,
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<initialStates/>\n",
        ),
    ]));
    let conditions = model.initial_conditions().expect("the entry reads");
    assert!(conditions.states().is_empty());
    assert!(conditions.inputs().is_empty());
}

#[test]
fn an_archive_without_the_entry_has_no_initial_conditions() {
    let model = minimal_model();
    assert!(model.initial_conditions().is_none());
}

#[test]
fn a_token_that_is_not_a_name_and_a_level_is_reported_and_kept() {
    let ginml = minimal_ginml();
    let initial =
        "<initialStates><initialState name=\"s\" value=\"A;1 CDH1;1;2\"/></initialStates>";
    let parsed = GinsimModel::read_bytes(&archive(&[(GINML, &ginml), (INITIAL, initial)]))
        .expect("the model reads with a warning");
    assert_eq!(parsed.warnings().len(), 1);
    assert_eq!(parsed.warnings()[0].code(), "malformed-initial-assignment");
    let model = parsed.into_value();
    let state = &model.initial_conditions().unwrap().states()[0];
    // The well-formed token is read; the other stays, as written.
    let assignments: Vec<(&str, u32)> = state
        .assignments()
        .iter()
        .map(|a| (a.variable(), a.level()))
        .collect();
    assert_eq!(assignments, [("A", 1)]);
    assert_eq!(state.malformed_tokens(), ["CDH1;1;2"]);
    assert_eq!(state.value(), "A;1 CDH1;1;2");
}

#[test]
fn an_unreadable_initial_states_entry_is_a_warning_and_stays_as_bytes() {
    let ginml = minimal_ginml();
    let initial = "<initialStates><oops>";
    let parsed = GinsimModel::read_bytes(&archive(&[(GINML, &ginml), (INITIAL, initial)]))
        .expect("the model reads without initial states");
    assert_eq!(parsed.warnings().len(), 1);
    assert_eq!(parsed.warnings()[0].code(), "invalid-auxiliary-document");
    let model = parsed.into_value();
    assert!(model.initial_conditions().is_none());
    // The entry is kept exactly as the archive holds it.
    assert_eq!(
        model.find_entry(INITIAL).unwrap().bytes(),
        initial.as_bytes()
    );
}
