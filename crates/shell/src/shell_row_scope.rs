use crate::ShellEntraGroupSelection;
use crate::ShellEntraGroupSummary;
use crate::shell_row_binding::ShellRowBinding;
use crate::shell_row_value::ShellRowValue;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure::EntraGroup;
use facet::Shape;

/// The input and current item at one row operation, linked to its enclosing scope.
#[derive(Clone, Copy)]
pub(crate) struct ShellRowScope<'a, T = ShellRowValue<'a>> {
    input: T,
    current: T,
    parent: Option<&'a Self>,
    depth: usize,
}

/// Static row scopes can know that a binding exists without knowing its shape.
pub(crate) type ShellRowShapeScope<'a> = ShellRowScope<'a, Option<&'static Shape>>;

impl ShellRowScope<'_> {
    pub(crate) fn provenance(&self) -> cloud_terrastodon_execution::ValueProvenance {
        let mut p = self.parent.map(Self::provenance).unwrap_or_default();
        for v in [self.input, self.current] {
            match v {
                ShellRowValue::Dynamic(_) => {}
                ShellRowValue::Stream { source, .. } => p = p.join(&source.provenance()),
                ShellRowValue::Reflected { source, .. } => p = p.join(source.provenance()),
            }
        }
        p
    }
    pub(crate) fn group_key_account(&self) -> Option<AzureBearerAuthenticationSelection> {
        let group = self.current.peek()?.innermost_peek();
        let id = group
            .get::<EntraGroup>()
            .map(|group| group.id)
            .or_else(|_| group.get::<ShellEntraGroupSummary>().map(|group| group.id))
            .ok()?;
        let mut frame = Some(self);
        while let Some(current) = frame {
            if let Some(input) = current.input.peek().map(|input| input.innermost_peek()) {
                if let Ok(selection) = input.get::<ShellEntraGroupSelection>()
                    && selection.contains_group(id)
                {
                    return Some(selection.account());
                }
                if let Ok(selection) =
                    input.get::<ShellEntraGroupSelection<ShellEntraGroupSummary>>()
                    && selection.contains_group(id)
                {
                    return Some(selection.account());
                }
            }
            frame = current.parent;
        }
        None
    }
}

#[cfg(test)]
impl<'a> ShellRowScope<'a> {
    pub(crate) fn dynamic(
        input: &'a facet_value::Value,
        current: &'a facet_value::Value,
        parent: Option<&'a Self>,
    ) -> Self {
        Self::new(
            ShellRowValue::Dynamic(input),
            ShellRowValue::Dynamic(current),
            parent,
        )
    }
}

impl<'a, T: Copy> ShellRowScope<'a, T> {
    pub(crate) fn new(input: T, current: T, parent: Option<&'a Self>) -> Self {
        Self {
            input,
            current,
            parent,
            depth: parent.map_or(0, |scope| scope.depth + 1),
        }
    }

    pub(crate) fn binding(&self, binding: ShellRowBinding) -> Option<T> {
        match binding {
            ShellRowBinding::CurrentItem => Some(self.current),
            ShellRowBinding::Numbered(index) => self.frame(index / 2).map(|scope| {
                if index.is_multiple_of(2) {
                    scope.input
                } else {
                    scope.current
                }
            }),
        }
    }

    fn frame(&self, depth: usize) -> Option<&Self> {
        let mut scope = self;
        while scope.depth > depth {
            scope = scope.parent?;
        }
        (scope.depth == depth).then_some(scope)
    }
}
