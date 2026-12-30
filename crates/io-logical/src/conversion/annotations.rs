//! The `#!` annotations of `.aeon` files, which other text formats can have in their comments.
//!
//! They hold the name of the model (`#!name:...`) and the [`Property`] values of the model and its parts.
//! The path of a property starts with the object that it belongs to: `variable:a:`, `regulation:a:b:`
//! or `function:f:`. These three keys are reserved, so they are never used for a property of the model.
//! All other paths belong to the model.

use crate::conversion::log::Log;
use crate::{Annotations, LogicalModel, Property};
use biodivine_lib_io_core::Annotation;
use std::collections::HashMap;

const NAME: &str = "name";
const VARIABLE: &str = "variable";
const REGULATION: &str = "regulation";
const FUNCTION: &str = "function";

/// Whether the path has to start with an object, so it cannot belong to the model.
fn is_reserved(path: &[String]) -> bool {
    path.first()
        .is_some_and(|key| [VARIABLE, REGULATION, FUNCTION].contains(&key.as_str()))
}

/// The positions of the objects that can have annotations, by their names.
struct Objects {
    variables: HashMap<String, usize>,
    regulations: HashMap<(String, String), usize>,
    functions: HashMap<String, usize>,
}

impl Objects {
    fn new(model: &LogicalModel) -> Self {
        let variables = model.variables().iter().map(|it| it.name().to_string());
        let regulations = model.regulations().iter();
        let regulations = regulations.map(|it| (it.source().to_string(), it.target().to_string()));
        let functions = model.functions().iter().map(|it| it.name().to_string());
        Self {
            variables: variables.zip(0..).collect(),
            regulations: regulations.zip(0..).collect(),
            functions: functions.zip(0..).collect(),
        }
    }

    /// The annotations of the object at the start of the path, and the rest of the path. The result is
    /// `None` when there is no such object.
    fn find<'a, 'b>(
        &self,
        model: &'a mut LogicalModel,
        path: &'b [String],
    ) -> Option<(&'a mut Annotations, &'b [String])> {
        Some(match path {
            [kind, name, rest @ ..] if kind == VARIABLE => {
                let index = *self.variables.get(name)?;
                (model.variables[index].annotations_mut(), rest)
            }
            [kind, name, rest @ ..] if kind == FUNCTION => {
                let index = *self.functions.get(name)?;
                (model.functions[index].annotations_mut(), rest)
            }
            [kind, source, target, rest @ ..] if kind == REGULATION => {
                let index = *self.regulations.get(&(source.clone(), target.clone()))?;
                (model.regulations[index].annotations_mut(), rest)
            }
            path if is_reserved(path) => return None,
            path => (model.annotations_mut(), path),
        })
    }
}

/// Adds the content of the annotations to the model, which must already have all of its other parts.
/// Annotations of objects that are not in the model are reported.
pub(crate) fn read(
    lines: impl IntoIterator<Item = Annotation>,
    model: &mut LogicalModel,
    log: &mut Log,
) {
    let objects = Objects::new(model);
    let mut unknown = Vec::new();
    for line in lines {
        if line.path() == [NAME] && model.name().is_none() {
            model.set_name(Some(line.value().to_owned()));
        } else if let Some((annotations, path)) = objects.find(model, line.path()) {
            let property = Property::new(path.iter().cloned(), line.value());
            annotations.properties.push(property);
        } else {
            unknown.push(line);
        }
    }
    report_unknown(&unknown, log);
}

/// Reports the annotations that start with a reserved key, but not with an object of the model.
fn report_unknown(lines: &[Annotation], log: &mut Log) {
    /// More objects would make the message too long.
    const MAX_LISTED: usize = 5;

    let mut objects: Vec<String> = Vec::new();
    for line in lines {
        let length = if line.path()[0] == REGULATION { 3 } else { 2 };
        let object: Vec<&str> = line
            .path()
            .iter()
            .take(length)
            .map(String::as_str)
            .collect();
        let object = format!("`{}`", object.join(":"));
        if !objects.contains(&object) {
            objects.push(object);
        }
        if objects.len() > MAX_LISTED {
            objects[MAX_LISTED] = "...".to_owned();
            break;
        }
    }
    let count = match lines.len() {
        0 => return,
        1 => "1 annotation is".to_owned(),
        count => format!("{count} annotations are"),
    };
    let objects = objects.join(", ");
    let message = format!("{count} not included, because the model has no such object: {objects}");
    log.report("unknown-annotation-target", None, message);
}

/// Adds the content of the comments that are annotations to the model, and reports all others. An
/// annotation starts with the given mark.
pub(crate) fn read_comments<'a>(
    comments: impl Iterator<Item = &'a str>,
    mark: &str,
    model: &mut LogicalModel,
    log: &mut Log,
) {
    let (annotations, others): (Vec<_>, Vec<_>) = comments.partition(|it| it.starts_with(mark));
    read(
        annotations
            .iter()
            .map(|it| Annotation::parse(&it[mark.len()..])),
        model,
        log,
    );
    log.dropped("comments-dropped", others.len(), "comment");
}

/// The same as [`write`], for formats without regulations and uninterpreted functions. The results are
/// the texts of comments. They start with the given mark, which ends with `!`.
pub(crate) fn write_comments(
    model: &LogicalModel,
    original: &LogicalModel,
    mark: &str,
    log: &mut Log,
) -> Vec<String> {
    let lines = write(model, original, true, log);
    let comment = |line: Annotation| line.to_string().replacen("#!", mark, 1);
    lines.into_iter().map(comment).collect()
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
    // Without the name of the model, a property with this path would be read as the name.
    let has_name = !writer.lines.is_empty();
    let is_free = |it: &Property| !is_reserved(it.path()) && (has_name || it.path() != [NAME]);
    let properties = model.annotations().properties.iter();
    for property in properties.filter(|it| is_free(it)) {
        writer.write(&[], property);
    }
    for variable in model.variables() {
        let prefix = [VARIABLE, variable.name().as_str()];
        writer.write_all(&prefix, variable.annotations());
    }
    let regulations = model.regulations().iter();
    for regulation in regulations.filter(|_| !only_variables) {
        let [source, target] = [regulation.source(), regulation.target()];
        let prefix = [REGULATION, source.as_str(), target.as_str()];
        writer.write_all(&prefix, regulation.annotations());
    }
    let functions = model.functions().iter();
    for function in functions.filter(|_| !only_variables) {
        let prefix = [FUNCTION, function.name().as_str()];
        writer.write_all(&prefix, function.annotations());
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
    lines: Vec<Annotation>,
    /// The number of properties that are written, and how many of them need several lines.
    written: usize,
    split: usize,
}

impl Writer {
    fn write_all(&mut self, prefix: &[&str], annotations: &Annotations) {
        for property in &annotations.properties {
            self.write(prefix, property);
        }
    }

    fn write(&mut self, prefix: &[&str], property: &Property) {
        let prefix = prefix.iter().map(|key| (*key).to_owned());
        let path: Vec<String> = prefix.chain(property.path().iter().cloned()).collect();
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
