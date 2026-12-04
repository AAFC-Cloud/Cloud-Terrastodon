use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::ensure;
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

/// Named, typed values owned by the user's shell session.
#[derive(Default)]
pub struct ShellVariables {
    values: BTreeMap<String, CliOutput>,
    next_temporary: u64,
}

impl Clone for ShellVariables {
    fn clone(&self) -> Self {
        Self {
            values: self
                .values
                .iter()
                .map(|(name, value)| (name.clone(), value.clone_value()))
                .collect(),
            next_temporary: self.next_temporary,
        }
    }
}

impl ShellVariables {
    pub fn iter(&self) -> impl Iterator<Item = (&str, &CliOutput)> {
        self.values
            .iter()
            .map(|(name, value)| (name.as_str(), value))
    }

    pub fn get(&self, name: &str) -> Option<&CliOutput> {
        self.values.get(name)
    }

    pub(crate) fn validate_name(name: &str) -> Result<&str> {
        let name = name.trim();
        ensure!(!name.is_empty(), "Variable names cannot be blank");
        Ok(name)
    }

    /// Assign or replace one workspace binding while preserving its typed value.
    pub fn set(&mut self, name: &str, value: CliOutput) -> Result<()> {
        let name = Self::validate_name(name)?;
        self.values.insert(name.to_owned(), value);
        Ok(())
    }

    pub fn store(&mut self, value: CliOutput) -> String {
        loop {
            self.next_temporary += 1;
            let name = format!("temp{}", self.next_temporary);
            if let Entry::Vacant(entry) = self.values.entry(name.clone()) {
                entry.insert(value);
                return name;
            }
        }
    }

    pub fn rename(&mut self, old_name: &str, name: &str) -> Result<()> {
        let name = Self::validate_name(name)?;
        if old_name == name {
            return Ok(());
        }
        ensure!(
            !self.values.contains_key(name),
            "A variable named {name:?} already exists"
        );
        let Some(value) = self.values.remove(old_name) else {
            eyre::bail!("Variable {old_name:?} does not exist");
        };
        self.values.insert(name.to_owned(), value);
        Ok(())
    }

    pub fn remove(&mut self, name: &str) {
        self.values.remove(name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notebook_variable_snapshot_preserves_type_and_owns_the_value() -> Result<()> {
        let mut variables = ShellVariables::default();
        let name = variables.store(CliOutput::facet(vec![1_u32, 2]));
        let snapshot = variables.clone();
        variables.rename(&name, "groups")?;
        let value = |variables: &ShellVariables, name: &str| {
            variables
                .get(name)
                .unwrap()
                .peek_facet()
                .unwrap()
                .get::<Vec<u32>>()
                .unwrap()
                .as_ptr()
        };
        assert_eq!(value(&variables, "groups"), value(&snapshot, &name));
        variables.remove("groups");
        assert_eq!(
            snapshot
                .get(&name)
                .unwrap()
                .peek_facet()
                .unwrap()
                .get::<Vec<u32>>()?,
            &[1, 2]
        );
        Ok(())
    }
}
