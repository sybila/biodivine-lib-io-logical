//! The formats, with the same functions for each of them.

use biodivine_lib_io_aeon::AeonModel;
use biodivine_lib_io_bma::BmaModel;
use biodivine_lib_io_bnet::BnetModel;
use biodivine_lib_io_booleannet::BooleannetModel;
use biodivine_lib_io_ginsim::GinsimModel;
use biodivine_lib_io_logical::{
    ConversionOptions, LogicalModel, VariableName, aeon, bma, bnet, booleannet, ginsim, maboss,
    sbml, tabular_qual,
};
use biodivine_lib_io_maboss::{BndModel, RunConfigModel};
use biodivine_lib_io_tabular_qual::TabularQualModel;
use biodivine_lib_sbml::Sbml;
use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::Display;
use std::str::FromStr;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub struct Format {
    pub name: &'static str,
    /// The name of the file, if the collection has the format.
    pub file: Option<&'static str>,
    /// Whether the format only has the levels 0 and 1.
    pub is_boolean: bool,
    /// Reads a model, and checks that writing keeps it.
    pub read: fn(&[u8]) -> Result<LogicalModel>,
    /// Converts a model to a file of the format.
    pub write: fn(&LogicalModel) -> Result<Vec<u8>>,
}

/// The model in the first format that exists is compared with all other ones.
pub const FORMATS: &[Format] = &[
    Format {
        name: ".aeon",
        file: Some("model.aeon"),
        is_boolean: true,
        read: |text| Ok(aeon::to_logical(&read_text::<AeonModel>(text)?)?.into_value()),
        write: |model| write_text(aeon::from_logical(model, &options())?.into_value()),
    },
    Format {
        name: ".bnet",
        file: Some("model.bnet"),
        is_boolean: true,
        read: |text| Ok(bnet::to_logical(&read_text::<BnetModel>(text)?)?.into_value()),
        write: |model| write_text(bnet::from_logical(model, &options())?.into_value()),
    },
    Format {
        name: "BooleanNet",
        file: Some("model.booleannet.txt"),
        is_boolean: true,
        read: |text| Ok(booleannet::to_logical(&read_text::<BooleannetModel>(text)?)?.into_value()),
        write: |model| write_text(booleannet::from_logical(model, &options())?.into_value()),
    },
    Format {
        name: "BMA",
        file: Some("model.bma.json"),
        is_boolean: false,
        read: read_bma,
        write: |model| {
            let model = bma::from_logical(model, &options())?.into_value();
            Ok(model.to_json_string()?.into_bytes())
        },
    },
    Format {
        name: "MaBoSS",
        file: None,
        is_boolean: true,
        read: read_maboss,
        write: |model| {
            let (network, config) = maboss::from_logical(model, &options())?.into_value();
            write_text(format!("{network}{SEPARATOR}{config}"))
        },
    },
    Format {
        name: "GINsim",
        file: Some("model.zginml"),
        is_boolean: false,
        read: read_ginsim,
        write: |model| {
            Ok(ginsim::from_logical(model, &options())?
                .into_value()
                .write_bytes())
        },
    },
    Format {
        name: "TabularQual",
        file: None,
        is_boolean: false,
        read: read_tabular_qual,
        write: |model| {
            let model = tabular_qual::from_logical(model, &options())?.into_value();
            let parts = model.write_parts().into_iter();
            let texts: Vec<_> = parts.flat_map(|(name, text)| [name, text]).collect();
            write_text(texts.join(PART_SEPARATOR))
        },
    },
    Format {
        name: SBML,
        file: Some("model.sbml"),
        is_boolean: false,
        read: read_sbml,
        write: |model| {
            write_text(
                sbml::from_logical(model, &options())?
                    .into_value()
                    .to_xml_string()?,
            )
        },
    },
];

pub const SBML: &str = "SBML-qual";

/// Divides the two files of a MaBoSS model.
const SEPARATOR: &str = "\n// configuration\n";

/// Divides the names and contents of the CSV files of a TabularQual model.
const PART_SEPARATOR: &str = "\0";

fn options() -> ConversionOptions {
    ConversionOptions::default()
}

fn write_text(model: impl Display) -> Result<Vec<u8>> {
    Ok(model.to_string().into_bytes())
}

fn read_text<T>(text: &[u8]) -> Result<T>
where
    T: FromStr<Err: Error + 'static> + Display + PartialEq,
{
    let model: T = str::from_utf8(text)?.parse()?;
    check_same(&model, &model.to_string().parse()?)?;
    Ok(model)
}

fn check_same<T: PartialEq>(model: &T, again: &T) -> Result<()> {
    if model == again {
        return Ok(());
    }
    Err("the model is different after it is written and read again".into())
}

fn read_bma(text: &[u8]) -> Result<LogicalModel> {
    let model = BmaModel::from_json_string(str::from_utf8(text)?)?;
    check_same(
        &model,
        &BmaModel::from_json_string(&model.to_json_string()?)?,
    )?;
    Ok(bma::to_logical(&model)?.into_value())
}

fn read_maboss(text: &[u8]) -> Result<LogicalModel> {
    let (network, config) = str::from_utf8(text)?
        .split_once(SEPARATOR)
        .ok_or("there is no separator")?;
    let network: BndModel = read_text(network.as_bytes())?;
    let config: RunConfigModel = read_text(config.as_bytes())?;
    Ok(maboss::to_logical(&network, &config)?.into_value())
}

/// Many formats do not allow `-` in names, so it is replaced by `_`.
fn read_ginsim(file: &[u8]) -> Result<LogicalModel> {
    let model = GinsimModel::read_bytes(file)?.into_value();
    check_same(
        &model,
        &GinsimModel::read_bytes(&model.write_bytes())?.into_value(),
    )?;
    let mut model = ginsim::to_logical(&model)?.into_value();
    let mut names = BTreeMap::new();
    for variable in model.variables() {
        let name = VariableName::new(variable.name().as_str().replace('-', "_"))?;
        names.insert(variable.name().clone(), name);
    }
    model.rename_variables(&names)?;
    Ok(model)
}

/// Workbooks are not used, because the cells of Excel are too short for some models.
fn read_tabular_qual(text: &[u8]) -> Result<LogicalModel> {
    let texts: Vec<_> = str::from_utf8(text)?.split(PART_SEPARATOR).collect();
    let (parts, _) = texts.as_chunks();
    let parts = parts.iter().map(|[name, text]| (name, text));
    let model = TabularQualModel::read_parts(parts)?.into_value();
    let again = TabularQualModel::read_parts(model.write_parts())?.into_value();
    check_same(&model, &again)?;
    Ok(tabular_qual::to_logical(&model)?.into_value())
}

/// The crate `biodivine-lib-sbml` has its own tests, so writing is not checked again.
fn read_sbml(text: &[u8]) -> Result<LogicalModel> {
    let document = Sbml::read_str(str::from_utf8(text)?)?;
    Ok(sbml::to_logical(&document)?.into_value())
}
