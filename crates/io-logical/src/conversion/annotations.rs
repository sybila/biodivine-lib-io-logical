//! The `#!` annotations of `.aeon` files, which other text formats can have in their comments.
//!
//! They hold the name of the model (`#!name:...`) and the [`Property`] values of the model and its parts.
//! The path of a property starts with the object that it belongs to: `variable:a:`, `regulation:a:b:`
//! or `function:f:`. Without this, or when there is no such object, it belongs to the model.

use crate::conversion::log::Log;
use crate::{Annotations, LogicalModel, Property};
use biodivine_lib_io_core::Annotation;
use std::collections::HashMap;

const NAME: &str = "name";
const VARIABLE: &str = "variable";
const REGULATION: &str = "regulation";
const FUNCTION: &str = "function";

/// The position of an object in the list of the model.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Object {
    Model,
    Variable(usize),
    Regulation(usize),
    Function(usize),
}

/// The objects that can have annotations, by their names in the file.
#[derive(Default)]
struct Objects {
    variables: HashMap<String, usize>,
    regulations: HashMap<(String, String), usize>,
    functions: HashMap<String, usize>,
}

impl Objects {
    /// The object that the annotation belongs to, and the rest of the path.
    fn find<'a>(&self, path: &'a [String]) -> (Object, &'a [String]) {
        let (object, rest) = match path {
            [kind, name, rest @ ..] if kind == VARIABLE => (
                self.variables.get(name).copied().map(Object::Variable),
                rest,
            ),
            [kind, name, rest @ ..] if kind == FUNCTION => (
                self.functions.get(name).copied().map(Object::Function),
                rest,
            ),
            [kind, source, target, rest @ ..] if kind == REGULATION => {
                let pair = (source.clone(), target.clone());
                (
                    self.regulations.get(&pair).copied().map(Object::Regulation),
                    rest,
                )
            }
            _ => (None, path),
        };
        object.map_or((Object::Model, path), |object| (object, rest))
    }
}

/// Adds the content of the annotations to the model, which must already have all of its other parts.
pub(crate) fn read(lines: impl IntoIterator<Item = Annotation>, model: &mut LogicalModel) {
    let objects = find_objects(model, false);
    for line in lines {
        if line.path() == [NAME] && model.name().is_none() {
            model.set_name(Some(line.value().to_owned()));
            continue;
        }
        let (object, path) = objects.find(line.path());
        let annotations = match object {
            Object::Model => model.annotations_mut(),
            Object::Variable(index) => model.variables[index].annotations_mut(),
            Object::Regulation(index) => model.regulations[index].annotations_mut(),
            Object::Function(index) => model.functions[index].annotations_mut(),
        };
        let property = Property::new(path.iter().cloned(), line.value());
        annotations.properties.push(property);
    }
}

/// Adds the content of the comments that are annotations to the model, and reports all others. A
/// comment is the text after the `#`.
pub(crate) fn read_comments<'a>(
    comments: impl Iterator<Item = &'a str>,
    model: &mut LogicalModel,
    log: &mut Log,
) {
    let (annotations, others): (Vec<_>, Vec<_>) = comments.partition(|it| it.starts_with('!'));
    read(
        annotations.iter().map(|it| Annotation::parse(&it[1..])),
        model,
    );
    log.dropped("comments-dropped", others.len(), "comment");
}

/// The same as [`write`], for formats without regulations and uninterpreted functions. The results are
/// the texts of comments, after the `#`.
pub(crate) fn write_comments(
    model: &LogicalModel,
    original: &LogicalModel,
    log: &mut Log,
) -> Vec<String> {
    let lines = write(model, original, true, log);
    let without_mark = |line: Annotation| line.to_string().trim_start_matches('#').to_owned();
    lines.into_iter().map(without_mark).collect()
}

fn find_objects(model: &LogicalModel, only_variables: bool) -> Objects {
    let mut result = Objects::default();
    for (index, variable) in model.variables().iter().enumerate() {
        result.variables.insert(variable.name().to_string(), index);
    }
    if only_variables {
        return result;
    }
    for (index, regulation) in model.regulations().iter().enumerate() {
        let pair = (
            regulation.source().to_string(),
            regulation.target().to_string(),
        );
        result.regulations.insert(pair, index);
    }
    for (index, function) in model.functions().iter().enumerate() {
        result.functions.insert(function.name().to_string(), index);
    }
    result
}

/// Creates the annotations for the content of the model that has no other place in the file, and
/// reports the names, histories and annotations that are not included.
///
/// `original` is the model before it was changed for the format, so the report also includes the
/// descriptions of the parts that were replaced. The annotations of regulations and uninterpreted
/// functions are not included with `only_variables`.
pub(crate) fn write(
    model: &LogicalModel,
    original: &LogicalModel,
    only_variables: bool,
    log: &mut Log,
) -> Vec<Annotation> {
    let mut writer = Writer {
        objects: find_objects(model, only_variables),
        lines: Vec::new(),
        written: 0,
        split: 0,
    };
    if let Some(name) = model.name() {
        match Annotation::new([NAME], name) {
            Ok(line) => writer.lines.push(line),
            Err(_) => log.dropped_name(model),
        }
    }
    // Without the name of the model, such a property would be read as the name.
    let has_name = !writer.lines.is_empty();
    let is_free = |it: &Property| has_name || it.path() != [NAME];
    let properties = model.annotations().properties.iter();
    for property in properties.filter(|it| is_free(it)) {
        writer.write(&[], property, Object::Model);
    }
    for (index, variable) in model.variables().iter().enumerate() {
        let prefix = [VARIABLE, variable.name().as_str()];
        writer.write_all(&prefix, variable.annotations(), Object::Variable(index));
    }
    let regulations = model.regulations().iter().enumerate();
    for (index, regulation) in regulations.filter(|_| !only_variables) {
        let [source, target] = [regulation.source(), regulation.target()];
        let prefix = [REGULATION, source.as_str(), target.as_str()];
        writer.write_all(&prefix, regulation.annotations(), Object::Regulation(index));
    }
    let functions = model.functions().iter().enumerate();
    for (index, function) in functions.filter(|_| !only_variables) {
        let prefix = [FUNCTION, function.name().as_str()];
        writer.write_all(&prefix, function.annotations(), Object::Function(index));
    }
    if writer.split > 0 {
        let message = format!(
            "{} with several lines: each line is a separate annotation",
            match writer.split {
                1 => "1 annotation".to_owned(),
                count => format!("{count} annotations"),
            }
        );
        log.report("annotations-split", None, message);
    }
    log.dropped_details(original, writer.written);
    writer.lines
}

struct Writer {
    objects: Objects,
    lines: Vec<Annotation>,
    /// The number of properties that are written, and how many of them need several lines.
    written: usize,
    split: usize,
}

impl Writer {
    fn write_all(&mut self, prefix: &[&str], annotations: &Annotations, object: Object) {
        for property in &annotations.properties {
            self.write(prefix, property, object);
        }
    }

    fn write(&mut self, prefix: &[&str], property: &Property, object: Object) {
        let prefix = prefix.iter().map(|key| (*key).to_owned());
        let path: Vec<String> = prefix.chain(property.path().iter().cloned()).collect();
        // A property of the model can look like one of another object.
        if self.objects.find(&path).0 != object {
            return;
        }
        let value = property.value().replace("\r\n", "\n");
        let lines = value.split(['\n', '\r']);
        // This fails when the format cannot express a key.
        let lines = lines.map(|line| Annotation::new(path.clone(), line));
        if let Ok(lines) = lines.collect::<Result<Vec<_>, _>>() {
            self.written += 1;
            self.split += usize::from(lines.len() > 1);
            self.lines.extend(lines);
        }
    }
}
