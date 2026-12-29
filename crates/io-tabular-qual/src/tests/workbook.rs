use super::reading::tempfile;
use super::{SPECIES, read, rules};
use crate::{
    Expression, OtherSheet, ParseError, Parsed, ReadError, TabularQualModel, WorkbookOptions,
    WriteError,
};
use std::path::Path;

fn read_bytes(bytes: &[u8]) -> Result<Parsed<TabularQualModel>, ParseError> {
    TabularQualModel::read_workbook_bytes(bytes, &WorkbookOptions::default())
}

fn first_code(bytes: &[u8], options: &WorkbookOptions) -> String {
    let error = TabularQualModel::read_workbook_bytes(bytes, options).expect_err("not valid");
    error.first().code().to_owned()
}

/// The row, the column and the text of a cell.
type TextCell<'a> = (u32, u16, &'a str);

/// A workbook with the given sheets, where every cell is a text.
fn workbook(sheets: &[(&str, &[TextCell])]) -> Vec<u8> {
    let mut workbook = rust_xlsxwriter::Workbook::new();
    for (name, cells) in sheets {
        let worksheet = workbook.add_worksheet();
        worksheet.set_name(*name).expect("a valid name");
        for (row, column, text) in *cells {
            worksheet
                .write_string(*row, *column, *text)
                .expect("a valid cell");
        }
    }
    workbook.save_to_buffer().expect("a valid workbook")
}

#[test]
fn cells_of_all_types_are_read() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/cells.xlsx");
    let options = WorkbookOptions::default();
    let parsed = TabularQualModel::read_workbook_path(&path, &options).expect("valid");
    let warnings = parsed.warnings().iter();
    let warnings: Vec<_> = warnings
        .map(|warning| format!("{} {}", warning.code(), warning.position()))
        .collect();
    assert_eq!(warnings, ["unknown-column 1:8", "unnamed-column 4:12"]);

    let model = parsed.into_value();
    let [a, b] = model.species() else {
        panic!("expected two species, found {:?}", model.species());
    };
    assert_eq!(a.constant(), Some(false));
    assert_eq!((a.initial_level(), a.max_level()), (Some(0), Some(2)));
    assert_eq!(a.notes().collect::<Vec<_>>(), ["line 1\nline 2"]);
    assert_eq!(a.other_cells().collect::<Vec<_>>(), [("Lab", "0.5")]);
    assert_eq!(b.constant(), Some(true));
    assert_eq!(rules(&model), ["TRUE", "!\"NF-kB\" & A >= 2", "A"]);
    assert_eq!(model.transitions()[0].level(), 2);
    assert_eq!(model.other_sheets()[0].rows(), [["", "", "A note"]]);
}

#[test]
fn a_workbook_contains_the_same_model_as_csv_files() {
    let mut model = read(&[
        (
            "Species.csv",
            "Species_ID,Name,Notes1\nA,\" x \",\"1\r\n2\t\u{1}_x0041_\"\nB,<&>,\n",
        ),
        ("Transitions.csv", "Target,Level,Rule\nA,2,B:1\n"),
        ("Interactions.csv", "Target,Source\nA,B\n"),
        ("Model.csv", "Model_ID,1\n"),
        ("README.csv", "\" \",a\n\nb\n"),
    ])
    .into_value();
    let bytes = model.write_workbook_bytes().expect("valid");
    assert_eq!(read_bytes(&bytes).expect("valid").value(), &model);

    let path = tempfile("model.xlsx");
    model.write_workbook_path(&path).expect("the path is valid");
    let options = WorkbookOptions::default();
    let again = TabularQualModel::read_workbook_path(&path, &options).expect("valid");
    assert_eq!(again.value(), &model);
    std::fs::remove_file(&path).expect("the file exists");
    let result = TabularQualModel::read_workbook_path(&path, &options);
    assert!(matches!(result, Err(ReadError::Io(_))));

    // Excel has limits for the length of a name and of a cell.
    let mut other = model.clone();
    let sheet = OtherSheet::new(&"a".repeat(32), Vec::new()).expect("valid");
    other.add_other_sheet(sheet).expect("valid");
    model.info_mut().add_note(&"a".repeat(32_768));
    let mut many = other.clone();
    for index in 0..256 {
        let sheet = OtherSheet::new(&format!("s{index}"), Vec::new()).expect("valid");
        many.add_other_sheet(sheet).expect("valid");
    }
    many.remove_other_sheet(1);
    for model in [model, other, many] {
        let result = model.write_workbook_bytes();
        assert!(matches!(result, Err(WriteError::InvalidWorkbook { .. })));
    }
}

#[test]
fn positions_are_rows_and_columns() {
    let bytes = workbook(&[
        ("Species", &[(0, 0, "Species_ID"), (1, 0, "A")]),
        (
            "Transitions",
            &[
                (0, 1, "Target"),
                (0, 3, "Rule"),
                (4, 1, "A"),
                (4, 3, "A & C"),
            ],
        ),
    ]);
    let error = read_bytes(&bytes).expect_err("`C` is not a species");
    assert_eq!(error.first().code(), "unknown-species");
    assert_eq!(error.first().position().to_string(), "5:4");
}

#[test]
fn the_spans_of_a_rule_refer_to_the_cell() {
    let bytes = workbook(&[
        ("Species", &[(0, 0, "Species_ID"), (1, 0, "A")]),
        (
            "Transitions",
            &[
                (0, 0, "Target"),
                (0, 1, "Rule"),
                (1, 0, "A"),
                (1, 1, "  A "),
            ],
        ),
    ]);
    let model = read_bytes(&bytes).expect("valid").into_value();
    let Expression::Identifier { span, .. } = model.transitions()[0].rule() else {
        panic!("the rule is a name");
    };
    assert_eq!((span.start(), span.end()), (2, 3));
}

#[test]
fn a_comment_of_the_archive_can_have_any_content() {
    let mut bytes = workbook(&[
        ("Species", &[(0, 0, "Species_ID"), (1, 0, "A")]),
        ("Transitions", &[(0, 0, "Target"), (0, 1, "Rule")]),
    ]);
    let comment = b"a PK\x05\x06 b";
    let start = bytes.len() - 2;
    bytes[start] = u8::try_from(comment.len()).expect("the comment is short");
    bytes.extend(comment);
    let model = read_bytes(&bytes).expect("valid").into_value();
    assert_eq!(model.species().len(), 1);
}

#[test]
fn damaged_files_are_rejected() {
    let bytes = workbook(&[("Species", &[(0, 0, "Species_ID")])]);
    let options = WorkbookOptions::default();
    assert_eq!(first_code(SPECIES.as_bytes(), &options), "invalid-workbook");
    assert_eq!(first_code(b"PK\x05\x06", &options), "invalid-workbook");
    for length in 0..bytes.len() {
        assert_eq!(first_code(&bytes[..length], &options), "invalid-workbook");
    }
    // Changed bytes can be valid, but there is no panic.
    for index in 0..bytes.len() {
        let mut changed = bytes.clone();
        changed[index] ^= 0x55;
        let _ = read_bytes(&changed);
    }
}

#[test]
fn large_workbooks_are_rejected() {
    // One cell at the end of each row needs memory for the whole row.
    let sparse: Vec<_> = (0..1000).map(|row| (row, 16_383, "x")).collect();
    let bytes = workbook(&[("Species", &sparse)]);
    let options = WorkbookOptions::default();
    assert_eq!(first_code(&bytes, &options), "workbook-too-large");

    // The same text in many cells is only once in the file.
    let text = "x".repeat(30_000);
    let repeated: Vec<_> = (0..1000).map(|row| (row, 0, text.as_str())).collect();
    let bytes = workbook(&[("Lab", &repeated)]);
    let options = options.with_max_unpacked_bytes(10_000_000);
    assert_eq!(options.max_unpacked_bytes(), 10_000_000);
    assert_eq!(first_code(&bytes, &options), "workbook-too-large");
    let options = WorkbookOptions::default().with_max_unpacked_bytes(1000);
    assert_eq!(first_code(&bytes, &options), "workbook-too-large");

    // When an archive declares wrong sizes, reading stops at them. Each size is in two places.
    let mut bytes = bytes;
    for index in 0..bytes.len() - 4 {
        let size = match &bytes[index..index + 4] {
            b"PK\x03\x04" => index + 22,
            b"PK\x01\x02" => index + 24,
            _ => continue,
        };
        bytes[size..size + 4].copy_from_slice(&[1, 0, 0, 0]);
    }
    assert_eq!(first_code(&bytes, &options), "invalid-workbook");

    let names: Vec<String> = (0..257).map(|index| format!("s{index}")).collect();
    let sheets: Vec<(&str, &[_])> = names.iter().map(|name| (name.as_str(), &[][..])).collect();
    let options = WorkbookOptions::default();
    assert_eq!(
        first_code(&workbook(&sheets), &options),
        "workbook-too-large"
    );
}
