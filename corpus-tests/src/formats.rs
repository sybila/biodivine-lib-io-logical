//! The formats, with the same functions for each of them.

use biodivine_lib_io_aeon::AeonModel;
use biodivine_lib_io_bma::BmaModel;
use biodivine_lib_io_bnet::BnetModel;
use biodivine_lib_io_booleannet::BooleannetModel;
use biodivine_lib_io_logical::{
    ConversionOptions, LogicalModel, aeon, bma, bnet, booleannet, maboss,
};
use biodivine_lib_io_maboss::{BndModel, RunConfigModel};
use std::error::Error;
use std::fmt::Display;
use std::str::FromStr;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub struct Format {
    pub name: &'static str,
    /// The name of the file, if the collection has the format.
    pub file: Option<&'static str>,
    /// Reads a model, and checks that writing keeps it.
    pub read: fn(&str) -> Result<LogicalModel>,
    /// Converts a model to a text of the format.
    pub write: fn(&LogicalModel) -> Result<String>,
}

/// The model in the first format that exists is compared with all other ones.
pub const FORMATS: &[Format] = &[
    Format {
        name: ".aeon",
        file: Some("model.aeon"),
        read: |text| Ok(aeon::to_logical(&read_text::<AeonModel>(text)?)?.into_value()),
        write: |model| write_text(aeon::from_logical(model, &options())?.into_value()),
    },
    Format {
        name: ".bnet",
        file: Some("model.bnet"),
        read: |text| Ok(bnet::to_logical(&read_text::<BnetModel>(text)?)?.into_value()),
        write: |model| write_text(bnet::from_logical(model, &options())?.into_value()),
    },
    Format {
        name: "BooleanNet",
        file: Some("model.booleannet.txt"),
        read: |text| Ok(booleannet::to_logical(&read_text::<BooleannetModel>(text)?)?.into_value()),
        write: |model| write_text(booleannet::from_logical(model, &options())?.into_value()),
    },
    Format {
        name: "BMA",
        file: Some("model.bma.json"),
        read: read_bma,
        write: |model| {
            let model = bma::from_logical(model, &options())?.into_value();
            Ok(model.to_json_string()?)
        },
    },
    Format {
        name: "MaBoSS",
        file: None,
        read: read_maboss,
        write: |model| {
            let (network, config) = maboss::from_logical(model, &options())?.into_value();
            Ok(format!("{network}{SEPARATOR}{config}"))
        },
    },
];

/// Divides the two files of a MaBoSS model.
const SEPARATOR: &str = "\n// configuration\n";

fn options() -> ConversionOptions {
    ConversionOptions::default()
}

fn write_text(model: impl Display) -> Result<String> {
    Ok(model.to_string())
}

fn read_text<T>(text: &str) -> Result<T>
where
    T: FromStr<Err: Error + 'static> + Display + PartialEq,
{
    let model: T = text.parse()?;
    check_same(&model, &model.to_string().parse()?)?;
    Ok(model)
}

fn check_same<T: PartialEq>(model: &T, again: &T) -> Result<()> {
    if model == again {
        return Ok(());
    }
    Err("the model is different after it is written and read again".into())
}

fn read_bma(text: &str) -> Result<LogicalModel> {
    let model = BmaModel::from_json_string(text)?;
    check_same(
        &model,
        &BmaModel::from_json_string(&model.to_json_string()?)?,
    )?;
    Ok(bma::to_logical(&model)?.into_value())
}

fn read_maboss(text: &str) -> Result<LogicalModel> {
    let (network, config) = text.split_once(SEPARATOR).ok_or("there is no separator")?;
    let network: BndModel = read_text(network)?;
    let config: RunConfigModel = read_text(config)?;
    Ok(maboss::to_logical(&network, &config)?.into_value())
}
