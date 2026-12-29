use std::collections::{HashMap, HashSet};

/// Creates names that are not used yet.
#[derive(Default)]
pub(crate) struct UniqueNames {
    used: HashSet<String>,
    /// The next number to try for each name that was already used.
    next: HashMap<String, u64>,
}

impl UniqueNames {
    /// Creates a collection in which the given names are already used.
    pub(crate) fn new<'a>(used: impl IntoIterator<Item = &'a str>) -> Self {
        Self {
            used: used.into_iter().map(str::to_owned).collect(),
            next: HashMap::new(),
        }
    }

    /// Returns `name` if it is not used yet, and otherwise `name_2`, `name_3`, and so on. The
    /// result is then used.
    pub(crate) fn create(&mut self, name: &str) -> String {
        if self.used.insert(name.to_owned()) {
            return name.to_owned();
        }
        let number = self.next.entry(name.to_owned()).or_insert(2);
        loop {
            let numbered = format!("{name}_{number}");
            *number += 1;
            if self.used.insert(numbered.clone()) {
                return numbered;
            }
        }
    }
}
