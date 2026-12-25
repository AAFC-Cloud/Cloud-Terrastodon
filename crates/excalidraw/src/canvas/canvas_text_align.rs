use facet::Facet;

/// Location of text along one axis inside its container.
#[derive(Clone, Copy, Debug, Facet, PartialEq, Eq)]
#[repr(u8)]
pub enum CanvasTextAlign {
    Start,
    Center,
    End,
}

impl CanvasTextAlign {
    pub fn fraction(self) -> f64 {
        match self {
            Self::Start => 0.,
            Self::Center => 0.5,
            Self::End => 1.,
        }
    }
}

cloud_terrastodon_registry::register_thing!(CanvasTextAlign);
