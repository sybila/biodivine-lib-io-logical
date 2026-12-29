use crate::error::ModelError;
use crate::species::Species;
use std::collections::BTreeMap;

/// Finds the species that a reference means, as a position in the list of species.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub(crate) struct SpeciesIndex {
    ids: BTreeMap<String, usize>,
    /// The first species with a name, and the number of species with the same name.
    names: BTreeMap<String, (usize, usize)>,
    /// The second species with the name `A` is `A_1`, the third one is `A_2`, and so on.
    numbered_names: BTreeMap<String, usize>,
}

impl SpeciesIndex {
    pub(crate) fn build(species: &[Species]) -> Result<Self, ModelError> {
        let mut index = Self::default();
        for (position, species) in species.iter().enumerate() {
            index.add(species, position)?;
        }
        Ok(index)
    }

    pub(crate) fn add(&mut self, species: &Species, position: usize) -> Result<(), ModelError> {
        if species.id().is_none() && species.name().is_none() {
            return Err(ModelError::MissingIdentifier);
        }
        if let Some(id) = species.id() {
            if self.ids.contains_key(id) {
                return Err(ModelError::DuplicateIdentifier { id: id.to_owned() });
            }
            self.ids.insert(id.to_owned(), position);
        }
        if let Some(name) = species.name() {
            let (_, count) = self.names.entry(name.to_owned()).or_insert((position, 0));
            if *count > 0 {
                let name = format!("{name}_{count}");
                self.numbered_names.entry(name).or_insert(position);
            }
            *count += 1;
        }
        Ok(())
    }

    pub(crate) fn has_name(&self, name: &str) -> bool {
        self.names.contains_key(name)
    }

    pub(crate) fn find(&self, reference: &str) -> Option<usize> {
        let by_name = || self.names.get(reference).map(|(first, _)| first);
        let by_number = || self.numbered_names.get(reference);
        let found = self.ids.get(reference).or_else(by_name).or_else(by_number);
        found.copied()
    }
}
