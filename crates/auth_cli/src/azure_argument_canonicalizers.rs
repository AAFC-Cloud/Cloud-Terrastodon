use crate::AzureAuthenticationArgs;
use crate::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_auth_types::AuthSource;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountNamespace;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountProfile;
use cloud_terrastodon_azure::AzureTenantAliasExt;
use cloud_terrastodon_azure::AzureTenantArgument;
use cloud_terrastodon_azure::AzureTenantId;
use cloud_terrastodon_azure::list_tracked_tenant_aliases_for;
use cloud_terrastodon_execution::ArgumentPresentationChoice;
use cloud_terrastodon_execution::CanonicalizedArgument;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::PresentedArgumentSlot;
use eyre::Result;
use eyre::WrapErr;
use facet_value::VObject;
use facet_value::Value;
use std::collections::BTreeSet;

async fn resolve_local_tenant(
    argument: &AzureTenantArgument<'_>,
    executor: &CloudTerrastodonExecutor,
) -> Result<(Option<AzureTenantId>, Value, PresentedArgumentSlot)> {
    match argument {
        AzureTenantArgument::Id(id) => {
            let tenant_id = *id.as_ref();
            let mut aliases = executor.lookup_local_tenant_aliases(tenant_id)?;
            if aliases.is_empty() && executor.account_scope().is_none() {
                aliases = list_tracked_tenant_aliases_for(tenant_id)
                    .await
                    .unwrap_or_default();
            }
            let alias_labels: BTreeSet<String> =
                aliases.into_iter().map(|alias| alias.to_string()).collect();
            let canonical_id = tenant_id.to_string();
            let display = alias_labels
                .iter()
                .next()
                .cloned()
                .unwrap_or_else(|| canonical_id.clone());
            let choices = build_tenant_choices(&alias_labels, &canonical_id);
            Ok((
                Some(tenant_id),
                Value::from(canonical_id.as_str()),
                PresentedArgumentSlot {
                    path: Vec::new(),
                    display,
                    canonical_value: canonical_id,
                    choices,
                    unresolved_note: None,
                },
            ))
        }
        AzureTenantArgument::Alias(alias) => {
            let matched_alias = alias.as_ref();
            let mut resolved = executor.resolve_local_tenant_alias(matched_alias)?;
            if resolved.is_none() && executor.account_scope().is_none() {
                resolved = AzureTenantAliasExt::resolve(matched_alias, executor.cancellation())
                    .await
                    .ok();
            }

            if let Some(tenant_id) = resolved {
                let mut aliases = executor.lookup_local_tenant_aliases(tenant_id)?;
                if aliases.is_empty() && executor.account_scope().is_none() {
                    aliases = list_tracked_tenant_aliases_for(tenant_id)
                        .await
                        .unwrap_or_default();
                }
                let mut alias_labels: BTreeSet<String> =
                    aliases.into_iter().map(|entry| entry.to_string()).collect();
                let preferred_alias = matched_alias.to_string();
                alias_labels.insert(preferred_alias.clone());
                let canonical_id = tenant_id.to_string();
                let choices = build_tenant_choices(&alias_labels, &canonical_id);
                return Ok((
                    Some(tenant_id),
                    Value::from(canonical_id.as_str()),
                    PresentedArgumentSlot {
                        path: Vec::new(),
                        display: preferred_alias,
                        canonical_value: canonical_id,
                        choices,
                        unresolved_note: None,
                    },
                ));
            }

            let raw = matched_alias.to_string();
            Ok((
                None,
                Value::from(raw.as_str()),
                PresentedArgumentSlot {
                    path: Vec::new(),
                    display: raw.clone(),
                    canonical_value: raw.clone(),
                    choices: vec![ArgumentPresentationChoice {
                        label: raw.clone(),
                        value: raw,
                        is_canonical: false,
                    }],
                    unresolved_note: Some(
                        "tenant alias could not be resolved from local metadata".to_owned(),
                    ),
                },
            ))
        }
    }
}

fn build_tenant_choices(
    alias_labels: &BTreeSet<String>,
    canonical_id: &str,
) -> Vec<ArgumentPresentationChoice> {
    let mut choices = Vec::with_capacity(alias_labels.len() + 1);
    for alias in alias_labels {
        choices.push(ArgumentPresentationChoice {
            label: alias.clone(),
            value: alias.clone(),
            is_canonical: false,
        });
    }
    choices.push(ArgumentPresentationChoice {
        label: canonical_id.to_owned(),
        value: canonical_id.to_owned(),
        is_canonical: true,
    });
    choices
}

fn build_account_slot(
    argument: &CloudTerrastodonAccountArgument,
    resolved_account_id: Option<CloudTerrastodonAccountId>,
    resolved_profile: Option<CloudTerrastodonAccountProfile>,
    executor: &CloudTerrastodonExecutor,
) -> Result<(Value, PresentedArgumentSlot)> {
    if let Some(account_id) = resolved_account_id {
        let profile = match resolved_profile {
            Some(profile) => Some(profile),
            None => executor
                .lookup_account_metadata(&CloudTerrastodonAccountArgument::Id(account_id))?,
        };
        let canonical_id = account_id.to_string();
        let alias = profile
            .map(|entry| entry.alias.to_string())
            .or_else(|| match argument {
                CloudTerrastodonAccountArgument::Alias(alias) => Some(alias.to_string()),
                CloudTerrastodonAccountArgument::Id(_) => None,
            });
        let (display, choices) = if let Some(alias) = alias {
            (
                alias.clone(),
                vec![
                    ArgumentPresentationChoice {
                        label: alias.clone(),
                        value: alias,
                        is_canonical: false,
                    },
                    ArgumentPresentationChoice {
                        label: canonical_id.clone(),
                        value: canonical_id.clone(),
                        is_canonical: true,
                    },
                ],
            )
        } else {
            (
                canonical_id.clone(),
                vec![ArgumentPresentationChoice {
                    label: canonical_id.clone(),
                    value: canonical_id.clone(),
                    is_canonical: true,
                }],
            )
        };
        return Ok((
            Value::from(canonical_id.as_str()),
            PresentedArgumentSlot {
                path: Vec::new(),
                display,
                canonical_value: canonical_id,
                choices,
                unresolved_note: None,
            },
        ));
    }

    match argument {
        CloudTerrastodonAccountArgument::Id(account_id) => {
            let canonical_id = account_id.to_string();
            Ok((
                Value::from(canonical_id.as_str()),
                PresentedArgumentSlot {
                    path: Vec::new(),
                    display: canonical_id.clone(),
                    canonical_value: canonical_id.clone(),
                    choices: vec![ArgumentPresentationChoice {
                        label: canonical_id.clone(),
                        value: canonical_id.clone(),
                        is_canonical: true,
                    }],
                    unresolved_note: None,
                },
            ))
        }
        CloudTerrastodonAccountArgument::Alias(alias) => {
            let raw = alias.to_string();
            Ok((
                Value::from(raw.as_str()),
                PresentedArgumentSlot {
                    path: Vec::new(),
                    display: raw.clone(),
                    canonical_value: raw.clone(),
                    choices: vec![ArgumentPresentationChoice {
                        label: raw.clone(),
                        value: raw,
                        is_canonical: false,
                    }],
                    unresolved_note: Some(
                        "account alias could not be resolved from local metadata".to_owned(),
                    ),
                },
            ))
        }
    }
}

fn canonicalize_azure_tenant_argument<'a>(
    argument: AzureTenantArgument<'static>,
    executor: &'a CloudTerrastodonExecutor,
) -> ExecutionFuture<'a, CanonicalizedArgument> {
    Box::pin(async move {
        let (_, value, slot) = resolve_local_tenant(&argument, executor).await?;
        Ok(CanonicalizedArgument::scalar(value, slot))
    })
}

fn canonicalize_azure_authentication_args<'a>(
    args: AzureAuthenticationArgs,
    executor: &'a CloudTerrastodonExecutor,
) -> ExecutionFuture<'a, CanonicalizedArgument> {
    Box::pin(async move {
        let mut slots = Vec::new();
        let (resolved_tenant_id, tenant_value) = if let Some(tenant) = &args.tenant {
            let (tenant_id, value, slot) = resolve_local_tenant(tenant, executor).await?;
            slots.push(slot.with_path_prefix(&["tenant".to_owned()]));
            (tenant_id, value)
        } else {
            (None, Value::NULL)
        };

        let mut resolved_auth_source: Option<AuthSource> = None;
        let account_value = if let Some(account) = &args.account {
            let selector = account.to_string();
            let mut resolved_account_id = None;
            let mut resolved_profile = None;

            if let Some(tenant_id) = resolved_tenant_id {
                if let Ok(selection) = executor.resolve_azure_authentication(
                    tenant_id,
                    Some(&selector),
                    args.auth_source,
                ) {
                    resolved_account_id = Some(selection.account_id);
                    resolved_auth_source = Some(AuthSource::from(selection.auth_source));
                } else if args.auth_source != AuthSource::Auto
                    && let Ok(selection) = executor.resolve_azure_authentication(
                        tenant_id,
                        Some(&selector),
                        AuthSource::Auto,
                    )
                {
                    resolved_account_id = Some(selection.account_id);
                } else if let Some(profile) = executor.lookup_account_metadata(account)?
                    && matches!(
                        profile.namespace,
                        CloudTerrastodonAccountNamespace::Entra {
                            tenant_id: profile_tenant_id
                        } if profile_tenant_id == tenant_id
                    )
                {
                    resolved_account_id = Some(profile.id);
                    if args.auth_source == AuthSource::Auto
                        && let Ok(selection) = profile.azure_bearer_selection(AuthSource::Auto)
                    {
                        resolved_auth_source = Some(AuthSource::from(selection.auth_source));
                    }
                    resolved_profile = Some(profile);
                }
            } else if args.tenant.is_none() {
                if let Ok(selection) =
                    executor.resolve_azure_account_authentication(account, args.auth_source)
                {
                    resolved_account_id = Some(selection.account_id);
                    resolved_auth_source = Some(AuthSource::from(selection.auth_source));
                } else if args.auth_source != AuthSource::Auto
                    && let Ok(selection) =
                        executor.resolve_azure_account_authentication(account, AuthSource::Auto)
                {
                    resolved_account_id = Some(selection.account_id);
                } else if let Some(profile) = executor.lookup_account_metadata(account)? {
                    resolved_account_id = Some(profile.id);
                    if args.auth_source == AuthSource::Auto
                        && let Ok(selection) = profile.azure_bearer_selection(AuthSource::Auto)
                    {
                        resolved_auth_source = Some(AuthSource::from(selection.auth_source));
                    }
                    resolved_profile = Some(profile);
                }
            }

            let (value, slot) =
                build_account_slot(account, resolved_account_id, resolved_profile, executor)?;
            slots.push(slot.with_path_prefix(&["account".to_owned()]));
            value
        } else {
            Value::NULL
        };

        let effective_auth_source = if args.auth_source == AuthSource::Auto {
            resolved_auth_source.unwrap_or(args.auth_source)
        } else {
            args.auth_source
        };
        let auth_source_value = facet_value::to_value(&effective_auth_source)
            .wrap_err("serializing canonical Azure auth_source")?;

        let mut object = VObject::with_capacity(3);
        object.insert("account", account_value);
        object.insert("auth_source", auth_source_value);
        object.insert("tenant", tenant_value);
        Ok(CanonicalizedArgument {
            value: object.into_value(),
            slots,
        })
    })
}

fn canonicalize_azure_devops_authentication_args<'a>(
    args: AzureDevOpsAuthenticationArgs,
    executor: &'a CloudTerrastodonExecutor,
) -> ExecutionFuture<'a, CanonicalizedArgument> {
    Box::pin(async move {
        let mut slots = Vec::new();
        let (resolved_tenant_id, tenant_value) = if let Some(tenant) = &args.tenant {
            let (tenant_id, value, slot) = resolve_local_tenant(tenant, executor).await?;
            slots.push(slot.with_path_prefix(&["tenant".to_owned()]));
            (tenant_id, value)
        } else {
            (None, Value::NULL)
        };

        let mut resolved_auth_source: Option<AuthSource> = None;
        let account_value = if let Some(account) = &args.account {
            let selector = account.to_string();
            let mut resolved_account_id = None;
            let mut resolved_profile = None;

            if let Some(tenant_id) = resolved_tenant_id {
                if args.auth_source != AuthSource::PersonalAccessToken {
                    if let Ok(selection) = executor.resolve_azure_authentication(
                        tenant_id,
                        Some(&selector),
                        args.auth_source,
                    ) {
                        resolved_account_id = Some(selection.account_id);
                        resolved_auth_source = Some(AuthSource::from(selection.auth_source));
                    } else if args.auth_source != AuthSource::Auto
                        && let Ok(selection) = executor.resolve_azure_authentication(
                            tenant_id,
                            Some(&selector),
                            AuthSource::Auto,
                        )
                    {
                        resolved_account_id = Some(selection.account_id);
                    }
                }
                if resolved_account_id.is_none()
                    && let Some(profile) = executor.lookup_account_metadata(account)?
                    && matches!(
                        profile.namespace,
                        CloudTerrastodonAccountNamespace::Entra {
                            tenant_id: profile_tenant_id
                        } if profile_tenant_id == tenant_id
                    )
                {
                    resolved_account_id = Some(profile.id);
                    if args.auth_source == AuthSource::Auto
                        && let Ok(source) = profile.select_source(AuthSource::Auto)
                    {
                        resolved_auth_source = source.auth_source();
                    }
                    resolved_profile = Some(profile);
                }
            } else if args.tenant.is_none() {
                if args.auth_source != AuthSource::PersonalAccessToken {
                    if let Ok(selection) =
                        executor.resolve_azure_account_authentication(account, args.auth_source)
                    {
                        resolved_account_id = Some(selection.account_id);
                        resolved_auth_source = Some(AuthSource::from(selection.auth_source));
                    } else if args.auth_source != AuthSource::Auto
                        && let Ok(selection) =
                            executor.resolve_azure_account_authentication(account, AuthSource::Auto)
                    {
                        resolved_account_id = Some(selection.account_id);
                    }
                }
                if resolved_account_id.is_none()
                    && let Some(profile) = executor.lookup_account_metadata(account)?
                {
                    resolved_account_id = Some(profile.id);
                    if args.auth_source == AuthSource::Auto
                        && let Ok(source) = profile.select_source(AuthSource::Auto)
                    {
                        resolved_auth_source = source.auth_source();
                    }
                    resolved_profile = Some(profile);
                }
            }

            let (value, slot) =
                build_account_slot(account, resolved_account_id, resolved_profile, executor)?;
            slots.push(slot.with_path_prefix(&["account".to_owned()]));
            value
        } else {
            Value::NULL
        };

        let effective_auth_source = if args.auth_source == AuthSource::Auto {
            resolved_auth_source.unwrap_or(args.auth_source)
        } else {
            args.auth_source
        };
        let auth_source_value = facet_value::to_value(&effective_auth_source)
            .wrap_err("serializing canonical Azure DevOps auth_source")?;

        let mut object = VObject::with_capacity(3);
        object.insert("account", account_value);
        object.insert("auth_source", auth_source_value);
        object.insert("tenant", tenant_value);
        Ok(CanonicalizedArgument {
            value: object.into_value(),
            slots,
        })
    })
}

cloud_terrastodon_execution::register_argument_canonicalizer!(
    AzureTenantArgument<'static>,
    canonicalize_azure_tenant_argument
);

cloud_terrastodon_execution::register_argument_canonicalizer!(
    AzureAuthenticationArgs,
    canonicalize_azure_authentication_args
);

cloud_terrastodon_execution::register_argument_canonicalizer!(
    AzureDevOpsAuthenticationArgs,
    canonicalize_azure_devops_authentication_args
);

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_auth_types::AuthenticationSelection;
    use cloud_terrastodon_auth_types::Authorization;
    use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
    use cloud_terrastodon_auth_types::AzureCredentialResource;
    use cloud_terrastodon_auth_types::CloudTerrastodonAccountCredential;
    use cloud_terrastodon_auth_types::CloudTerrastodonAccountScope;
    use cloud_terrastodon_auth_types::ContainerRegistryBearerChallenge;
    use cloud_terrastodon_azure::AzureTenantAlias;
    use cloud_terrastodon_azure_devops_types::AzureDevOpsOrganizationUrl;
    use cloud_terrastodon_cache::AuthPartition;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AuthenticationProvider;
    use cloud_terrastodon_execution::Peek;
    use cloud_terrastodon_execution::start_canonicalizing_arguments;
    use eyre::bail;
    use facet::Facet;
    use std::collections::HashMap;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;

    #[derive(Debug, Default)]
    struct InMemoryLocalMetadataProvider {
        tenant_aliases: HashMap<AzureTenantId, Vec<AzureTenantAlias>>,
        profiles: Vec<CloudTerrastodonAccountProfile>,
    }

    impl InMemoryLocalMetadataProvider {
        fn matching_profile(
            &self,
            tenant_id: AzureTenantId,
            selector: &str,
        ) -> Option<&CloudTerrastodonAccountProfile> {
            let parsed = selector.parse::<CloudTerrastodonAccountArgument>().ok()?;
            self.profiles.iter().find(|profile| {
                let in_tenant = matches!(
                    profile.namespace,
                    CloudTerrastodonAccountNamespace::Entra {
                        tenant_id: profile_tenant
                    } if profile_tenant == tenant_id
                );
                if !in_tenant {
                    return false;
                }
                match &parsed {
                    CloudTerrastodonAccountArgument::Id(id) => profile.id == *id,
                    CloudTerrastodonAccountArgument::Alias(alias) => profile.alias == *alias,
                }
            })
        }
    }

    impl AuthenticationProvider for InMemoryLocalMetadataProvider {
        fn resolve_azure_authentication(
            &self,
            tenant_id: AzureTenantId,
            account: Option<&str>,
            source: AuthSource,
        ) -> Result<AzureBearerAuthenticationSelection> {
            let Some(selector) = account else {
                bail!("canonicalization tests must never request an ambient default account");
            };
            let Some(profile) = self.matching_profile(tenant_id, selector) else {
                bail!("account {selector:?} not found in tenant {tenant_id}");
            };
            profile.azure_bearer_selection(source)
        }

        fn resolve_azure_account_authentication(
            &self,
            account: &CloudTerrastodonAccountArgument,
            source: AuthSource,
        ) -> Result<AzureBearerAuthenticationSelection> {
            let matches: Vec<_> = self
                .profiles
                .iter()
                .filter(|profile| {
                    matches!(
                        profile.namespace,
                        CloudTerrastodonAccountNamespace::Entra { .. }
                    ) && match account {
                        CloudTerrastodonAccountArgument::Id(id) => profile.id == *id,
                        CloudTerrastodonAccountArgument::Alias(alias) => profile.alias == *alias,
                    }
                })
                .collect();
            if matches.len() != 1 {
                bail!("account {account} did not resolve uniquely");
            }
            matches[0].azure_bearer_selection(source)
        }

        fn lookup_account_metadata(
            &self,
            selector: &CloudTerrastodonAccountArgument,
        ) -> Result<Option<CloudTerrastodonAccountProfile>> {
            match selector {
                CloudTerrastodonAccountArgument::Id(id) => {
                    Ok(self.profiles.iter().find(|profile| profile.id == *id).cloned())
                }
                CloudTerrastodonAccountArgument::Alias(alias) => {
                    let matches: Vec<_> = self
                        .profiles
                        .iter()
                        .filter(|profile| profile.alias == *alias)
                        .cloned()
                        .collect();
                    if matches.len() == 1 {
                        Ok(matches.into_iter().next())
                    } else {
                        Ok(None)
                    }
                }
            }
        }

        fn resolve_local_tenant_alias(
            &self,
            alias: &AzureTenantAlias,
        ) -> Result<Option<AzureTenantId>> {
            let matches: Vec<_> = self
                .tenant_aliases
                .iter()
                .filter_map(|(tenant_id, aliases)| aliases.contains(alias).then_some(*tenant_id))
                .collect();
            if matches.len() == 1 {
                Ok(Some(matches[0]))
            } else {
                Ok(None)
            }
        }

        fn lookup_local_tenant_aliases(
            &self,
            tenant_id: AzureTenantId,
        ) -> Result<Vec<AzureTenantAlias>> {
            Ok(self
                .tenant_aliases
                .get(&tenant_id)
                .cloned()
                .unwrap_or_default())
        }

        fn admit(&self, _selection: &AuthenticationSelection) -> Result<AuthPartition> {
            panic!("canonicalization must never admit credentials");
        }

        fn authorization<'a>(
            &'a self,
            _selection: &'a AuthenticationSelection,
            _resource: AzureCredentialResource,
            _executor: &'a CloudTerrastodonExecutor,
        ) -> ExecutionFuture<'a, Authorization> {
            panic!("canonicalization must never acquire credentials");
        }

        fn container_registry_authorization<'a>(
            &'a self,
            _selection: &'a AuthenticationSelection,
            _challenge: &'a ContainerRegistryBearerChallenge,
            _executor: &'a CloudTerrastodonExecutor,
        ) -> ExecutionFuture<'a, Authorization> {
            panic!("canonicalization must never exchange container registry credentials");
        }
    }

    #[derive(Debug, Clone, Facet)]
    struct NestedAzureCommand {
        auth: AzureAuthenticationArgs,
        filter: Option<String>,
    }

    #[derive(Debug, Clone, Facet)]
    struct FlattenedAzureCommand {
        #[facet(flatten)]
        authentication: AzureAuthenticationArgs,
        filter: Option<String>,
    }

    #[derive(Debug, Clone, Facet)]
    struct NestedAzureDevOpsCommand {
        auth: AzureDevOpsAuthenticationArgs,
        org: AzureDevOpsOrganizationUrl,
    }

    struct CanonicalizerTestFixture {
        provider: Arc<InMemoryLocalMetadataProvider>,
        personal_tenant: AzureTenantId,
        work_tenant: AzureTenantId,
        personal_account: CloudTerrastodonAccountId,
        work_personal_account: CloudTerrastodonAccountId,
        work_account: CloudTerrastodonAccountId,
        pat_account: CloudTerrastodonAccountId,
        personal_profile: CloudTerrastodonAccountProfile,
    }

    fn build_fixture() -> Result<CanonicalizerTestFixture> {
        let personal_tenant: AzureTenantId = "11111111-1111-4111-8111-111111111111".parse()?;
        let work_tenant: AzureTenantId = "22222222-2222-4222-8222-222222222222".parse()?;
        let personal_account: CloudTerrastodonAccountId =
            "33333333-3333-4333-8333-333333333333".parse()?;
        let work_personal_account: CloudTerrastodonAccountId =
            "34444444-4444-4444-8444-444444444444".parse()?;
        let work_account: CloudTerrastodonAccountId =
            "44444444-4444-4444-8444-444444444444".parse()?;
        let pat_account: CloudTerrastodonAccountId =
            "55555555-5555-4555-8555-555555555555".parse()?;

        let personal_profile = CloudTerrastodonAccountProfile::new(
            personal_account,
            "personal".parse()?,
            CloudTerrastodonAccountCredential::AzureCli {
                tenant_id: personal_tenant,
            },
        );
        // Intentionally reuse the alias "personal" in a second tenant so standalone
        // alias lookup is ambiguous and AzureAuthenticationArgs must use tenant context.
        let work_personal_profile = CloudTerrastodonAccountProfile::new(
            work_personal_account,
            "personal".parse()?,
            CloudTerrastodonAccountCredential::AzureCli {
                tenant_id: work_tenant,
            },
        );
        let work_profile = CloudTerrastodonAccountProfile::new(
            work_account,
            "work".parse()?,
            CloudTerrastodonAccountCredential::AzureCli {
                tenant_id: work_tenant,
            },
        );
        let pat_profile = CloudTerrastodonAccountProfile::new(
            pat_account,
            "devops-pat".parse()?,
            CloudTerrastodonAccountCredential::AzureDevOpsPersonalAccessToken {
                organization: "contoso".parse()?,
            },
        );

        let mut tenant_aliases = HashMap::new();
        tenant_aliases.insert(personal_tenant, vec!["personal".parse()?]);
        tenant_aliases.insert(work_tenant, vec!["work".parse()?]);

        let provider = Arc::new(InMemoryLocalMetadataProvider {
            tenant_aliases,
            profiles: vec![
                personal_profile.clone(),
                work_personal_profile,
                work_profile,
                pat_profile,
            ],
        });

        Ok(CanonicalizerTestFixture {
            provider,
            personal_tenant,
            work_tenant,
            personal_account,
            work_personal_account,
            work_account,
            pat_account,
            personal_profile,
        })
    }

    #[tokio::test]
    async fn azure_auth_aliases_and_guids_canonicalize_equally_with_nested_slots() -> Result<()> {
        let fixture = build_fixture()?;

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    fixture.provider,
                    scope,
                );

                let by_aliases = NestedAzureCommand {
                    auth: AzureAuthenticationArgs {
                        tenant: Some("personal".parse()?),
                        account: Some("personal".parse()?),
                        auth_source: AuthSource::Auto,
                    },
                    filter: Some("prod".to_owned()),
                };
                let by_guids = NestedAzureCommand {
                    auth: AzureAuthenticationArgs {
                        tenant: Some(fixture.personal_tenant.into()),
                        account: Some(CloudTerrastodonAccountArgument::Id(
                            fixture.personal_account,
                        )),
                        auth_source: AuthSource::AzureCli,
                    },
                    filter: Some("prod".to_owned()),
                };
                let same_alias_other_tenant = NestedAzureCommand {
                    auth: AzureAuthenticationArgs {
                        tenant: Some("work".parse()?),
                        account: Some("personal".parse()?),
                        auth_source: AuthSource::Auto,
                    },
                    filter: Some("prod".to_owned()),
                };
                let same_alias_other_tenant_guids = NestedAzureCommand {
                    auth: AzureAuthenticationArgs {
                        tenant: Some(fixture.work_tenant.into()),
                        account: Some(CloudTerrastodonAccountArgument::Id(
                            fixture.work_personal_account,
                        )),
                        auth_source: AuthSource::AzureCli,
                    },
                    filter: Some("prod".to_owned()),
                };
                let unrelated_tenant = NestedAzureCommand {
                    auth: AzureAuthenticationArgs {
                        tenant: Some(fixture.work_tenant.into()),
                        account: Some(CloudTerrastodonAccountArgument::Id(
                            fixture.personal_account,
                        )),
                        auth_source: AuthSource::AzureCli,
                    },
                    filter: Some("prod".to_owned()),
                };
                let unrelated_account = NestedAzureCommand {
                    auth: AzureAuthenticationArgs {
                        tenant: Some(fixture.personal_tenant.into()),
                        account: Some(CloudTerrastodonAccountArgument::Id(fixture.work_account)),
                        auth_source: AuthSource::AzureCli,
                    },
                    filter: Some("prod".to_owned()),
                };

                let alias_res =
                    start_canonicalizing_arguments(Peek::new(&by_aliases), &executor).await?;
                let guid_res =
                    start_canonicalizing_arguments(Peek::new(&by_guids), &executor).await?;
                let work_personal_alias_res =
                    start_canonicalizing_arguments(Peek::new(&same_alias_other_tenant), &executor)
                        .await?;
                let work_personal_guid_res = start_canonicalizing_arguments(
                    Peek::new(&same_alias_other_tenant_guids),
                    &executor,
                )
                .await?;
                let other_tenant_res =
                    start_canonicalizing_arguments(Peek::new(&unrelated_tenant), &executor).await?;
                let other_account_res =
                    start_canonicalizing_arguments(Peek::new(&unrelated_account), &executor)
                        .await?;

                assert_eq!(alias_res.canonical, guid_res.canonical);
                assert_eq!(
                    work_personal_alias_res.canonical,
                    work_personal_guid_res.canonical
                );
                assert_ne!(alias_res.canonical, work_personal_alias_res.canonical);
                assert_ne!(alias_res.canonical, other_tenant_res.canonical);
                assert_ne!(alias_res.canonical, other_account_res.canonical);

                let expected_tenant_choices = vec![
                    ArgumentPresentationChoice {
                        label: "personal".to_owned(),
                        value: "personal".to_owned(),
                        is_canonical: false,
                    },
                    ArgumentPresentationChoice {
                        label: fixture.personal_tenant.to_string(),
                        value: fixture.personal_tenant.to_string(),
                        is_canonical: true,
                    },
                ];
                let expected_account_choices = vec![
                    ArgumentPresentationChoice {
                        label: "personal".to_owned(),
                        value: "personal".to_owned(),
                        is_canonical: false,
                    },
                    ArgumentPresentationChoice {
                        label: fixture.personal_account.to_string(),
                        value: fixture.personal_account.to_string(),
                        is_canonical: true,
                    },
                ];

                for result in [&alias_res, &guid_res] {
                    let tenant_slot = result
                        .presented
                        .slot(&["auth", "tenant"])
                        .expect("nested tenant presentation slot");
                    assert_eq!(tenant_slot.display, "personal");
                    assert_eq!(
                        tenant_slot.canonical_value,
                        fixture.personal_tenant.to_string()
                    );
                    assert_eq!(tenant_slot.choices, expected_tenant_choices);
                    assert_eq!(tenant_slot.unresolved_note, None);

                    let account_slot = result
                        .presented
                        .slot(&["auth", "account"])
                        .expect("nested account presentation slot");
                    assert_eq!(account_slot.display, "personal");
                    assert_eq!(
                        account_slot.canonical_value,
                        fixture.personal_account.to_string()
                    );
                    assert_eq!(account_slot.choices, expected_account_choices);
                    assert_eq!(account_slot.unresolved_note, None);
                }

                // Flattened CLI structs keep the canonicalizer active and place slots at CLI flag paths.
                let flattened_alias = FlattenedAzureCommand {
                    authentication: by_aliases.auth,
                    filter: Some("prod".to_owned()),
                };
                let flattened_guid = FlattenedAzureCommand {
                    authentication: by_guids.auth,
                    filter: Some("prod".to_owned()),
                };
                let flat_alias_res =
                    start_canonicalizing_arguments(Peek::new(&flattened_alias), &executor).await?;
                let flat_guid_res =
                    start_canonicalizing_arguments(Peek::new(&flattened_guid), &executor).await?;
                assert_eq!(flat_alias_res.canonical, flat_guid_res.canonical);
                assert_eq!(
                    flat_alias_res
                        .presented
                        .slot(&["tenant"])
                        .expect("flattened tenant slot")
                        .display,
                    "personal"
                );
                assert_eq!(
                    flat_alias_res
                        .presented
                        .slot(&["account"])
                        .expect("flattened account slot")
                        .display,
                    "personal"
                );

                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn demo_mode_account_scope_isolates_tenant_and_account_aliases() -> Result<()> {
        let fixture = build_fixture()?;

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    fixture.provider,
                    scope,
                )
                .with_account_scope(CloudTerrastodonAccountScope::from(
                    &fixture.personal_profile,
                ));

                // In-scope aliases resolve to canonical GUIDs normally.
                let in_scope = AzureAuthenticationArgs {
                    tenant: Some("personal".parse()?),
                    account: Some("personal".parse()?),
                    auth_source: AuthSource::Auto,
                };
                let in_scope_res =
                    start_canonicalizing_arguments(Peek::new(&in_scope), &executor).await?;
                let in_scope_obj = in_scope_res
                    .canonical
                    .as_value()
                    .as_object()
                    .expect("auth args canonicalize to object");
                assert_eq!(
                    in_scope_obj.get("tenant"),
                    Some(&Value::from(fixture.personal_tenant.to_string().as_str()))
                );
                assert_eq!(
                    in_scope_obj.get("account"),
                    Some(&Value::from(fixture.personal_account.to_string().as_str()))
                );

                // Out-of-scope tenant and account aliases must never resolve or disclose GUIDs.
                let out_of_scope_aliases = AzureAuthenticationArgs {
                    tenant: Some("work".parse()?),
                    account: Some("work".parse()?),
                    auth_source: AuthSource::Auto,
                };
                let out_of_scope_res =
                    start_canonicalizing_arguments(Peek::new(&out_of_scope_aliases), &executor)
                        .await?;
                let out_of_scope_obj = out_of_scope_res
                    .canonical
                    .as_value()
                    .as_object()
                    .expect("auth args canonicalize to object");
                assert_eq!(out_of_scope_obj.get("tenant"), Some(&Value::from("work")));
                assert_eq!(out_of_scope_obj.get("account"), Some(&Value::from("work")));
                assert!(
                    out_of_scope_res
                        .presented
                        .slot(&["tenant"])
                        .expect("unresolved tenant slot")
                        .unresolved_note
                        .is_some()
                );
                assert!(
                    out_of_scope_res
                        .presented
                        .slot(&["account"])
                        .expect("unresolved account slot")
                        .unresolved_note
                        .is_some()
                );

                // Querying an out-of-scope tenant GUID must not disclose its aliases in demo mode.
                let out_of_scope_guid: AzureTenantArgument<'static> = fixture.work_tenant.into();
                let guid_res =
                    start_canonicalizing_arguments(Peek::new(&out_of_scope_guid), &executor)
                        .await?;
                let guid_slot = guid_res.presented.slot(&[]).expect("tenant GUID slot");
                assert_eq!(guid_slot.display, fixture.work_tenant.to_string());
                assert_eq!(guid_slot.choices.len(), 1);
                assert!(guid_slot.choices[0].is_canonical);

                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn omitted_selectors_stay_null_without_ambient_default_resolution() -> Result<()> {
        let fixture = build_fixture()?;

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    fixture.provider,
                    scope,
                );

                let omitted_azure = AzureAuthenticationArgs::default();
                let azure_res =
                    start_canonicalizing_arguments(Peek::new(&omitted_azure), &executor).await?;
                let azure_obj = azure_res
                    .canonical
                    .as_value()
                    .as_object()
                    .expect("AzureAuthenticationArgs canonicalizes to object");
                assert_eq!(azure_obj.get("tenant"), Some(&Value::NULL));
                assert_eq!(azure_obj.get("account"), Some(&Value::NULL));
                assert_eq!(azure_obj.get("auth_source"), Some(&Value::from("auto")));
                assert!(azure_res.presented.slots.is_empty());

                let omitted_devops = AzureDevOpsAuthenticationArgs::default();
                let devops_res =
                    start_canonicalizing_arguments(Peek::new(&omitted_devops), &executor).await?;
                let devops_obj = devops_res
                    .canonical
                    .as_value()
                    .as_object()
                    .expect("AzureDevOpsAuthenticationArgs canonicalizes to object");
                assert_eq!(devops_obj.get("tenant"), Some(&Value::NULL));
                assert_eq!(devops_obj.get("account"), Some(&Value::NULL));
                assert_eq!(devops_obj.get("auth_source"), Some(&Value::from("auto")));
                assert!(devops_res.presented.slots.is_empty());

                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn azure_devops_auth_canonicalizes_bearer_and_pat_forms() -> Result<()> {
        let fixture = build_fixture()?;

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    fixture.provider,
                    scope,
                );

                let bearer_alias = NestedAzureDevOpsCommand {
                    auth: AzureDevOpsAuthenticationArgs {
                        tenant: Some("personal".parse()?),
                        account: Some("personal".parse()?),
                        auth_source: AuthSource::Auto,
                    },
                    org: "Contoso".parse()?,
                };
                let bearer_guid = NestedAzureDevOpsCommand {
                    auth: AzureDevOpsAuthenticationArgs {
                        tenant: Some(fixture.personal_tenant.into()),
                        account: Some(CloudTerrastodonAccountArgument::Id(
                            fixture.personal_account,
                        )),
                        auth_source: AuthSource::AzureCli,
                    },
                    org: "https://contoso.visualstudio.com".parse()?,
                };

                let bearer_alias_res =
                    start_canonicalizing_arguments(Peek::new(&bearer_alias), &executor).await?;
                let bearer_guid_res =
                    start_canonicalizing_arguments(Peek::new(&bearer_guid), &executor).await?;
                assert_eq!(bearer_alias_res.canonical, bearer_guid_res.canonical);
                assert_eq!(
                    bearer_alias_res
                        .presented
                        .slot(&["auth", "tenant"])
                        .expect("DevOps tenant slot")
                        .display,
                    "personal"
                );
                assert_eq!(
                    bearer_alias_res
                        .presented
                        .slot(&["auth", "account"])
                        .expect("DevOps account slot")
                        .display,
                    "personal"
                );
                assert_eq!(
                    bearer_alias_res
                        .presented
                        .slot(&["org"])
                        .expect("DevOps org slot")
                        .canonical_value,
                    "https://dev.azure.com/contoso"
                );

                let pat_alias = AzureDevOpsAuthenticationArgs {
                    tenant: None,
                    account: Some("devops-pat".parse()?),
                    auth_source: AuthSource::Auto,
                };
                let pat_guid = AzureDevOpsAuthenticationArgs {
                    tenant: None,
                    account: Some(CloudTerrastodonAccountArgument::Id(fixture.pat_account)),
                    auth_source: AuthSource::PersonalAccessToken,
                };
                let pat_alias_res =
                    start_canonicalizing_arguments(Peek::new(&pat_alias), &executor).await?;
                let pat_guid_res =
                    start_canonicalizing_arguments(Peek::new(&pat_guid), &executor).await?;
                assert_eq!(pat_alias_res.canonical, pat_guid_res.canonical);
                let pat_slot = pat_alias_res
                    .presented
                    .slot(&["account"])
                    .expect("PAT account slot");
                assert_eq!(pat_slot.display, "devops-pat");
                assert_eq!(pat_slot.canonical_value, fixture.pat_account.to_string());

                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn standalone_account_argument_resolves_alias_and_guid_choices() -> Result<()> {
        use crate::AccountLoginAzureArgs;
        use cloud_terrastodon_auth_types::AzureBearerAuthSource;

        let fixture = build_fixture()?;
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    fixture.provider,
                    scope,
                );

                let by_guid = AccountLoginAzureArgs {
                    account: CloudTerrastodonAccountArgument::Id(fixture.work_account),
                    source: Some(AzureBearerAuthSource::AzureCli),
                    device_code: false,
                    reauthenticate: true,
                };
                let by_alias = AccountLoginAzureArgs {
                    account: "work".parse()?,
                    source: Some(AzureBearerAuthSource::AzureCli),
                    device_code: false,
                    reauthenticate: true,
                };

                let guid_res =
                    start_canonicalizing_arguments(Peek::new(&by_guid), &executor).await?;
                let alias_res =
                    start_canonicalizing_arguments(Peek::new(&by_alias), &executor).await?;

                assert_eq!(guid_res.canonical, alias_res.canonical);
                for result in [&guid_res, &alias_res] {
                    let slot = result
                        .presented
                        .slot(&["account"])
                        .expect("standalone account slot");
                    assert_eq!(slot.display, "work");
                    assert_eq!(slot.canonical_value, fixture.work_account.to_string());
                    assert_eq!(slot.choices.len(), 2);
                    assert_eq!(slot.choices[0].label, "work");
                    assert!(!slot.choices[0].is_canonical);
                    assert_eq!(slot.choices[1].label, fixture.work_account.to_string());
                    assert!(slot.choices[1].is_canonical);
                }
                eyre::Ok(())
            })
            .await
    }
}
