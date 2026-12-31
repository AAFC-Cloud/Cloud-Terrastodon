use crate::portal_resource_scope::PortalResourceScope;
use crate::portal_scope_view::PortalScopeView;
use crate::scope_cost::cost_analysis_query_key::CostAnalysisQueryKey;
use crate::scope_cost::cost_analysis_state::CostAnalysisState;
use crate::scope_cost::cost_period_key::CostPeriodKey;
use cloud_terrastodon_azure::AzureBillingInvoice;
use cloud_terrastodon_azure::AzureBudget;
use cloud_terrastodon_azure::AzureCostAlert;
use cloud_terrastodon_azure::AzureCostForecastRow;
use cloud_terrastodon_azure::AzureCostRow;
use cloud_terrastodon_azure::SubscriptionId;
use cloud_terrastodon_command::app_work::Loadable;
use std::collections::HashMap;
use std::sync::Arc;

/// Account-scoped cache and UI state for Cost Analysis, Budgets, Cost Alerts, and Invoices.
#[derive(Default)]
pub(crate) struct ScopeCostBrowser {
    pub analysis_states: HashMap<PortalResourceScope, CostAnalysisState>,
    pub cost_rows: HashMap<CostAnalysisQueryKey, Loadable<Arc<Vec<AzureCostRow>>>>,
    pub location_breakdowns: HashMap<CostPeriodKey, Loadable<Arc<Vec<AzureCostRow>>>>,
    pub forecasts: HashMap<CostPeriodKey, Loadable<Arc<Vec<AzureCostForecastRow>>>>,
    pub budgets: HashMap<PortalResourceScope, Loadable<Arc<Vec<AzureBudget>>>>,
    pub alerts: HashMap<PortalResourceScope, Loadable<Arc<Vec<AzureCostAlert>>>>,
    pub invoices: HashMap<SubscriptionId, Loadable<Arc<Vec<AzureBillingInvoice>>>>,
}

impl ScopeCostBrowser {
    #[must_use]
    pub fn analysis_state(&self, scope: &PortalResourceScope) -> Option<&CostAnalysisState> {
        self.analysis_states.get(scope)
    }

    pub fn analysis_state_mut(&mut self, scope: &PortalResourceScope) -> &mut CostAnalysisState {
        self.analysis_states.entry(scope.clone()).or_default()
    }

    #[must_use]
    pub fn is_loading(&self) -> bool {
        self.cost_rows
            .values()
            .any(|value| matches!(value, Loadable::Loading { .. }))
            || self
                .location_breakdowns
                .values()
                .any(|value| matches!(value, Loadable::Loading { .. }))
            || self
                .forecasts
                .values()
                .any(|value| matches!(value, Loadable::Loading { .. }))
            || self
                .budgets
                .values()
                .any(|value| matches!(value, Loadable::Loading { .. }))
            || self
                .alerts
                .values()
                .any(|value| matches!(value, Loadable::Loading { .. }))
            || self
                .invoices
                .values()
                .any(|value| matches!(value, Loadable::Loading { .. }))
    }

    #[must_use]
    pub fn can_refresh_view(&self, scope: &PortalResourceScope, view: PortalScopeView) -> bool {
        match view {
            PortalScopeView::CostAnalysis => {
                if !view.supports_scope(scope) {
                    return false;
                }
                let state = self.analysis_states.get(scope).cloned().unwrap_or_default();
                let query_key = state.query_key(scope);
                let period_key = state.period_key(scope);
                !matches!(
                    self.cost_rows.get(&query_key),
                    Some(Loadable::Loading { .. })
                ) && !matches!(
                    self.location_breakdowns.get(&period_key),
                    Some(Loadable::Loading { .. })
                ) && !matches!(
                    self.forecasts.get(&period_key),
                    Some(Loadable::Loading { .. })
                ) && !matches!(self.budgets.get(scope), Some(Loadable::Loading { .. }))
            }
            PortalScopeView::Budgets => {
                view.supports_scope(scope)
                    && !matches!(self.budgets.get(scope), Some(Loadable::Loading { .. }))
            }
            PortalScopeView::CostAlerts => {
                view.supports_scope(scope)
                    && !matches!(self.alerts.get(scope), Some(Loadable::Loading { .. }))
            }
            PortalScopeView::Invoices => matches!(
                scope,
                PortalResourceScope::Subscription(id)
                    if !matches!(self.invoices.get(id), Some(Loadable::Loading { .. }))
            ),
            _ => false,
        }
    }
}
