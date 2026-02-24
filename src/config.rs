// Using HimalayaTomlConfig as the type for TomlConfig
// Unfortunately, this doesn't let us use a custom repl config (for keybindings)
// unless we 1) add ReplConfig to HimalayaTomlConfig or 2) duplicate all the fields here and re-implement the necessary traits here
use pimalaya_tui::himalaya::config::HimalayaTomlConfig;

use serde::{Deserialize, Serialize};

pub type TomlConfig = HimalayaTomlConfig;

/*
use std::{collections::HashMap, path::PathBuf};

use color_eyre;
use async_trait::async_trait;
use email::{account::config::AccountConfig, config::Config};
use pimalaya_tui::{
    terminal::config::{TomlConfig as _},
    himalaya::config::{AccountsConfig, HimalayaTomlConfig},
    himalaya::wizard,
    Result,
};
use serde::{Deserialize, Serialize};

use crate::account::config::TomlAccountConfig;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TomlConfig {
    #[serde(flatten)]
    pub inner: HimalayaTomlConfig;
    pub repl: Option<ReplConfig>,
}

impl TomlConfig {
    pub fn repl_keybinds(&self) -> Option<&KeybindsStyle> {
        self.repl.as_ref().and_then(|c| c.keybinds())
    }

    pub async fn from_paths_or_default(paths: &[PathBuf]) -> Result<Self> {
        let inner = HimalayaTomlConfig::from_paths_or_default(paths).await;
        Ok(TomlConfig {
            inner: inner?,
            repl: Default::default(),
        })
    }
}

impl From<TomlConfig> for Config {
    fn from(config: TomlConfig) -> Self {
        Self::from(config.inner)
    }
}

#[async_trait]
impl pimalaya_tui::terminal::config::TomlConfig for TomlConfig {
    type TomlAccountConfig = TomlAccountConfig;

    fn project_name() -> &'static str {
        HimalayaTomlConfig::project_name()
    }

    fn get_default_account_config(&self) -> Option<(String, Self::TomlAccountConfig)> {
        self.inner.get_default_account_config()
    }

    fn get_account_config(&self, name: &str) -> Option<(String, Self::TomlAccountConfig)> {
        self.inner.get_account_config(name)
    }

    async fn from_wizard(_path: &std::path::Path) -> color_eyre::Result<Self> {
        Err(color_eyre::eyre::eyre!("Wizard feature is not implemented"))
    }
}
*/

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum KeybindsStyle {
    #[default]
    Emacs,
    #[serde(alias = "vim")]
    Vi,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct ReplConfig {
    pub keybinds: Option<KeybindsStyle>,
}

impl ReplConfig {
    pub fn keybinds(&self) -> Option<&KeybindsStyle> {
        self.keybinds.as_ref()
    }
}
