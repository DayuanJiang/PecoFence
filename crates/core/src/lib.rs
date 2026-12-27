//! Platform-independent core: data model, layout normalization, rule engine, persistence.
//! This crate must never depend on Windows APIs so it can be unit-tested anywhere.

pub mod brand;
pub mod config_store;
pub mod date_group;
pub mod everything;
pub mod file_manager;
pub mod folder_write;
pub mod found_layout;
pub mod geometry;
pub mod hotkey;
pub mod i18n;
pub mod log_file;
pub mod matcher;
pub mod method_schema;
pub mod model;
pub mod note;
pub mod page_csp;
pub mod plugin_retention;
pub mod plugins;
pub mod rename_series;
pub mod rules;
pub mod script_output;
pub mod second_start;
pub mod signin_task;
pub mod smart;
pub mod text_edit;
pub mod type_filter;
pub mod updates;
pub mod usage;
pub mod vdesk;
pub mod web_address;
pub mod web_files;
pub mod zip_update;

pub use config_store::{ConfigSaver, ConfigStore, Lint, LintLevel, LoadOutcome};
pub use date_group::{CivilDate, DateBucket, date_bucket};
pub use model::*;
pub use rules::{Cond, Decision, ItemFacts, Rule, RuleSet, StrOp, Target, TypeCategory};
