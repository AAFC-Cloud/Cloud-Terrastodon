use cloud_terrastodon_azure::AzureResourceGroupId;
use cloud_terrastodon_azure::AzureStorageAccountId;
use cloud_terrastodon_azure::AzureTenantId;
use cloud_terrastodon_azure::ManagementGroupId;
use cloud_terrastodon_azure::Scope;
use cloud_terrastodon_azure::SubscriptionId;
use cloud_terrastodon_registry::register_value_presentation;

register_value_presentation!(
    AzureResourceGroupId,
    "azure.resource_group.name",
    "Resource group name",
    |id, _now| Some(id.resource_group_name.to_string()),
);

register_value_presentation!(
    AzureResourceGroupId,
    "azure.resource_group.subscription_id",
    "Subscription ID",
    |id, _now| Some(id.subscription_id.to_string()),
);

register_value_presentation!(
    AzureResourceGroupId,
    "azure.resource_group.arm_id",
    "ARM resource ID",
    |id, _now| Some(id.expanded_form()),
);

register_value_presentation!(
    AzureStorageAccountId,
    "azure.storage_account.name",
    "Account name",
    |id, _now| Some(id.storage_account_name.to_string()),
);

register_value_presentation!(
    AzureStorageAccountId,
    "azure.storage_account.resource_group",
    "Resource group",
    |id, _now| Some(id.resource_group_id.resource_group_name.to_string()),
);

register_value_presentation!(
    AzureStorageAccountId,
    "azure.storage_account.arm_id",
    "ARM resource ID",
    |id, _now| Some(id.expanded_form()),
);

register_value_presentation!(
    SubscriptionId,
    "azure.subscription.arm_id",
    "ARM scope path",
    |id, _now| Some(id.expanded_form()),
);

register_value_presentation!(
    SubscriptionId,
    "azure.subscription.short_id",
    "Short ID",
    |id, _now| Some(id.to_string().chars().take(8).collect()),
);

register_value_presentation!(
    ManagementGroupId,
    "azure.management_group.arm_id",
    "ARM resource ID",
    |id, _now| Some(id.expanded_form()),
);

register_value_presentation!(
    AzureTenantId,
    "azure.tenant.short_id",
    "Short tenant ID",
    |id, _now| Some(id.to_string().chars().take(8).collect()),
);
