use figue::ConfigValue;

/// A path through a Figue command tree and the spellings that reach it.
pub(crate) struct ShellCliRoute {
    pub spellings: Vec<String>,
    pub path: Vec<(String, String)>,
}

impl ShellCliRoute {
    pub(crate) fn selected<'a>(
        value: &'a ConfigValue,
        path: &[(String, String)],
    ) -> Option<&'a ConfigValue> {
        let ConfigValue::Object(root) = value else {
            return None;
        };
        let mut fields = &root.value;
        let mut leaf = None;
        for (field, variant) in path {
            let mut selected = fields.get(field)?;
            while let ConfigValue::ExplicitSome(some) = selected {
                selected = &some.value;
            }
            let ConfigValue::Enum(command) = selected else {
                return None;
            };
            if &command.value.variant != variant {
                return None;
            }
            leaf = Some(selected);
            fields = &command.value.fields;
        }
        leaf
    }

    pub(crate) fn prefix_length(&self, arguments: &[String]) -> Option<usize> {
        let first = arguments.first()?;
        self.spellings.iter().find_map(|spelling| {
            // Most native routes cannot match a built-in stage. Reject them
            // before splitting and counting every word in every CLI alias.
            if !spelling.starts_with(first.as_str()) {
                return None;
            }
            let words = spelling.split_whitespace();
            let length = words.clone().count();
            arguments
                .get(..length)?
                .iter()
                .map(String::as_str)
                .eq(words)
                .then_some(length)
        })
    }
}
