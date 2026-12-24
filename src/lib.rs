//! Cloud Terrastodon meta crate.
//!
//! This crate provides:
//! - A binary entrypoint (main.rs) for the CLI.
//! - Optional feature-gated re-exports of the subcrates so downstream users can
//!   depend on a single crate and opt into only what they need, or enable the
//!   `full` feature to get everything.
//!
//! Features:
//! - `full`: Enables all features listed below.
//! - `pathing`, `config`, `azure`, `azure-types`, `azure-resource-types`,
//!   `azure-devops`, `azure-devops-types`, `hcl`, `hcl-types`, `user-input`,
//!   `command`, `software`, `zombies`, `relative-location`, `ui-ratatui`, `ui-shell`,
//!   `ui-egui`, `azure-locations`, `auth`, `auth-types`, `execution`, `rest`, `source`,
//!   `source-types`.
//! - `bmc-helix`, `bmc-helix-types`, `bmc-helix-cli`: BMC Helix SDK, models, and commands.
//! - `ollama`, `ollama-types`, `ollama-cli`: Local Ollama SDK, models, and commands.
//! - `shell`: Typed command pipelines for Cloud Terrastodon.
//! - `azure-cli`, `azure-devops-cli`, `source-cli`, `auth-cli`, `cli-types`: Reusable command
//!   groups and shared command-line input contracts.

// One pub use per optional subcrate, behind its feature flag.
#[cfg(feature = "app")]
pub use cloud_terrastodon_app as app;
#[cfg(feature = "auth")]
pub use cloud_terrastodon_auth as auth;
#[cfg(feature = "auth-cli")]
pub use cloud_terrastodon_auth_cli as auth_cli;
#[cfg(feature = "auth-types")]
pub use cloud_terrastodon_auth_types as auth_types;
#[cfg(feature = "azure")]
pub use cloud_terrastodon_azure as azure;
#[cfg(feature = "azure-cli")]
pub use cloud_terrastodon_azure_cli as azure_cli;
#[cfg(feature = "azure-devops")]
pub use cloud_terrastodon_azure_devops as azure_devops;
#[cfg(feature = "azure-devops-cli")]
pub use cloud_terrastodon_azure_devops_cli as azure_devops_cli;
#[cfg(feature = "azure-devops-types")]
pub use cloud_terrastodon_azure_devops_types as azure_devops_types;
#[cfg(feature = "azure-resource-types")]
pub use cloud_terrastodon_azure_resource_types as azure_resource_types;
#[cfg(feature = "azure-types")]
pub use cloud_terrastodon_azure_types as azure_types;
#[cfg(feature = "bmc-helix")]
pub use cloud_terrastodon_bmc_helix as bmc_helix;
#[cfg(feature = "bmc-helix-cli")]
pub use cloud_terrastodon_bmc_helix_cli as bmc_helix_cli;
#[cfg(feature = "bmc-helix-types")]
pub use cloud_terrastodon_bmc_helix_types as bmc_helix_types;
#[cfg(feature = "cli-types")]
pub use cloud_terrastodon_cli_types as cli_types;
#[cfg(feature = "command")]
pub use cloud_terrastodon_command as command;
#[cfg(feature = "config")]
pub use cloud_terrastodon_config as config;
#[cfg(feature = "execution")]
pub use cloud_terrastodon_execution as execution;
#[cfg(feature = "hcl")]
pub use cloud_terrastodon_hcl as hcl;
#[cfg(feature = "hcl-types")]
pub use cloud_terrastodon_hcl_types as hcl_types;
#[cfg(feature = "ollama")]
pub use cloud_terrastodon_ollama as ollama;
#[cfg(feature = "ollama-cli")]
pub use cloud_terrastodon_ollama_cli as ollama_cli;
#[cfg(feature = "ollama-types")]
pub use cloud_terrastodon_ollama_types as ollama_types;
#[cfg(feature = "pathing")]
pub use cloud_terrastodon_pathing as pathing;
#[cfg(feature = "relative-location")]
pub use cloud_terrastodon_relative_location as relative_location;
#[cfg(feature = "rest")]
pub use cloud_terrastodon_rest as rest;
#[cfg(feature = "shell")]
pub use cloud_terrastodon_shell as shell;
#[cfg(feature = "source")]
pub use cloud_terrastodon_source as source;
#[cfg(feature = "source-cli")]
pub use cloud_terrastodon_source_cli as source_cli;
#[cfg(feature = "source-types")]
pub use cloud_terrastodon_source_types as source_types;
#[cfg(feature = "ui-egui")]
pub use cloud_terrastodon_ui_egui as ui_egui;
#[cfg(feature = "ui-ratatui")]
pub use cloud_terrastodon_ui_ratatui as ui_ratatui;
#[cfg(feature = "ui-shell")]
pub use cloud_terrastodon_ui_shell as ui_shell;
#[cfg(feature = "user-input")]
pub use cloud_terrastodon_user_input as user_input;
#[cfg(feature = "zombies")]
pub use cloud_terrastodon_zombies as zombies;
