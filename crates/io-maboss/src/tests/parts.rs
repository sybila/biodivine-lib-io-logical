//! Tests of models with several files.

use super::{config, network};
use crate::{MaBoSSModel, ModelError};

#[test]
fn the_files_keep_their_names_and_order() {
    let files = [
        ("b.cfg", "$a = 1;\n"),
        ("dir/M.BND", "node A {\n}\n"),
        ("a.CFG", "$a = 2;\n"),
    ];
    let mut model = MaBoSSModel::read_parts(files).expect("valid").into_value();
    assert_eq!(model.network_name(), "dir/M.BND");
    let names: Vec<&str> = model.configs().map(|(name, _)| name).collect();
    assert_eq!(names, ["b.cfg", "a.CFG"]);
    let written = model.write_parts();
    assert_eq!(written[0], (files[1].0.to_owned(), files[1].1.to_owned()));
    assert_eq!(
        MaBoSSModel::read_parts(written).unwrap().into_value(),
        model
    );

    *model.network_mut() = network("B : 1");
    *model.config_mut("a.CFG").expect("there is a file") = config("");
    assert!(model.config_mut("c.cfg").is_none());
    assert!(model.network().find_node("B").is_some());
    assert_eq!(model.write_parts()[2].1, "");
}

#[test]
fn problems_of_all_files_are_reported() {
    let problems = |files: &[(&str, &str)]| {
        let error = MaBoSSModel::read_parts(files.iter().copied()).expect_err("invalid");
        let problems = error.diagnostics().iter();
        let problems = problems.map(|d| {
            let file = d.message().split_once(": ").map_or("", |(file, _)| file);
            format!("{} {file} {}", d.code(), d.position())
        });
        problems.collect::<Vec<_>>()
    };
    assert_eq!(problems(&[]), ["missing-bnd-part  1:1"]);
    assert_eq!(
        problems(&[("a.bnd", "A : B"), ("b.bnd", "A :\n1 1")]),
        ["unexpected-token b.bnd 2:3", "multiple-bnd-parts  1:1"]
    );
    assert_eq!(
        problems(&[
            ("a.cfg", "a"),
            ("a.cfg", ""),
            ("b.cfg", ""),
            ("b.cfg", ""),
            ("c.txt", ""),
            ("m.bnd", "")
        ]),
        [
            "unexpected-end-of-input a.cfg 1:2",
            "unexpected-part a.cfg 1:1",
            "unexpected-part b.cfg 1:1",
            "unexpected-part c.txt 1:1"
        ]
    );
}

#[test]
fn invalid_file_names_are_rejected() {
    let is_invalid = |error| matches!(error, ModelError::InvalidFileName { .. });
    assert!(is_invalid(
        MaBoSSModel::new("a.cfg", network("")).unwrap_err()
    ));
    let mut model = MaBoSSModel::new("a.bnd", network("")).expect("valid");
    assert!(is_invalid(
        model.add_config("a.bnd", config("")).unwrap_err()
    ));
    assert_eq!(model.add_config("a.cfg", config("")), Ok(()));
    assert!(is_invalid(
        model.add_config("a.cfg", config("")).unwrap_err()
    ));
    assert_eq!(model.configs().count(), 1);
}
