//! Checks the conversions with a collection of published models. See the file `README.md`.

mod behavior;
mod formats;

use crate::behavior::compare;
use crate::formats::FORMATS;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Files that do not have all variables of the other files of the same model.
const INCOMPLETE_FILES: &[(&str, &str)] = &[("039", ".bnet"), ("094", ".bnet")];

fn main() -> ExitCode {
    let Some(directory) = std::env::args_os().nth(1) else {
        eprintln!("expected the directory with the models as an argument");
        return ExitCode::FAILURE;
    };
    let models = match find_models(Path::new(&directory)) {
        Ok(models) if !models.is_empty() => models,
        Ok(_) => {
            eprintln!("the directory has no models");
            return ExitCode::FAILURE;
        }
        Err(error) => {
            eprintln!("the directory cannot be read: {error}");
            return ExitCode::FAILURE;
        }
    };

    let next = AtomicUsize::new(0);
    let problems = Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism().map_or(1, |count| count.get());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some(model) = models.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let found = check_model(model);
                    problems.lock().expect("no thread panics").extend(found);
                }
            });
        }
    });

    let mut problems = problems.into_inner().expect("no thread panics");
    problems.sort_unstable();
    for problem in &problems {
        println!("{problem}");
    }
    println!("{} models, {} problems", models.len(), problems.len());
    if problems.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn find_models(directory: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut models = Vec::new();
    for entry in std::fs::read_dir(directory)? {
        let path = entry?.path();
        let mut files = FORMATS.iter().filter_map(|format| format.file);
        if files.any(|file| path.join(file).is_file()) {
            models.push(path);
        }
    }
    models.sort_unstable();
    Ok(models)
}

/// Checks all files and conversions of one model, and returns the problems.
fn check_model(directory: &Path) -> Vec<String> {
    let name = directory.file_name().unwrap_or_default().to_string_lossy();
    let mut problems = Vec::new();
    let mut files = Vec::new();
    for format in FORMATS {
        let Some(path) = format.file.map(|file| directory.join(file)) else {
            continue;
        };
        if !path.exists() {
            continue;
        }
        let text = std::fs::read_to_string(&path).map_err(Into::into);
        match text.and_then(|text| (format.read)(&text)) {
            Ok(model) => files.push((format.name, model)),
            Err(error) => problems.push(format!("{name}: the {} file: {error}", format.name)),
        }
    }
    let Some((_, reference)) = files.first() else {
        return problems;
    };
    for (format, model) in &files {
        if INCOMPLETE_FILES.contains(&(&*name, format)) {
            continue;
        }
        if let Err(problem) = compare(reference, model) {
            problems.push(format!("{name}: the {format} file: {problem}"));
        }
    }
    for format in FORMATS {
        let result = (format.write)(reference).and_then(|text| (format.read)(&text));
        let result = match result {
            Ok(model) => compare(reference, &model),
            Err(error) => Err(error.to_string()),
        };
        if let Err(problem) = result {
            problems.push(format!("{name}: conversion to {}: {problem}", format.name));
        }
    }
    problems
}
