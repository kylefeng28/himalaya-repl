pub mod account;
pub mod cli;
pub mod command;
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
    folder::INBOX,
    folder::list::ListFolders,
    message::{
        copy::CopyMessages, delete::DeleteMessages, get::GetMessages, r#move::MoveMessages,
        Message,
    },
    search_query::SearchEmailsQuery,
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
    command::ReplCommand,
    config::{KeybindsStyle, TomlConfig},
};

static COMMANDS: [&str; 13] = [
    "help", "select", "unselect", "list", "ls", "read", "write", "reply", "forward", "copy", "move", "mv",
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

    let mut selected_folder: Option<String> = Some(INBOX.to_string());

    loop {
        let prompt = match selected_folder.as_ref() {
            Some(selected_folder) => DefaultPrompt::new(
                DefaultPromptSegment::Basic(String::from("himalaya-repl")),
                DefaultPromptSegment::Basic(format!("[{selected_folder}]")),
            ),
            None => DefaultPrompt::new(
                DefaultPromptSegment::Basic(String::from("himalaya-repl")),
                DefaultPromptSegment::Empty,
            ),
        };

        macro_rules! require_selected_folder {
            ($folder_name:ident) => {
                let Some($folder_name) = selected_folder.as_deref() else {
                    eprintln!("Please select a folder first");
                    continue;
                };
            }
        }

        match mode.read_line(&prompt)? {
            Signal::Success(input) => {
                let cmd = match ReplCommand::parse(&input) {
                    Ok(cmd) => cmd,
                    Err(err) => {
                        eprintln!("{err}");
                        continue;
                    }
                };

                match cmd {
                    ReplCommand::Help => {
                        println!("Available commands: {}", COMMANDS.join(", "));
                    }
                    ReplCommand::Select { folder } => {
                        let f = match folder {
                            Some(f) => f,
                            None => {
                                let folders = backend.list_folders().await?.into_iter().map(|f| f.name);
                                prompt::item("Select a folder:", folders, None)?
                            }
                        };
                        selected_folder = Some(f);
                    }
                    ReplCommand::Unselect => {
                        selected_folder = None;
                    }
                    ReplCommand::List(list_cmd) => {
                        require_selected_folder!(folder_name);

                        let page = list_cmd.page.saturating_sub(1);
                        let page_size = list_cmd.page_size.unwrap_or(10);
                        let query = list_cmd.query
                            .map(|query| query.join(" ").parse::<SearchEmailsQuery>());
                        let query = match query {
                            None => None,
                            Some(Ok(query)) => Some(query),
                            Some(Err(err)) => {
                                eprintln!("Query parse error: {err}");
                                continue;
                            }
                        };

                        let opts = ListEnvelopesOptions {
                            page: page,
                            page_size: page_size,
                            query: query,
                            ..Default::default()
                        };
                        let envelopes = backend.list_envelopes(folder_name, opts).await?;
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
                    ReplCommand::Read { id } => {
                        require_selected_folder!(folder_name);
                        let id = match id {
                            Some(id) => id,
                            None => prompt::usize("Select an envelope identifier:", None)?,
                        };

                        let emails = backend.get_messages(folder_name, &[id]).await?;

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
                    ReplCommand::Write => {
                        let tpl = Message::new_tpl_builder(account_cfg.clone())
                            .build()
                            .await?;

                        editor::edit_tpl_with_editor(account_cfg.clone(), &backend, tpl).await?;
                    }
                    ReplCommand::Reply { id, all } => {
                        require_selected_folder!(folder_name);

                        let id = match id {
                            Some(id) => id,
                            None => prompt::usize("Select an envelope identifier:", None)?,
                        };

                        let reply_all = all || prompt::bool("Reply to all recipients?", false)?;

                        let tpl = backend
                            .get_messages(folder_name, &[id])
                            .await?
                            .first()
                            .ok_or(eyre!("cannot find message {id}"))?
                            .to_reply_tpl_builder(account_cfg.clone())
                            .with_reply_all(reply_all)
                            .build()
                            .await?;

                        editor::edit_tpl_with_editor(account_cfg.clone(), &backend, tpl).await?;
                    }
                    ReplCommand::Forward { id } => {
                        require_selected_folder!(folder_name);

                        let id = match id {
                            Some(id) => id,
                            None => prompt::usize("Select an envelope identifier:", None)?,
                        };

                        let tpl = backend
                            .get_messages(folder_name, &[id])
                            .await?
                            .first()
                            .ok_or(eyre!("cannot find message"))?
                            .to_forward_tpl_builder(account_cfg.clone())
                            .build()
                            .await?;

                        editor::edit_tpl_with_editor(account_cfg.clone(), &backend, tpl).await?;
                    }
                    ReplCommand::Copy { id, target } => {
                        require_selected_folder!(source);

                        let id = match id {
                            Some(id) => id,
                            None => prompt::usize("Select an envelope identifier:", None)?,
                        };

                        let target = match target {
                            Some(t) => t,
                            None => {
                                let folders = backend.list_folders().await?.into_iter().filter_map(|f| {
                                    if f.name == source {
                                        None
                                    } else {
                                        Some(f.name)
                                    }
                                });
                                prompt::item("Select a target folder:", folders, None)?
                            }
                        };

                        backend
                            .copy_messages(source, &target, &[id])
                            .await?;
                    }
                    ReplCommand::Move { id, target } => {
                        require_selected_folder!(source);

                        let id = match id {
                            Some(id) => id,
                            None => prompt::usize("Select an envelope identifier:", None)?,
                        };

                        let target = match target {
                            Some(t) => t,
                            None => {
                                let folders = backend.list_folders().await?.into_iter().filter_map(|f| {
                                    if f.name == source {
                                        None
                                    } else {
                                        Some(f.name)
                                    }
                                });
                                prompt::item("Select a target folder:", folders, None)?
                            }
                        };

                        backend
                            .move_messages(source, &target, &[id])
                            .await?;
                    }
                    ReplCommand::Delete { id } => {
                        require_selected_folder!(folder_name);

                        let id = match id {
                            Some(id) => id,
                            None => prompt::usize("Select an envelope identifier:", None)?,
                        };

                        backend.delete_messages(folder_name, &[id]).await?;
                    }
                }
            }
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
