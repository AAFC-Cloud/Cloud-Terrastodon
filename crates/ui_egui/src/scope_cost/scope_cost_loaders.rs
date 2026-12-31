use crate::app::MyApp;
use crate::portal_resource_scope::PortalResourceScope;
use crate::scope_cost::cost_analysis_state::CostAnalysisState;
use crate::scope_cost::cost_grouping_bucket::CostGroupingBucket;
use crate::scope_cost::cost_period_key::CostPeriodKey;
use cloud_terrastodon_azure::AzureBillingInvoice;
use cloud_terrastodon_azure::AzureBillingInvoiceListRequest;
use cloud_terrastodon_azure::AzureBillingInvoiceScope;
use cloud_terrastodon_azure::AzureBudget;
use cloud_terrastodon_azure::AzureBudgetListRequest;
use cloud_terrastodon_azure::AzureCostAlert;
use cloud_terrastodon_azure::AzureCostAlertListRequest;
use cloud_terrastodon_azure::AzureCostForecastRequest;
use cloud_terrastodon_azure::AzureCostForecastRow;
use cloud_terrastodon_azure::AzureCostRow;
use cloud_terrastodon_azure::AzureCostRowsRequest;
use cloud_terrastodon_azure::AzureCostScope;
use cloud_terrastodon_azure::CostManagementForecastDefinition;
use cloud_terrastodon_azure::CostManagementGroupBy;
use cloud_terrastodon_azure::CostManagementQueryDatasetGranularityType;
use cloud_terrastodon_azure::CostManagementQueryDefinition;
use cloud_terrastodon_azure::CostManagementQueryTimePeriod;
use cloud_terrastodon_azure::CostManagementTimeframeType;
use cloud_terrastodon_azure::SubscriptionId;
use cloud_terrastodon_command::app_work::Loadable;
use cloud_terrastodon_command::app_work::LoadableWorkBuilder;
use cloud_terrastodon_execution::ExecutableRequest;
use eyre::Result;
use std::borrow::Cow;
use std::sync::Arc;
use std::time::Instant;

/// Convert a portal detail scope into an [`AzureCostScope`] when Cost Management supports it.
#[must_use]
pub(crate) fn portal_scope_to_cost_scope(scope: &PortalResourceScope) -> Option<AzureCostScope> {
    match scope {
        PortalResourceScope::ManagementGroup(id) => {
            Some(AzureCostScope::ManagementGroup(id.clone()))
        }
        PortalResourceScope::Subscription(id) => Some(AzureCostScope::Subscription(*id)),
        PortalResourceScope::ResourceGroup(id) => Some(AzureCostScope::ResourceGroup(id.clone())),
        PortalResourceScope::StorageAccount(_) | PortalResourceScope::Resource(_) => None,
    }
}

fn period_time_period(period: &CostPeriodKey) -> Result<Option<CostManagementQueryTimePeriod>> {
    if period.timeframe != CostManagementTimeframeType::Custom {
        return Ok(None);
    }
    let (Some(from), Some(to)) = (period.custom_from, period.custom_to) else {
        eyre::bail!("Custom timeframe requires valid start and end dates");
    };
    CostManagementQueryTimePeriod::from_dates(from, to).map(Some)
}

/// Ensure Cost Analysis rows, sequential location breakdown, forecast, and budgets
/// are loaded for `scope` without firing redundant queries on redraws.
pub(crate) fn ensure_cost_analysis_loaded(
    app: &mut MyApp,
    scope: &PortalResourceScope,
    refresh: bool,
) {
    let state = app.azure.scope_cost.analysis_state_mut(scope).clone();
    if state.timeframe == CostManagementTimeframeType::Custom
        && (state.applied_custom_from.is_none() || state.applied_custom_to.is_none())
    {
        return;
    }
    load_cost_analysis_rows(app, scope, &state, refresh);
    if state.supports_forecast() {
        load_cost_forecast(app, scope, &state, refresh);
    }
    load_scope_budgets(app, scope, refresh);
}

fn load_cost_analysis_rows(
    app: &mut MyApp,
    scope: &PortalResourceScope,
    state: &CostAnalysisState,
    refresh: bool,
) {
    let Some(authentication) = app.ready_azure_authentication() else {
        return;
    };
    let Some(cost_scope) = portal_scope_to_cost_scope(scope) else {
        return;
    };
    let query_key = state.query_key(scope);
    let existing = app.azure.scope_cost.cost_rows.get(&query_key);
    if matches!(existing, Some(Loadable::Loading { .. }))
        || (!refresh && existing.is_some_and(|entry| !matches!(entry, Loadable::NotLoaded)))
    {
        return;
    }

    let period_key = query_key.period.clone();
    let needs_location_breakdown = query_key.grouping_bucket
        != CostGroupingBucket::LocationAndService
        && (refresh
            || matches!(
                app.azure.scope_cost.location_breakdowns.get(&period_key),
                None | Some(Loadable::NotLoaded)
            ));

    let account_generation = app.azure.account_generation;
    let executor = app.executor.clone();
    let cancellation = executor.cancellation().clone();
    let work_cache = app.work_cache.clone();
    let started_at = Instant::now();
    let setter_query_key = query_key.clone();
    let setter_period_key = period_key.clone();
    let grouping_bucket = query_key.grouping_bucket;

    if needs_location_breakdown {
        app.azure
            .scope_cost
            .location_breakdowns
            .insert(period_key.clone(), Loadable::Loading { started_at });
    }

    type RowsAndLocation = (
        Arc<Vec<AzureCostRow>>,
        Option<Result<Arc<Vec<AzureCostRow>>, String>>,
    );

    let enqueue_result = LoadableWorkBuilder::<MyApp, RowsAndLocation>::new()
        .description("Load Azure cost analysis")
        .setter(move |app, response| {
            let Some(azure) = app.azure_content_mut(account_generation) else {
                return;
            };
            match response {
                Loadable::Loaded {
                    value: (rows, location_result),
                    started_at,
                    finished_at,
                } => {
                    azure.scope_cost.cost_rows.insert(
                        setter_query_key.clone(),
                        Loadable::Loaded {
                            value: rows,
                            started_at,
                            finished_at,
                        },
                    );
                    if let Some(location_outcome) = location_result {
                        let location_loadable = match location_outcome {
                            Ok(location_rows) => Loadable::Loaded {
                                value: location_rows,
                                started_at,
                                finished_at,
                            },
                            Err(message) => Loadable::Failed {
                                error: eyre::eyre!(message).into(),
                                started_at,
                                finished_at,
                            },
                        };
                        azure
                            .scope_cost
                            .location_breakdowns
                            .insert(setter_period_key.clone(), location_loadable);
                    }
                }
                Loadable::Loading { started_at } => {
                    azure
                        .scope_cost
                        .cost_rows
                        .insert(setter_query_key.clone(), Loadable::Loading { started_at });
                }
                Loadable::Failed {
                    error,
                    started_at,
                    finished_at,
                } => {
                    azure.scope_cost.cost_rows.insert(
                        setter_query_key.clone(),
                        Loadable::Failed {
                            error,
                            started_at,
                            finished_at,
                        },
                    );
                    if needs_location_breakdown
                        && matches!(
                            azure.scope_cost.location_breakdowns.get(&setter_period_key),
                            Some(Loadable::Loading { .. })
                        )
                    {
                        azure
                            .scope_cost
                            .location_breakdowns
                            .remove(&setter_period_key);
                    }
                }
                Loadable::NotLoaded => {
                    azure
                        .scope_cost
                        .cost_rows
                        .insert(setter_query_key.clone(), Loadable::NotLoaded);
                }
            }
        })
        .work(async move |cancel_scope| {
            let time_period = period_time_period(&period_key)?;
            let query = CostManagementQueryDefinition::new(
                period_key.cost_type,
                period_key.timeframe,
                time_period.clone(),
                CostManagementQueryDatasetGranularityType::Daily,
                grouping_bucket.api_groupings(),
            )?;
            let job_executor =
                work_cache.job_executor(&executor.with_cancellation_scope(cancel_scope))?;
            let primary_rows = AzureCostRowsRequest {
                authentication,
                scope: Some(cost_scope.clone()),
                query: Cow::Owned(query),
            }
            .execute(&job_executor)
            .with_invalidation(refresh)
            .await
            .map(Arc::new)?;

            // Run the compact location breakdown sequentially after primary rows so
            // Cost Management does not receive a simultaneous burst of POST queries.
            let location_outcome = if needs_location_breakdown
                && !primary_rows.iter().any(|row| row.location.is_some())
            {
                let location_query = CostManagementQueryDefinition::new(
                    period_key.cost_type,
                    period_key.timeframe,
                    time_period,
                    CostManagementQueryDatasetGranularityType::None,
                    &[CostManagementGroupBy::Location],
                );
                let result = match location_query {
                    Ok(query) => AzureCostRowsRequest {
                        authentication,
                        scope: Some(cost_scope),
                        query: Cow::Owned(query),
                    }
                    .execute(&job_executor)
                    .with_invalidation(refresh)
                    .await
                    .map(Arc::new)
                    .map_err(|error| format!("{error:#}")),
                    Err(error) => Err(format!("{error:#}")),
                };
                Some(result)
            } else {
                None
            };

            eyre::Ok((primary_rows, location_outcome))
        })
        .build()
        .enqueue(
            &app.work_tracker.clone(),
            app.tx.clone(),
            app,
            &cancellation,
        );

    if let Err(error) = enqueue_result {
        app.azure.scope_cost.cost_rows.insert(
            query_key,
            Loadable::Failed {
                error: error.into(),
                started_at,
                finished_at: Instant::now(),
            },
        );
    }
}

fn load_cost_forecast(
    app: &mut MyApp,
    scope: &PortalResourceScope,
    state: &CostAnalysisState,
    refresh: bool,
) {
    let Some(authentication) = app.ready_azure_authentication() else {
        return;
    };
    let Some(cost_scope) = portal_scope_to_cost_scope(scope) else {
        return;
    };
    let period_key = state.period_key(scope);
    let existing = app.azure.scope_cost.forecasts.get(&period_key);
    if matches!(existing, Some(Loadable::Loading { .. }))
        || (!refresh && existing.is_some_and(|entry| !matches!(entry, Loadable::NotLoaded)))
    {
        return;
    }

    let account_generation = app.azure.account_generation;
    let executor = app.executor.clone();
    let cancellation = executor.cancellation().clone();
    let work_cache = app.work_cache.clone();
    let started_at = Instant::now();
    let setter_key = period_key.clone();
    let work_period_key = period_key.clone();

    let enqueue_result = LoadableWorkBuilder::<MyApp, Arc<Vec<AzureCostForecastRow>>>::new()
        .description("Load Azure cost forecast")
        .setter(move |app, response| {
            if let Some(azure) = app.azure_content_mut(account_generation) {
                azure
                    .scope_cost
                    .forecasts
                    .insert(setter_key.clone(), response);
            }
        })
        .work(async move |cancel_scope| {
            let time_period = period_time_period(&work_period_key)?;
            let forecast = CostManagementForecastDefinition::new(
                work_period_key.cost_type,
                work_period_key.timeframe,
                time_period,
                CostManagementQueryDatasetGranularityType::Daily,
                true,
                false,
            )?;
            let job_executor =
                work_cache.job_executor(&executor.with_cancellation_scope(cancel_scope))?;
            AzureCostForecastRequest {
                authentication,
                scope: Some(cost_scope),
                forecast: Cow::Owned(forecast),
            }
            .execute(&job_executor)
            .with_invalidation(refresh)
            .await
            .map(Arc::new)
        })
        .build()
        .enqueue(
            &app.work_tracker.clone(),
            app.tx.clone(),
            app,
            &cancellation,
        );

    if let Err(error) = enqueue_result {
        app.azure.scope_cost.forecasts.insert(
            period_key,
            Loadable::Failed {
                error: error.into(),
                started_at,
                finished_at: Instant::now(),
            },
        );
    }
}

/// Load Azure Consumption budgets for `scope` (shared between Cost Analysis and Budgets blades).
pub(crate) fn load_scope_budgets(app: &mut MyApp, scope: &PortalResourceScope, refresh: bool) {
    let Some(authentication) = app.ready_azure_authentication() else {
        return;
    };
    let Some(cost_scope) = portal_scope_to_cost_scope(scope) else {
        return;
    };
    let existing = app.azure.scope_cost.budgets.get(scope);
    if matches!(existing, Some(Loadable::Loading { .. }))
        || (!refresh && existing.is_some_and(|entry| !matches!(entry, Loadable::NotLoaded)))
    {
        return;
    }

    let account_generation = app.azure.account_generation;
    let executor = app.executor.clone();
    let cancellation = executor.cancellation().clone();
    let work_cache = app.work_cache.clone();
    let started_at = Instant::now();
    let scope_key = scope.clone();

    let enqueue_result = LoadableWorkBuilder::<MyApp, Arc<Vec<AzureBudget>>>::new()
        .description("Load Azure budgets")
        .setter(move |app, response| {
            if let Some(azure) = app.azure_content_mut(account_generation) {
                azure.scope_cost.budgets.insert(scope_key.clone(), response);
            }
        })
        .work(async move |cancel_scope| {
            let job_executor =
                work_cache.job_executor(&executor.with_cancellation_scope(cancel_scope))?;
            AzureBudgetListRequest {
                authentication,
                scope: Some(cost_scope),
            }
            .execute(&job_executor)
            .with_invalidation(refresh)
            .await
            .map(Arc::new)
        })
        .build()
        .enqueue(
            &app.work_tracker.clone(),
            app.tx.clone(),
            app,
            &cancellation,
        );

    if let Err(error) = enqueue_result {
        app.azure.scope_cost.budgets.insert(
            scope.clone(),
            Loadable::Failed {
                error: error.into(),
                started_at,
                finished_at: Instant::now(),
            },
        );
    }
}

/// Load Azure Cost Management alerts for `scope`.
pub(crate) fn load_scope_cost_alerts(app: &mut MyApp, scope: &PortalResourceScope, refresh: bool) {
    let Some(authentication) = app.ready_azure_authentication() else {
        return;
    };
    let Some(cost_scope) = portal_scope_to_cost_scope(scope) else {
        return;
    };
    let existing = app.azure.scope_cost.alerts.get(scope);
    if matches!(existing, Some(Loadable::Loading { .. }))
        || (!refresh && existing.is_some_and(|entry| !matches!(entry, Loadable::NotLoaded)))
    {
        return;
    }

    let account_generation = app.azure.account_generation;
    let executor = app.executor.clone();
    let cancellation = executor.cancellation().clone();
    let work_cache = app.work_cache.clone();
    let started_at = Instant::now();
    let scope_key = scope.clone();

    let enqueue_result = LoadableWorkBuilder::<MyApp, Arc<Vec<AzureCostAlert>>>::new()
        .description("Load Azure cost alerts")
        .setter(move |app, response| {
            if let Some(azure) = app.azure_content_mut(account_generation) {
                azure.scope_cost.alerts.insert(scope_key.clone(), response);
            }
        })
        .work(async move |cancel_scope| {
            let job_executor =
                work_cache.job_executor(&executor.with_cancellation_scope(cancel_scope))?;
            AzureCostAlertListRequest {
                authentication,
                scope: Some(cost_scope),
            }
            .execute(&job_executor)
            .with_invalidation(refresh)
            .await
            .map(Arc::new)
        })
        .build()
        .enqueue(
            &app.work_tracker.clone(),
            app.tx.clone(),
            app,
            &cancellation,
        );

    if let Err(error) = enqueue_result {
        app.azure.scope_cost.alerts.insert(
            scope.clone(),
            Loadable::Failed {
                error: error.into(),
                started_at,
                finished_at: Instant::now(),
            },
        );
    }
}

/// Load Azure Billing invoices for a subscription.
pub(crate) fn load_subscription_invoices(
    app: &mut MyApp,
    subscription_id: SubscriptionId,
    refresh: bool,
) {
    let Some(authentication) = app.ready_azure_authentication() else {
        return;
    };
    let existing = app.azure.scope_cost.invoices.get(&subscription_id);
    if matches!(existing, Some(Loadable::Loading { .. }))
        || (!refresh && existing.is_some_and(|entry| !matches!(entry, Loadable::NotLoaded)))
    {
        return;
    }

    let account_generation = app.azure.account_generation;
    let executor = app.executor.clone();
    let cancellation = executor.cancellation().clone();
    let work_cache = app.work_cache.clone();
    let started_at = Instant::now();

    let enqueue_result = LoadableWorkBuilder::<MyApp, Arc<Vec<AzureBillingInvoice>>>::new()
        .description("Load Azure billing invoices")
        .setter(move |app, response| {
            if let Some(azure) = app.azure_content_mut(account_generation) {
                azure.scope_cost.invoices.insert(subscription_id, response);
            }
        })
        .work(async move |cancel_scope| {
            let job_executor =
                work_cache.job_executor(&executor.with_cancellation_scope(cancel_scope))?;
            AzureBillingInvoiceListRequest {
                authentication,
                scope: AzureBillingInvoiceScope::Subscription(subscription_id),
                period_start_date: None,
                period_end_date: None,
            }
            .execute(&job_executor)
            .with_invalidation(refresh)
            .await
            .map(Arc::new)
        })
        .build()
        .enqueue(
            &app.work_tracker.clone(),
            app.tx.clone(),
            app,
            &cancellation,
        );

    if let Err(error) = enqueue_result {
        app.azure.scope_cost.invoices.insert(
            subscription_id,
            Loadable::Failed {
                error: error.into(),
                started_at,
                finished_at: Instant::now(),
            },
        );
    }
}
