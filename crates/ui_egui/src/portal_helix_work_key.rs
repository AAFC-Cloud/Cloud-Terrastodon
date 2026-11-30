use crate::portal_helix_server_view::PortalHelixServerView;
use crate::portal_tab_id::PortalTabId;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_bmc_helix_types::BmcHelixServer;
use cloud_terrastodon_bmc_helix_types::BmcHelixServerUrl;
use cloud_terrastodon_bmc_helix_types::BmcHelixTicketAssigneeFilter;

/// Identifies a response within the requesting tab, server, and account.
#[derive(Clone, Eq, Hash, PartialEq)]
pub(crate) struct PortalHelixWorkKey {
    pub tab: PortalTabId,
    server: BmcHelixServerUrl,
    innovation_suite_url: Option<BmcHelixServerUrl>,
    account: CloudTerrastodonAccountId,
    view: PortalHelixServerView,
    ticket_assignee: Option<BmcHelixTicketAssigneeFilter>,
}

impl PortalHelixWorkKey {
    pub fn new(
        tab: PortalTabId,
        server: &BmcHelixServer,
        account: CloudTerrastodonAccountId,
        view: &PortalHelixServerView,
        console_assignee: BmcHelixTicketAssigneeFilter,
    ) -> Self {
        let ticket_assignee = view.ticket_assignee(console_assignee);
        Self {
            tab,
            server: server.url.clone(),
            // Ticket data belongs to the configured API origin as well as the login origin.
            innovation_suite_url: ticket_assignee.map(|_| server.innovation_suite_origin().clone()),
            account,
            view: if ticket_assignee.is_some() {
                PortalHelixServerView::Tickets
            } else {
                view.clone()
            },
            ticket_assignee,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use BmcHelixTicketAssigneeFilter::All;
    use BmcHelixTicketAssigneeFilter::Unassigned;

    #[test]
    fn switching_the_innovation_suite_origin_only_changes_the_ticket_inventory_key()
    -> eyre::Result<()> {
        let account = "00000000-0000-0000-0000-000000000001".parse()?;
        let tab = PortalTabId(1);
        let mut server = BmcHelixServer {
            name: "demo".parse()?,
            url: "https://ar.example.invalid".parse()?,
            innovation_suite_url: None,
        };
        let tickets =
            PortalHelixWorkKey::new(tab, &server, account, &PortalHelixServerView::Tickets, All);
        let work_orders = PortalHelixWorkKey::new(
            tab,
            &server,
            account,
            &PortalHelixServerView::WorkOrders,
            All,
        );

        server.innovation_suite_url = Some("https://innovation.example.invalid".parse()?);

        assert!(
            tickets
                != PortalHelixWorkKey::new(
                    tab,
                    &server,
                    account,
                    &PortalHelixServerView::Tickets,
                    All
                )
        );
        assert!(
            work_orders
                == PortalHelixWorkKey::new(
                    tab,
                    &server,
                    account,
                    &PortalHelixServerView::WorkOrders,
                    All,
                )
        );
        Ok(())
    }

    #[test]
    fn a_ticket_detail_reuses_its_console_inventory_for_the_selected_account() -> eyre::Result<()> {
        let server = BmcHelixServer {
            name: "demo".parse()?,
            url: "https://helix.example.invalid".parse()?,
            innovation_suite_url: None,
        };
        let tab = PortalTabId(1);
        let account = "00000000-0000-0000-0000-000000000001".parse()?;
        let other_account = "00000000-0000-0000-0000-000000000002".parse()?;
        let detail = PortalHelixServerView::Ticket("example-ticket".to_owned().try_into()?);
        let list_key =
            PortalHelixWorkKey::new(tab, &server, account, &PortalHelixServerView::Tickets, All);

        assert!(PortalHelixWorkKey::new(tab, &server, account, &detail, All) == list_key);
        assert!(PortalHelixWorkKey::new(tab, &server, other_account, &detail, All) != list_key);

        let unassigned_detail =
            PortalHelixServerView::ticket("unassigned-ticket".to_owned().try_into()?, Unassigned);
        let unassigned_list = PortalHelixWorkKey::new(
            tab,
            &server,
            account,
            &PortalHelixServerView::Tickets,
            Unassigned,
        );
        assert!(
            PortalHelixWorkKey::new(tab, &server, account, &unassigned_detail, All)
                == unassigned_list
        );
        assert!(unassigned_list != list_key);
        Ok(())
    }
}
