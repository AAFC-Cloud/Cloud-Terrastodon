use crate::Effect;

/// A function's catalogue effects, declared directly or derived from its dependencies.
#[derive(Clone, Copy)]
pub enum FunctionEffects {
    Declared(&'static [Effect]),
    Derived(fn() -> &'static [Effect]),
}

impl FunctionEffects {
    pub fn get(self) -> &'static [Effect] {
        match self {
            Self::Declared(effects) => effects,
            Self::Derived(effects) => effects(),
        }
    }
}
