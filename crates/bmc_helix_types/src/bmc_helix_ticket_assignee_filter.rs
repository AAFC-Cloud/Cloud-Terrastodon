use arbitrary::Arbitrary;
use facet::Facet;

/// Assignee selection for a [Shared Ticket Console](https://docs.helixops.ai/bin/view/Service-Management/IT-Service-Management/BMC-Helix-ITSM/itsm261/Navigating-common-interfaces/Managing-your-work-by-using-Ticket-Console/) query.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Arbitrary, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum BmcHelixTicketAssigneeFilter {
    /// Include tickets with or without an individual assignee.
    #[default]
    All,
    /// Include tickets with an individual assignee.
    Assigned,
    /// Include tickets with no individual assignee.
    Unassigned,
}

cloud_terrastodon_registry::register_thing!(BmcHelixTicketAssigneeFilter);
cloud_terrastodon_registry::register_arbitrary!(BmcHelixTicketAssigneeFilter);
