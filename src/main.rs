pub mod account;
pub mod cli;
pub mod config;
pub mod editor;

use std::{
    ops::{Deref, DerefMut},
    sync::Arc,
};

use clap::Parser;
use cli::Cli;
use color_eyre::{eyre::eyre, Result};
use email::{
    config::Config,
    backend::feature::BackendFeatureSource,
    envelope::{
        list::{ListEnvelopes, ListEnvelopesOptions},
    },
    folder::list::ListFolders,
    message::{
        copy::CopyMessages, delete::DeleteMessages, get::GetMessages, r#move::MoveMessages,
        Message,
    },
};
use pimalaya_tui::{
    himalaya::{backend::BackendBuilder, config::EnvelopesTable},
    terminal::{
        config::{TomlConfig as _},
        prompt,
        cli::tracing,
    }
};
use reedline::{
    default_emacs_keybindings, default_vi_insert_keybindings, default_vi_normal_keybindings,
    ColumnarMenu, DefaultCompleter, DefaultPrompt, DefaultPromptSegment, Emacs, KeyCode,
    KeyModifiers, MenuBuilder, Reedline, ReedlineEvent, ReedlineMenu, Signal, Vi,
};

use crate::{
    config::{KeybindsStyle, TomlConfig},
};

static COMMANDS: [&str; 11] = [
    "help", "select", "unselect", "list", "read", "write", "reply", "forward", "copy", "move",
    "delete",
];

#[tokio::main]
async fn main() -> Result<()> {
    tracing::install()?;

    let cli = Cli::parse();

    let toml_cfg = TomlConfig::from_paths_or_default(&cli.config_paths).await?;

    // let keybinds = toml_cfg.repl_keybinds().cloned().unwrap_or_default();
    let keybinds = KeybindsStyle::default();

    let (toml_account_cfg, account_cfg) = toml_cfg
        .clone()
        .into_account_configs(cli.account.as_deref(), |c: &Config, name| {
            c.account(name).ok()
        })?;

    let toml_account_cfg = Arc::new(toml_account_cfg);
    let account_cfg = Arc::new(account_cfg);

    println!("Welcome to Himalaya REPL!");
    println!("Starting up backends…");

    let backend = BackendBuilder::new(
        toml_account_cfg.clone(),
        account_cfg.clone(),
        |builder| {
            builder
                .without_features()
                .with_list_folders(BackendFeatureSource::Context)
        },
    )
    .without_sending_backend()
    .build()
    .await?;


    println!();

    let mut mode = UnselectedMode::new(keybinds);

    let mut folder = Option::<String>::None;

    loop {
        let prompt = match folder.as_ref() {
            Some(folder) => DefaultPrompt::new(
                DefaultPromptSegment::Basic(String::from("himalaya-repl")),
                DefaultPromptSegment::Basic(format!("[{folder}]")),
            ),
            None => DefaultPrompt::new(
                DefaultPromptSegment::Basic(String::from("himalaya-repl")),
                DefaultPromptSegment::Empty,
            ),
        };

        match mode.read_line(&prompt)? {
            Signal::Success(cmd) => match cmd.trim() {
                "help" | "h" => {
                    println!("Available commands: {}", COMMANDS.join(", "));
                }
                "select" => {
                    let folders = backend.list_folders().await?.into_iter().map(|f| f.name);
                    let f = prompt::item("Select a folder:", folders, None)?;
                    folder = Some(f);
                }
                "unselect" => {
                    folder = None;
                }
                "list" => {
                    let Some(folder) = folder.as_deref() else {
                        eprintln!("Please select a folder first");
                        continue;
                    };

                    let opts = ListEnvelopesOptions {
                        page_size: 10,
                        ..Default::default()
                    };
                    let envelopes = backend.list_envelopes(folder, opts).await?;
                    let table = EnvelopesTable::from(envelopes)
                        .with_some_preset(toml_account_cfg.envelope_list_table_preset())
                        .with_some_unseen_char(toml_account_cfg.envelope_list_table_unseen_char())
                        .with_some_replied_char(toml_account_cfg.envelope_list_table_replied_char())
                        .with_some_flagged_char(toml_account_cfg.envelope_list_table_flagged_char())
                        .with_some_attachment_char(
                            toml_account_cfg.envelope_list_table_attachment_char(),
                        )
                        .with_some_id_color(toml_account_cfg.envelope_list_table_id_color())
                        .with_some_flags_color(toml_account_cfg.envelope_list_table_flags_color())
                        .with_some_subject_color(
                            toml_account_cfg.envelope_list_table_subject_color(),
                        )
                        .with_some_sender_color(toml_account_cfg.envelope_list_table_sender_color())
                        .with_some_date_color(toml_account_cfg.envelope_list_table_date_color());

                    println!("{table}");
                }
                "read" => {
                    let Some(folder) = folder.as_deref() else {
                        eprintln!("Please select a folder first");
                        continue;
                    };

                    let id = prompt::usize("Select an envelope identifier:", None)?;

                    let emails = backend.get_messages(folder, &[id]).await?;

                    let mut glue = "";
                    let mut bodies = String::default();

                    for email in emails.to_vec() {
                        bodies.push_str(glue);

                        let tpl = email.to_read_tpl(&account_cfg, |tpl| tpl).await?;
                        bodies.push_str(&tpl);

                        glue = "\n\n";
                    }

                    println!("{bodies}");
                }
                "write" => {
                    let tpl = Message::new_tpl_builder(account_cfg.clone())
                        .build()
                        .await?;

                    editor::edit_tpl_with_editor(account_cfg.clone(), &backend, tpl).await?;
                }
                "reply" => {
                    let Some(folder) = folder.as_deref() else {
                        eprintln!("Please select a folder first");
                        continue;
                    };

                    let id = prompt::usize("Select an envelope identifier:", None)?;
                    let reply_all = prompt::bool("Reply to all recipients?", false)?;

                    let tpl = backend
                        .get_messages(folder, &[id])
                        .await?
                        .first()
                        .ok_or(eyre!("cannot find message {id}"))?
                        .to_reply_tpl_builder(account_cfg.clone())
                        .with_reply_all(reply_all)
                        .build()
                        .await?;

                    editor::edit_tpl_with_editor(account_cfg.clone(), &backend, tpl).await?;
                }
                "forward" => {
                    let Some(folder) = folder.as_deref() else {
                        eprintln!("Please select a folder first");
                        continue;
                    };

                    let id = prompt::usize("Select an envelope identifier:", None)?;

                    let tpl = backend
                        .get_messages(folder, &[id])
                        .await?
                        .first()
                        .ok_or(eyre!("cannot find message"))?
                        .to_forward_tpl_builder(account_cfg.clone())
                        .build()
                        .await?;

                    editor::edit_tpl_with_editor(account_cfg.clone(), &backend, tpl).await?;
                }
                "copy" => {
                    let Some(source) = folder.as_deref() else {
                        eprintln!("Please select a folder first");
                        continue;
                    };

                    let folders = backend.list_folders().await?.into_iter().filter_map(|f| {
                        if f.name == source {
                            None
                        } else {
                            Some(f.name)
                        }
                    });

                    let id = prompt::usize("Select an envelope identifier:", None)?;
                    let target = prompt::item("Select a target folder:", folders, None)?;

                    backend
                        .copy_messages(source, &target, &[id])
                        .await?;
                }
                "move" => {
                    let Some(source) = folder.as_deref() else {
                        eprintln!("Please select a folder first");
                        continue;
                    };

                    let folders = backend.list_folders().await?.into_iter().filter_map(|f| {
                        if f.name == source {
                            None
                        } else {
                            Some(f.name)
                        }
                    });

                    let id = prompt::usize("Select an envelope identifier:", None)?;
                    let target = prompt::item("Select a target folder:", folders, None)?;

                    backend
                        .move_messages(source, &target, &[id])
                        .await?;
                }
                "delete" => {
                    let Some(folder) = folder.as_deref() else {
                        eprintln!("Please select a folder first");
                        continue;
                    };

                    let id = prompt::usize("Select an envelope identifier:", None)?;

                    backend.delete_messages(folder, &[id]).await?;
                }
                cmd => {
                    eprintln!("{cmd}: command not found");
                }
            },
            Signal::CtrlD | Signal::CtrlC => {
                println!("Bye!");
                break;
            }
        }
    }

    Ok(())
}

struct UnselectedMode(Reedline);

impl UnselectedMode {
    pub fn new(keybinds: KeybindsStyle) -> impl DerefMut<Target = Reedline> {
        let completer = Box::new(DefaultCompleter::new_with_wordlen(
            COMMANDS.iter().map(ToString::to_string).collect(),
            0,
        ));

        let completion = Box::new(ColumnarMenu::default().with_name("completion"));

        let reedline = Reedline::create()
            .with_completer(completer)
            .with_menu(ReedlineMenu::EngineCompleter(completion));

        let reedline = match keybinds {
            KeybindsStyle::Emacs => {
                let mut keybinds = default_emacs_keybindings();

                keybinds.add_binding(
                    KeyModifiers::NONE,
                    KeyCode::Tab,
                    ReedlineEvent::UntilFound(vec![
                        ReedlineEvent::Menu("completion".to_string()),
                        ReedlineEvent::MenuNext,
                    ]),
                );

                reedline.with_edit_mode(Box::new(Emacs::new(keybinds)))
            }
            KeybindsStyle::Vi => {
                let mut keybinds = default_vi_insert_keybindings();

                keybinds.add_binding(
                    KeyModifiers::NONE,
                    KeyCode::Tab,
                    ReedlineEvent::UntilFound(vec![
                        ReedlineEvent::Menu("completion".to_string()),
                        ReedlineEvent::MenuNext,
                    ]),
                );

                reedline
                    .with_edit_mode(Box::new(Vi::new(keybinds, default_vi_normal_keybindings())))
            }
        };

        Self(reedline)
    }
}

impl Deref for UnselectedMode {
    type Target = Reedline;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for UnselectedMode {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
