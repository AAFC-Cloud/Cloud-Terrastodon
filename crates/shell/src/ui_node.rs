use crate::ActionCellNode;
use crate::AreaConstraint;
use crate::CardViewNode;
use crate::IconRef;
use crate::ListViewNode;
use crate::SplitDirection;
use crate::StatusViewNode;
use crate::TableViewNode;
use crate::TextViewNode;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
#[derive(Debug, Clone, PartialEq, Facet)]
#[repr(u8)]
pub enum UiNode {
    Split {
        direction: SplitDirection,
        constraints: Vec<AreaConstraint>,
        children: Vec<UiNode>,
    },
    Table(TableViewNode),
    Status(StatusViewNode),
    Card(CardViewNode),
    List(ListViewNode),
    Text(TextViewNode),
    Icon(IconRef),
    ActionCell(ActionCellNode),
}
cloud_terrastodon_registry::register_thing!(UiNode);
impl UiNode {
    pub fn validate_bounds(&self) -> Result<()> {
        let mut stack = vec![(self, 1)];
        let mut count = 1;
        let mut cells = std::collections::HashSet::new();
        while let Some((node, d)) = stack.pop() {
            ensure!(d <= 16, "UI depth exceeds 16");
            if let Self::ActionCell(cell) = node {
                ensure!(
                    !cell.id.is_empty() && cell.id != "pane" && cells.insert(&cell.id),
                    "invalid or duplicate action cell id"
                );
            }
            if let Self::Split {
                constraints,
                children,
                ..
            } = node
            {
                ensure!(
                    constraints.len() == children.len(),
                    "one constraint per child required"
                );
                ensure!(children.len() <= 512 - count, "UI exceeds 512 nodes");
                count += children.len();
                stack.extend(children.iter().map(|n| (n, d + 1)));
            }
        }
        Ok(())
    }
}
#[test]
fn layout_limits() {
    let split = |children: Vec<UiNode>| UiNode::Split {
        direction: SplitDirection::Vertical,
        constraints: vec![AreaConstraint::Fill(1); children.len()],
        children,
    };
    let leaf = UiNode::Text(TextViewNode {
        text: String::new(),
    });
    assert!(split(vec![leaf.clone(); 512]).validate_bounds().is_err());
    let deep = (1..16).fold(leaf, |n, _| split(vec![n]));
    deep.validate_bounds().unwrap();
    assert!(split(vec![deep]).validate_bounds().is_err());
}
