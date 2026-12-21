//! Defect D14: the reference reader lost comments (every `#` line was dropped when the network
//! was built) and read `#!` annotations with a separate function, so they were not part of the
//! model. In this crate comments and annotations are elements of the model, in file order, and
//! they survive printing.

use biodivine_lib_io_aeon::{AeonModel, Annotation};

/// Comments and annotations are part of the model, in file order, interleaved with the
/// regulations and functions.
#[test]
fn test_d14_comments_and_annotations_are_part_of_the_model() {
    let source = "\
# the first comment
#! layout : v_a : 10,20
v_a -> v_b
# between the lines
#! property : AG (problem => AF apoptosis)
v_b -| v_a
$v_a: v_b
# the last comment
";
    let model = AeonModel::parse(source).expect("valid").into_value();

    // The comments, in order, as the text after the `#`.
    assert_eq!(
        model.comments().collect::<Vec<_>>(),
        [
            " the first comment",
            " between the lines",
            " the last comment",
        ]
    );

    // The annotations, in order, parsed into their path and value.
    let annotations: Vec<_> = model.annotations().collect();
    assert_eq!(annotations.len(), 2);
    assert_eq!(annotations[0].path(), ["layout", "v_a"]);
    assert_eq!(annotations[0].value(), "10,20");
    assert_eq!(annotations[1].path(), ["property"]);
    assert_eq!(annotations[1].value(), "AG (problem => AF apoptosis)");

    // Printing keeps every line in the file order (the annotation spacing is canonicalised —
    // whitespace inside an annotation line is not information), and parsing the printing gives
    // the same model: the round trip of 3.3. The element order of the model — including where
    // the comments and annotations sit between the regulations — is part of that equality.
    let printed = model.to_string();
    assert_eq!(
        printed,
        "\
# the first comment
#!layout:v_a:10,20
v_a -> v_b
# between the lines
#!property:AG (problem => AF apoptosis)
v_b -| v_a
$v_a: v_b
# the last comment
"
    );
    let again = AeonModel::parse(&printed)
        .expect("still valid")
        .into_value();
    assert_eq!(again, model);
}

/// The annotation language: plain and escaped path segments, plain and escaped values, empty
/// values, empty paths — and the round trip of every shape.
#[test]
fn test_d14_annotation_shapes_round_trip() {
    let lines = [
        "#! key : value",
        "#!key:value",
        "#! key_1 : key_2 : value",
        "#!`complex/k:e:y`:#`complex:{value}`#",
        "#! is_multivalued",
        "#!is_multivalued:var_1:",
        "#!",
        "#! :",
        "#! note : #`a value with a colon: inside`#",
        "#! spaced : #` leading and trailing `#",
        "#! empty :",
    ];
    let source = lines.join("\n") + "\n";
    let model = AeonModel::parse(&source).expect("valid").into_value();
    let annotations: Vec<_> = model.annotations().collect();
    assert_eq!(annotations.len(), lines.len());

    // Spot checks of the parse.
    assert_eq!(annotations[0].path(), ["key"]);
    assert_eq!(annotations[0].value(), "value");
    assert_eq!(annotations[3].path(), ["complex/k:e:y"]);
    assert_eq!(annotations[3].value(), "complex:{value}");
    assert_eq!(annotations[4].path(), Vec::<String>::new());
    assert_eq!(annotations[4].value(), "is_multivalued");
    assert_eq!(annotations[5].path(), ["is_multivalued", "var_1"]);
    assert_eq!(annotations[5].value(), "");
    assert_eq!(annotations[6].path(), Vec::<String>::new());
    assert_eq!(annotations[6].value(), "");
    assert_eq!(annotations[8].value(), "a value with a colon: inside");
    assert_eq!(annotations[9].value(), " leading and trailing ");

    // The printing parses back to the same annotations.
    let printed = model.to_string();
    let again = AeonModel::parse(&printed)
        .expect("still valid")
        .into_value();
    assert_eq!(again, model);
}

/// A constructed annotation is written in a form that parses back to itself, including the
/// escapes.
#[test]
fn test_d14_constructed_annotations_round_trip() {
    let model = AeonModel::parse("a -> b\n").expect("valid").into_value();
    let mut model = model;
    model.add_annotation(Annotation::new(vec!["note".to_string()], "a:b".to_string()).unwrap());
    model.add_annotation(Annotation::new(vec!["x y".to_string()], "v".to_string()).unwrap());
    model.add_annotation(Annotation::new(vec![], "".to_string()).unwrap());
    model.add_comment(" a normal comment").unwrap();

    let printed = model.to_string();
    let again = AeonModel::parse(&printed)
        .expect("still valid")
        .into_value();
    assert_eq!(again, model);
}
