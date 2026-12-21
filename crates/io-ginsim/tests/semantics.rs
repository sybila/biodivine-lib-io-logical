//! The semantics of the rules: function tables from expression rules, from parameter entries and
//! from both, on hand-written fixtures.
//!
//! Every fixture here is hand-written from the shapes the reference corpus holds (the corpus
//! models themselves are never committed); `test-inputs/README.md` records what each fixture
//! mirrors. The tests assert the semantics documented in `docs/ginsim-semantics.md`: the edge
//! semantics of a colon reference (trap S3, corpus model 146), the level of the lowest regulating
//! edge for a reference without a colon, the disjunction of several expressions of one level, the
//! exhaustive reading of a parameter table, the base value as an implicit entry, the level
//! references of an interaction, and the level-wise maximum of the two encodings of a variable
//! that carries both.

mod common;

use std::collections::BTreeMap;

use biodivine_lib_io_ginsim::GinsimModel;

use common::{GINML, archive, ginml};

/// Reads a model from a graph string and fails the test with every diagnostic when it does not
/// read.
fn model_of(graph: &str) -> GinsimModel {
    let bytes = archive(&[(GINML, &ginml(graph))]);
    match GinsimModel::read_bytes(&bytes) {
        Ok(parsed) => parsed.into_value(),
        Err(e) => panic!("the fixture should read, but failed with: {e:?}"),
    }
}

/// A state as a map from variable id to level.
fn state(pairs: &[(&str, u32)]) -> BTreeMap<String, u32> {
    pairs
        .iter()
        .map(|(name, level)| (name.to_string(), *level))
        .collect()
}

/// The trap of the corpus: a level after a colon refers to an EDGE, not to a threshold.
///
/// Corpus model 146 (`SeparaseEsp1` → `PP2ACdc55`): `SeparaseEsp1` has two edges to `PP2ACdc55`,
/// edge 1 acting exactly at level 1 and edge 2 at level 2 and more, and its rule refers to the
/// edges. At level 2, `SeparaseEsp1:1` is false — the first edge does not act there — and GINsim's
/// own SBML export of the model agrees (the export of the transition of `PP2ACdc55` selects level
/// 1 at `SecurinPds1 = 1, SeparaseEsp1 = 2`, which the threshold reading `SeparaseEsp1 >= 1`
/// cannot give). The fixture holds the same structure.
#[test]
fn test_s3_a_level_after_a_colon_names_an_edge_not_a_threshold() {
    let model = model_of(
        r#"  <graph id="m" class="regulatory" nodeorder="SeparaseEsp1 SecurinPds1 PP2ACdc55">
    <node id="SeparaseEsp1" maxvalue="2"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="SecurinPds1" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="PP2ACdc55" maxvalue="2">
      <value val="2"><exp str="!SeparaseEsp1 | (SeparaseEsp1:1 &amp; SecurinPds1)"/></value>
      <value val="1"><exp str="!(!SeparaseEsp1 | (SeparaseEsp1:1 &amp; SecurinPds1))"/></value>
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
    <edge id="SeparaseEsp1:PP2ACdc55:1" from="SeparaseEsp1" to="PP2ACdc55" minvalue="1" maxvalue="1" sign="negative">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
    <edge id="SeparaseEsp1:PP2ACdc55:2" from="SeparaseEsp1" to="PP2ACdc55" minvalue="2" sign="negative">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
    <edge id="SecurinPds1:PP2ACdc55" from="SecurinPds1" to="PP2ACdc55" minvalue="1" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#,
    );

    // The two references on their own, at the levels that separate them.
    let only_first = model_of(
        r#"  <graph id="m" class="regulatory" nodeorder="A B">
    <node id="A" maxvalue="2"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="B" maxvalue="1">
      <value val="1"><exp str="A:1"/></value>
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
    <edge id="A:B:1" from="A" to="B" minvalue="1" maxvalue="1" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
    <edge id="A:B:2" from="A" to="B" minvalue="2" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#,
    );
    let first = only_first.update_function("B").expect("`B` has a rule");
    // `A:1` is the edge acting exactly at level 1: true at level 1, false at level 2.
    assert_eq!(first.select(&state(&[("A", 1)])), 1);
    assert_eq!(
        first.select(&state(&[("A", 2)])),
        0,
        "`A:1` is false at level 2"
    );
    assert_eq!(first.select(&state(&[("A", 0)])), 0);

    let only_second = model_of(
        r#"  <graph id="m" class="regulatory" nodeorder="A B">
    <node id="A" maxvalue="2"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="B" maxvalue="1">
      <value val="1"><exp str="A:2"/></value>
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
    <edge id="A:B:1" from="A" to="B" minvalue="1" maxvalue="1" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
    <edge id="A:B:2" from="A" to="B" minvalue="2" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#,
    );
    let second = only_second.update_function("B").expect("`B` has a rule");
    // `A:2` is the edge acting at level 2 and more: true at level 2, false at level 1.
    assert_eq!(second.select(&state(&[("A", 2)])), 1);
    assert_eq!(
        second.select(&state(&[("A", 1)])),
        0,
        "`A:2` is false at level 1"
    );

    // The whole function of `PP2ACdc55`, over every state, as GINsim's export gives it:
    // level 2 exactly when `SeparaseEsp1` is at 0, or at 1 together with `SecurinPds1`.
    let function = model.update_function("PP2ACdc55").expect("a rule");
    for (sec, sep, expected) in [
        (0, 0, 2),
        (0, 1, 1),
        (0, 2, 1),
        (1, 0, 2),
        (1, 1, 2),
        (1, 2, 1),
    ] {
        assert_eq!(
            function.select(&state(&[("SecurinPds1", sec), ("SeparaseEsp1", sep)])),
            expected,
            "at SecurinPds1 = {sec}, SeparaseEsp1 = {sep}"
        );
    }
    // The threshold reading would select level 2 at (1, 2) as well; the edge reading does not.
    assert_ne!(
        function.select(&state(&[("SecurinPds1", 1), ("SeparaseEsp1", 2)])),
        2
    );
}

/// A reference without a colon holds from the lowest level at which the source regulates the
/// variable; a reference with a colon falls back to a level reference when no edge names the
/// level.
#[test]
fn a_reference_without_a_colon_starts_at_the_lowest_regulating_level() {
    // `S` regulates `X` only at level 2 and more (the two edges start at 2 and at 3).
    let model = model_of(
        r#"  <graph id="m" class="regulatory" nodeorder="S X">
    <node id="S" maxvalue="3"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="X" maxvalue="1">
      <value val="1"><exp str="S"/></value>
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
    <edge id="S:X:1" from="S" to="X" minvalue="2" maxvalue="2" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
    <edge id="S:X:2" from="S" to="X" minvalue="3" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#,
    );
    let bare = model.update_function("X").expect("a rule");
    assert_eq!(
        bare.select(&state(&[("S", 1)])),
        0,
        "level 1 is below both edges"
    );
    assert_eq!(bare.select(&state(&[("S", 2)])), 1);
    assert_eq!(bare.select(&state(&[("S", 3)])), 1);

    // The colon references name the two edges by their explicit `minvalue`: `S:2` is the first
    // edge (it acts exactly at 2), `S:3` the second (at 3 and more).
    let edges_model = model_of(
        r#"  <graph id="m" class="regulatory" nodeorder="S X">
    <node id="S" maxvalue="3"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="X" maxvalue="1">
      <value val="1"><exp str="S:2"/></value>
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
    <edge id="S:X:1" from="S" to="X" minvalue="2" maxvalue="2" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
    <edge id="S:X:2" from="S" to="X" minvalue="3" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#,
    );
    let first_edge = edges_model.update_function("X").expect("a rule");
    assert_eq!(first_edge.select(&state(&[("S", 1)])), 0);
    assert_eq!(first_edge.select(&state(&[("S", 2)])), 1);
    assert_eq!(
        first_edge.select(&state(&[("S", 3)])),
        0,
        "the first edge ends at 2"
    );

    let second_model = model_of(
        r#"  <graph id="m" class="regulatory" nodeorder="S X">
    <node id="S" maxvalue="3"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="X" maxvalue="1">
      <value val="1"><exp str="S:3"/></value>
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
    <edge id="S:X:1" from="S" to="X" minvalue="2" maxvalue="2" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
    <edge id="S:X:2" from="S" to="X" minvalue="3" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#,
    );
    let second_edge = second_model.update_function("X").expect("a rule");
    assert_eq!(second_edge.select(&state(&[("S", 2)])), 0);
    assert_eq!(
        second_edge.select(&state(&[("S", 3)])),
        1,
        "the second edge runs from 3 on"
    );
}

/// When no edge from the source carries an explicit `minvalue`, a colon reference is a level
/// reference: it holds exactly at that level (corpus model 073, `Spi1:1` and `Spi1:2` in the rule
/// of `Egr2`, whose single edge carries no `minvalue`).
#[test]
fn a_colon_reference_without_a_named_edge_is_a_level_reference() {
    let model = model_of(
        r#"  <graph id="m" class="regulatory" nodeorder="S X">
    <node id="S" maxvalue="2"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="X" maxvalue="1">
      <value val="1"><exp str="S:1 | S:2"/></value>
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
    <edge id="S:X" from="S" to="X" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#,
    );
    let function = model.update_function("X").expect("a rule");
    // The single edge has no `minvalue`, so `S:1` and `S:2` are level references, and together
    // they cover the levels of `S` — but level 0 selects nothing.
    assert_eq!(function.select(&state(&[("S", 0)])), 0);
    assert_eq!(function.select(&state(&[("S", 1)])), 1);
    assert_eq!(function.select(&state(&[("S", 2)])), 1);

    // Alone, `S:1` holds exactly at level 1 — not from level 1 on.
    let alone = model_of(
        r#"  <graph id="m" class="regulatory" nodeorder="S X">
    <node id="S" maxvalue="2"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="X" maxvalue="1">
      <value val="1"><exp str="S:1"/></value>
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
    <edge id="S:X" from="S" to="X" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#,
    );
    let function = alone.update_function("X").expect("a rule");
    assert_eq!(function.select(&state(&[("S", 1)])), 1);
    assert_eq!(
        function.select(&state(&[("S", 2)])),
        0,
        "a level reference is one level"
    );
}

/// Several expressions of one level select the level when any of them holds (the disjunction the
/// corpus's 56 multi-expression levels rely on; corpus model 146's `Sic1` holds six of them).
#[test]
fn several_expressions_of_one_level_are_a_disjunction() {
    let model = model_of(
        r#"  <graph id="m" class="regulatory" nodeorder="A B X">
    <node id="A" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="B" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="X" maxvalue="1">
      <value val="1">
        <exp str="A"/>
        <exp str="B"/>
      </value>
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
  </graph>"#,
    );
    let function = model.update_function("X").expect("a rule");
    assert_eq!(function.select(&state(&[("A", 0), ("B", 0)])), 0);
    assert_eq!(function.select(&state(&[("A", 1), ("B", 0)])), 1);
    assert_eq!(function.select(&state(&[("A", 0), ("B", 1)])), 1);
    assert_eq!(function.select(&state(&[("A", 1), ("B", 1)])), 1);
}

/// The precedence of the operators: `!` binds tightest, then `&`, then `|`.
#[test]
fn the_operators_have_their_precedence() {
    let model = model_of(
        r#"  <graph id="m" class="regulatory" nodeorder="A B C X">
    <node id="A" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="B" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="C" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="X" maxvalue="1">
      <value val="1"><exp str="!A &amp; B | C"/></value>
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
  </graph>"#,
    );
    let function = model.update_function("X").expect("a rule");
    // (!A & B) | C
    for (a, b, c, expected) in [
        (0, 0, 0, 0),
        (0, 1, 0, 1),
        (1, 1, 0, 0),
        (1, 0, 1, 1),
        (0, 0, 1, 1),
        (1, 1, 1, 1),
    ] {
        assert_eq!(
            function.select(&state(&[("A", a), ("B", b), ("C", c)])),
            expected,
            "at A = {a}, B = {b}, C = {c}"
        );
    }
}

/// A parameter table is exhaustive: an entry selects its level when the edges it names act and
/// every edge it does not name does not (corpus model 152's `SHP2`).
#[test]
fn a_parameter_table_is_exhaustive() {
    let model = model_of(
        r#"  <graph id="m" class="regulatory" nodeorder="TCR CD28 cROS SHP2">
    <node id="TCR" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="CD28" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="cROS" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="SHP2" maxvalue="1">
      <parameter val="1"/>
      <parameter idActiveInteractions="SHP2:SHP2" val="1"/>
      <parameter idActiveInteractions="CD28:SHP2" val="1"/>
      <parameter idActiveInteractions="CD28:SHP2 SHP2:SHP2" val="1"/>
      <parameter idActiveInteractions="TCR:SHP2 SHP2:SHP2" val="1"/>
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
    <edge id="TCR:SHP2" from="TCR" to="SHP2" minvalue="1" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
    <edge id="CD28:SHP2" from="CD28" to="SHP2" minvalue="1" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
    <edge id="cROS:SHP2" from="cROS" to="SHP2" minvalue="1" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
    <edge id="SHP2:SHP2" from="SHP2" to="SHP2" minvalue="1" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#,
    );
    let function = model.update_function("SHP2").expect("a rule");
    // Level 1 exactly when `cROS` is inactive and either `TCR` is inactive or (`TCR` acts with
    // `CD28` and `SHP2` itself).
    for tcr in 0..=1 {
        for cd28 in 0..=1 {
            for cros in 0..=1 {
                for shp2 in 0..=1 {
                    let expected =
                        if cros == 0 && (tcr == 0 || (tcr == 1 && cd28 == 0 && shp2 == 1)) {
                            1
                        } else {
                            0
                        };
                    assert_eq!(
                        function.select(&state(&[
                            ("TCR", tcr),
                            ("CD28", cd28),
                            ("cROS", cros),
                            ("SHP2", shp2),
                        ])),
                        expected,
                        "at TCR = {tcr}, CD28 = {cd28}, cROS = {cros}, SHP2 = {shp2}"
                    );
                }
            }
        }
    }
}

/// The base value acts as an implicit entry with no interaction: it selects the base value when
/// no incoming edge acts (corpus model 197's `Dpp_1`, whose export gives level 1 at the state
/// where nothing acts).
#[test]
fn the_base_value_is_an_implicit_entry() {
    let model = model_of(
        r#"  <graph id="m" class="regulatory" nodeorder="CiA CiR En D">
    <node id="CiA" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="CiR" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="En" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="D" maxvalue="2" basevalue="1">
      <parameter idActiveInteractions="CiA_1_Dpp_1_0" val="2"/>
      <parameter idActiveInteractions="CiA_1_Dpp_1_0 CiR_1_Dpp_1_0" val="2"/>
      <parameter idActiveInteractions="En_1_Dpp_1_0 CiA_1_Dpp_1_0 CiR_1_Dpp_1_0" val="1"/>
      <parameter idActiveInteractions="En_1_Dpp_1_0 CiA_1_Dpp_1_0" val="1"/>
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
    <edge id="CiA_1_Dpp_1_0" from="CiA" to="D" minvalue="1" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
    <edge id="CiR_1_Dpp_1_0" from="CiR" to="D" minvalue="1" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
    <edge id="En_1_Dpp_1_0" from="En" to="D" minvalue="1" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#,
    );
    let function = model.update_function("D").expect("a rule");
    for cia in 0..=1 {
        for cir in 0..=1 {
            for en in 0..=1 {
                // The exhaustive reading of the four entries, then the base value.
                let e1 = cia == 1 && cir == 0 && en == 0; // level 2
                let e2 = cia == 1 && cir == 1 && en == 0; // level 2
                let e3 = cia == 1 && cir == 1 && en == 1; // level 1
                let e4 = cia == 1 && cir == 0 && en == 1; // level 1
                let base = cia == 0 && cir == 0 && en == 0; // level 1 (base value)
                let expected = if e1 || e2 {
                    2
                } else if e3 || e4 || base {
                    1
                } else {
                    0
                };
                assert_eq!(
                    function.select(&state(&[("CiA", cia), ("CiR", cir), ("En", en)])),
                    expected,
                    "at CiA = {cia}, CiR = {cir}, En = {en}"
                );
            }
        }
    }
}

/// A base value is a function even when the node carries no entry at all: the implicit entry is
/// the whole function (corpus model 158's `N`, whose export gives level 1 exactly when neither
/// incoming edge acts — section 6.3 of the semantics document).
#[test]
fn a_base_value_alone_is_a_function() {
    let model = model_of(
        r#"  <graph id="m" class="regulatory" nodeorder="CI Cro N">
    <node id="CI" maxvalue="2"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="Cro" maxvalue="3"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="N" maxvalue="1" basevalue="1"><nodevisualsetting x="10" y="20" style=""/></node>
    <edge id="CI_N_0" from="CI" to="N" minvalue="1" sign="negative">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
    <edge id="Cro_N_0" from="Cro" to="N" minvalue="2" sign="negative">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#,
    );
    // The parameter function exists and is the implicit entry; the merged function is it too.
    let parameter = model
        .parameter_update_function("N")
        .expect("reads")
        .expect("the base value is a parameter-based function");
    let merged = model.update_function("N").expect("a rule");
    assert_eq!(merged, parameter);
    // Level 1 exactly when neither edge acts: CI at 0 and Cro at 1 or less (model 158's export).
    for ci in 0..=2 {
        for cro in 0..=3 {
            let expected = if ci == 0 && cro <= 1 { 1 } else { 0 };
            assert_eq!(
                merged.select(&state(&[("CI", ci), ("Cro", cro)])),
                expected,
                "at CI = {ci}, Cro = {cro}"
            );
        }
    }
    // A variable with neither a rule nor a base value still fails.
    let without_base = model_of(
        r#"  <graph id="m" class="regulatory" nodeorder="A">
    <node id="A" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
  </graph>"#,
    );
    assert!(
        without_base
            .parameter_update_function("A")
            .unwrap()
            .is_none()
    );
    assert!(without_base.update_function("A").is_err());
}

/// An interaction `source:target:level` with no edge of that id is a level reference on the
/// source (corpus model 152's `mCa` and `cTR`).
#[test]
fn an_interaction_with_a_level_is_a_level_reference() {
    // `mCa`: one edge without an id suffix; the entries name levels 1 and 2 of `cCa`.
    let model = model_of(
        r#"  <graph id="m" class="regulatory" nodeorder="cCa mCa">
    <node id="cCa" maxvalue="2"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="mCa" maxvalue="2">
      <parameter idActiveInteractions="cCa:mCa:1" val="1"/>
      <parameter idActiveInteractions="cCa:mCa:2" val="2"/>
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
    <edge id="cCa:mCa" from="cCa" to="mCa" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#,
    );
    let function = model.update_function("mCa").expect("a rule");
    assert_eq!(function.select(&state(&[("cCa", 0)])), 0);
    assert_eq!(function.select(&state(&[("cCa", 1)])), 1);
    assert_eq!(function.select(&state(&[("cCa", 2)])), 2);

    // `cTR`: the entries mix a level reference and a real edge; the export of the model gives
    // level 1 at `cNADPH_NADP = 1`, at `cNADPH_NADP = 2` with `cTRX <= 1`, and level 2 at
    // `cNADPH_NADP = 2` with `cTRX = 2`.
    let ctr = model_of(
        r#"  <graph id="m" class="regulatory" nodeorder="cNADPH_NADP cTRX cTR">
    <node id="cNADPH_NADP" maxvalue="2"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="cTRX" maxvalue="2"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="cTR" maxvalue="2">
      <parameter idActiveInteractions="cNADPH_NADP:cTR:1" val="1"/>
      <parameter idActiveInteractions="cNADPH_NADP:cTR:1 cTRX:cTR" val="1"/>
      <parameter idActiveInteractions="cNADPH_NADP:cTR:2" val="1"/>
      <parameter idActiveInteractions="cNADPH_NADP:cTR:2 cTRX:cTR" val="2"/>
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
    <edge id="cTRX:cTR" from="cTRX" to="cTR" minvalue="2" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
    <edge id="cNADPH_NADP:cTR" from="cNADPH_NADP" to="cTR" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#,
    );
    let function = ctr.update_function("cTR").expect("a rule");
    for cn in 0..=2 {
        for trx in 0..=2 {
            let expected = if cn == 1 || (cn == 2 && trx <= 1) {
                1
            } else if cn == 2 && trx == 2 {
                2
            } else {
                0
            };
            assert_eq!(
                function.select(&state(&[("cNADPH_NADP", cn), ("cTRX", trx)])),
                expected,
                "at cNADPH_NADP = {cn}, cTRX = {trx}"
            );
        }
    }
}

/// A variable that carries both encodings gets the level-wise maximum of the two functions: the
/// corpus evidence is that GINsim's own exports compute exactly that (see
/// `docs/ginsim-semantics.md`). The fixture holds the shape of corpus model 151's `mdH`: the
/// expression rules give levels 1 and 2, the parameter table holds level 1 when nothing acts, and
/// the export gives the maximum.
#[test]
fn a_variable_with_both_encodings_takes_the_level_wise_maximum() {
    let model = model_of(
        r#"  <graph id="m" class="regulatory" nodeorder="ETC ATPSyn mdH">
    <node id="ETC" maxvalue="2"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="ATPSyn" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="mdH" maxvalue="2">
      <value val="2"><exp str="ETC &amp; !ATPSyn"/></value>
      <value val="1"><exp str="ETC &amp; ATPSyn"/></value>
      <parameter val="1"/>
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
    <edge id="ETC:mdH" from="ETC" to="mdH" minvalue="1" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
    <edge id="ATPSyn:mdH" from="ATPSyn" to="mdH" minvalue="1" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#,
    );
    let merged = model.update_function("mdH").expect("a rule");
    let expression = model
        .expression_update_function("mdH")
        .expect("a rule")
        .expect("the expression rules exist");
    let parameter = model
        .parameter_update_function("mdH")
        .expect("a rule")
        .expect("the parameter entries exist");
    for etc in 0..=2 {
        for atp in 0..=1 {
            let s = state(&[("ETC", etc), ("ATPSyn", atp)]);
            // The expression rules: level 2 at ETC and not ATPSyn, level 1 at ETC and ATPSyn.
            let e = if etc == 0 {
                0
            } else if atp == 0 {
                2
            } else {
                1
            };
            assert_eq!(
                expression.select(&s),
                e,
                "expression at ETC = {etc}, ATPSyn = {atp}"
            );
            // The parameter table: level 1 exactly when nothing acts.
            let p = if etc == 0 && atp == 0 { 1 } else { 0 };
            assert_eq!(
                parameter.select(&s),
                p,
                "parameter at ETC = {etc}, ATPSyn = {atp}"
            );
            // The maximum, and the merged function.
            assert_eq!(
                merged.select(&s),
                e.max(p),
                "merged at ETC = {etc}, ATPSyn = {atp}"
            );
        }
    }
    // The terms are ordered by descending level, the expression terms before the parameter ones
    // at equal level.
    let levels: Vec<u32> = merged.terms().iter().map(|term| term.level()).collect();
    assert_eq!(levels, vec![2, 1, 1]);
}

/// The diagnostics of the reading: every problem is reported, with its code.
#[test]
fn the_reading_reports_every_problem_with_its_code() {
    let codes = |graph: &str, id: &str| {
        let model = model_of(graph);
        let error = model
            .update_function(id)
            .expect_err("the rule should not read");
        error
            .diagnostics()
            .iter()
            .map(|d| d.code().to_string())
            .collect::<Vec<_>>()
    };

    // A reference to a variable the graph does not define.
    let graph = r#"  <graph id="m" class="regulatory" nodeorder="A X">
    <node id="A" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="X" maxvalue="1">
      <value val="1"><exp str="Ghost"/></value>
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
  </graph>"#;
    assert_eq!(codes(graph, "X"), vec!["unknown-variable"]);

    // Two edges with the same explicit `minvalue`: the colon reference is ambiguous.
    let graph = r#"  <graph id="m" class="regulatory" nodeorder="A X">
    <node id="A" maxvalue="2"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="X" maxvalue="1">
      <value val="1"><exp str="A:1"/></value>
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
    <edge id="A:X:1" from="A" to="X" minvalue="1" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
    <edge id="A:X:2" from="A" to="X" minvalue="1" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#;
    assert_eq!(codes(graph, "X"), vec!["ambiguous-edge-reference"]);

    // A number in an expression: the format has no constants.
    let graph = r#"  <graph id="m" class="regulatory" nodeorder="A X">
    <node id="A" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="X" maxvalue="1">
      <value val="1"><exp str="A &amp; 1"/></value>
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
  </graph>"#;
    assert_eq!(codes(graph, "X"), vec!["unexpected-constant"]);

    // A reference that ends with a colon and no level.
    let graph = r#"  <graph id="m" class="regulatory" nodeorder="A X">
    <node id="A" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="X" maxvalue="1">
      <value val="1"><exp str="A:"/></value>
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
  </graph>"#;
    assert_eq!(codes(graph, "X"), vec!["invalid-reference"]);

    // An interaction that matches no edge.
    let graph = r#"  <graph id="m" class="regulatory" nodeorder="A X">
    <node id="A" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="X" maxvalue="1">
      <parameter idActiveInteractions="Ghost:Nope" val="1"/>
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
  </graph>"#;
    assert_eq!(codes(graph, "X"), vec!["unresolvable-interaction"]);

    // An interaction that matches two edges.
    let graph = r#"  <graph id="m" class="regulatory" nodeorder="A X">
    <node id="A" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="X" maxvalue="1">
      <parameter idActiveInteractions="A:X" val="1"/>
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
    <edge id="A:X:1" from="A" to="X" minvalue="1" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
    <edge id="A:X:2" from="A" to="X" minvalue="1" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#;
    assert_eq!(codes(graph, "X"), vec!["ambiguous-edge-reference"]);

    // A variable with no update rule at all.
    let graph = r#"  <graph id="m" class="regulatory" nodeorder="A">
    <node id="A" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
  </graph>"#;
    assert_eq!(codes(graph, "A"), vec!["no-update-rule"]);

    // A variable the graph does not define.
    let graph = r#"  <graph id="m" class="regulatory" nodeorder="A">
    <node id="A" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
  </graph>"#;
    let model = model_of(graph);
    let error = model
        .update_function("Ghost")
        .expect_err("no such variable");
    assert_eq!(error.diagnostics()[0].code(), "unknown-variable");
}

/// Two problems of one rule are both reported, not only the first.
#[test]
fn both_problems_of_a_rule_are_reported() {
    let model = model_of(
        r#"  <graph id="m" class="regulatory" nodeorder="A X">
    <node id="A" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="X" maxvalue="1">
      <value val="1"><exp str="Ghost1 | Ghost2"/></value>
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
  </graph>"#,
    );
    let error = model
        .update_function("X")
        .expect_err("the rule should not read");
    assert_eq!(error.diagnostics().len(), 2);
    assert!(
        error
            .diagnostics()
            .iter()
            .all(|d| d.code() == "unknown-variable")
    );
}

/// A chain of a hundred thousand operators is an ordinary input: the rule reads, the function
/// evaluates and the tree drops without overflowing the stack. The walk runs on a thread with the
/// default stack, the way the repository's deep-input tests do.
#[test]
fn a_chain_of_a_hundred_thousand_operators_is_safe() {
    let handle = std::thread::spawn(|| {
        let mut text = String::with_capacity(400_000);
        text.push('A');
        for _ in 1..100_000 {
            // `&amp;` is the XML spelling of `&`; the reader gives the expression its `&`.
            text.push_str(" &amp; A");
        }
        let graph = format!(
            r#"  <graph id="m" class="regulatory" nodeorder="A X">
    <node id="A" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="X" maxvalue="1">
      <value val="1"><exp str="{text}"/></value>
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
  </graph>"#
        );
        let model = model_of(&graph);
        let function = model.update_function("X").expect("the rule reads");
        assert_eq!(function.select(&state(&[("A", 1)])), 1);
        assert_eq!(function.select(&state(&[("A", 0)])), 0);
        // Cloning and comparing the deep condition is safe too.
        let condition = function.terms()[0].condition().clone();
        drop(function);
        assert!(condition.evaluate(&state(&[("A", 1)])));
        let again = model.update_function("X").expect("the rule reads again");
        assert_eq!(condition, again.terms()[0].condition().clone());
    });
    handle.join().expect("the thread finishes");
}

/// An expression of the depth the converters write — the corpus's Booleanised models nest tens
/// of thousands of grouping constructs — parses: the limit is the one the `.bnet` and BooleanNet
/// dialects use, not the shared default.
#[test]
fn a_deeply_nested_expression_parses() {
    let mut text = String::new();
    for _ in 0..60_000 {
        text.push('!');
    }
    text.push('A');
    let graph = format!(
        r#"  <graph id="m" class="regulatory" nodeorder="A X">
    <node id="A" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="X" maxvalue="1">
      <value val="1"><exp str="{text}"/></value>
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
  </graph>"#
    );
    let model = model_of(&graph);
    let function = model
        .update_function("X")
        .expect("the deep expression parses");
    // The function of X is the negation chain over A: level 1 exactly when A is 0.
    assert!(!function.terms().is_empty());
}

/// Nesting deeper than the limit is a diagnostic, not an abort: a chain of negations is nesting.
#[test]
fn nesting_deeper_than_the_limit_is_a_diagnostic() {
    let mut text = String::new();
    for _ in 0..1_000_001 {
        text.push('!');
    }
    text.push('A');
    let graph = format!(
        r#"  <graph id="m" class="regulatory" nodeorder="A X">
    <node id="A" maxvalue="1"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="X" maxvalue="1">
      <value val="1"><exp str="{text}"/></value>
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
  </graph>"#
    );
    let model = model_of(&graph);
    let error = model
        .update_function("X")
        .expect_err("the nesting is too deep");
    assert!(
        error
            .diagnostics()
            .iter()
            .any(|d| d.code() == "nesting-too-deep"),
        "the diagnostics: {:?}",
        error.diagnostics()
    );
}

/// A bare reference to an edge whose `effects` start above level 1 and that carries no
/// `minvalue`: GINsim's exports read the reference at the lowest effect level (corpus model
/// 167's `Bin`, whose `Bap` edge has effects at levels 2 and 3 and whose two exports read the
/// bare `Bap` in the rule of `Bin` as `Bap >= 2`).
#[test]
fn a_bare_reference_reads_the_effect_levels_of_an_edge_without_minvalue() {
    let model = model_of(
        r#"  <graph id="m" class="regulatory" nodeorder="Bap Bin">
    <node id="Bap" maxvalue="3"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="Bin" maxvalue="2">
      <value val="1"><exp str="Bap"/></value>
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
    <edge id="Bin:Bap" from="Bin" to="Bap" effects="1:positive 2:positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
    <edge id="Bap:Bin" from="Bap" to="Bin" effects="2:positive 3:positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#,
    );
    let function = model.update_function("Bin").expect("a rule");
    for bap in 0..=3u32 {
        let expected = if bap >= 2 { 1 } else { 0 };
        assert_eq!(
            function.select(&state(&[("Bap", bap)])),
            expected,
            "at Bap = {bap}"
        );
    }
    // An edge whose effects start at level 1 reads as the format default: the two coincide.
    let model = model_of(
        r#"  <graph id="m" class="regulatory" nodeorder="Bap Bin">
    <node id="Bap" maxvalue="2"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="Bin" maxvalue="1">
      <value val="1"><exp str="Bap"/></value>
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
    <edge id="Bap:Bin" from="Bap" to="Bin" effects="1:positive 2:positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#,
    );
    let function = model.update_function("Bin").expect("a rule");
    for bap in 0..=2u32 {
        let expected = if bap >= 1 { 1 } else { 0 };
        assert_eq!(
            function.select(&state(&[("Bap", bap)])),
            expected,
            "at Bap = {bap}"
        );
    }
    // An edge with neither effects nor minvalue keeps the format default of 1.
    let model = model_of(
        r#"  <graph id="m" class="regulatory" nodeorder="Bap Bin">
    <node id="Bap" maxvalue="2"><nodevisualsetting x="0" y="0" style=""/></node>
    <node id="Bin" maxvalue="1">
      <value val="1"><exp str="Bap"/></value>
      <nodevisualsetting x="10" y="20" style=""/>
    </node>
    <edge id="Bap:Bin" from="Bap" to="Bin" sign="positive">
      <edgevisualsetting points="0,0" style=""/>
    </edge>
  </graph>"#,
    );
    let function = model.update_function("Bin").expect("a rule");
    for bap in 0..=2u32 {
        let expected = if bap >= 1 { 1 } else { 0 };
        assert_eq!(
            function.select(&state(&[("Bap", bap)])),
            expected,
            "at Bap = {bap}"
        );
    }
}
