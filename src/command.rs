use clap::Parser;
use color_eyre::{eyre::eyre, Result};
use himalaya::envelope::command::list::EnvelopeListCommand;

/// Parse a REPL command line into a structured command
pub enum ReplCommand {
    Help,
    Select { folder: Option<String> },
    Unselect,
    List(EnvelopeListCommand),
    Read { id: Option<usize> },
    Write,
    Reply { id: Option<usize>, all: bool },
    Forward { id: Option<usize> },
    Copy { id: Option<usize>, target: Option<String> },
    Move { id: Option<usize>, target: Option<String> },
    Delete { id: Option<usize> },
}

impl ReplCommand {
    pub fn parse(input: &str) -> Result<Self> {
        let parts: Vec<&str> = input.trim().split_whitespace().collect();

        if parts.is_empty() {
            return Err(eyre!("empty command"));
        }

        let cmd = parts[0];
        let args = &parts[1..];

        match cmd {
            "help" | "h" => Ok(Self::Help),
            "select" => {
                let folder = args.first().map(|s| s.to_string());
                Ok(Self::Select { folder })
            }
            "unselect" => Ok(Self::Unselect),
            "list" | "ls" => {
                // Try parsing with clap first (supports --page, --help, etc.)
                let mut argv = vec!["list"];
                argv.extend(args.iter());

                match EnvelopeListCommand::try_parse_from(argv) {
                    Ok(cmd) => Ok(Self::List(cmd)),
                    Err(e) => {
                        // If it's a help request or error, print and return error
                        if e.kind() == clap::error::ErrorKind::DisplayHelp
                            || e.kind() == clap::error::ErrorKind::DisplayVersion {
                            print!("{}", e);
                            return Err(eyre!(""));
                        }

                        // Try REPL shorthand: "list 2" means page 2
                        if args.len() == 1 {
                            if let Ok(page) = args[0].parse::<usize>() {
                                return EnvelopeListCommand::try_parse_from(["list", "--page", &page.to_string()])
                                    .map(Self::List)
                                    .map_err(|e| eyre!("{}", e));
                            }
                        }

                        Err(eyre!("{}", e))
                    }
                }
            }
            "read" => {
                let id = if let Some(id_str) = args.first() {
                    Some(id_str.parse().map_err(|_| eyre!("invalid message id"))?)
                } else {
                    None
                };
                Ok(Self::Read { id })
            }
            "write" => Ok(Self::Write),
            "reply" => {
                let id = if let Some(id_str) = args.first() {
                    Some(id_str.parse().map_err(|_| eyre!("invalid message id"))?)
                } else {
                    None
                };
                let all = args.iter().any(|s| *s == "--all" || *s == "-a");
                Ok(Self::Reply { id, all })
            }
            "forward" => {
                let id = if let Some(id_str) = args.first() {
                    Some(id_str.parse().map_err(|_| eyre!("invalid message id"))?)
                } else {
                    None
                };
                Ok(Self::Forward { id })
            }
            "copy" => {
                let id = if let Some(id_str) = args.first() {
                    Some(id_str.parse().map_err(|_| eyre!("invalid message id"))?)
                } else {
                    None
                };
                let target = args.get(1).map(|s| s.to_string());
                Ok(Self::Copy { id, target })
            }
            "move" | "mv" => {
                let id = if let Some(id_str) = args.first() {
                    Some(id_str.parse().map_err(|_| eyre!("invalid message id"))?)
                } else {
                    None
                };
                let target = args.get(1).map(|s| s.to_string());
                Ok(Self::Move { id, target })
            }
            "delete" | "rm" => {
                let id = if let Some(id_str) = args.first() {
                    Some(id_str.parse().map_err(|_| eyre!("invalid message id"))?)
                } else {
                    None
                };
                Ok(Self::Delete { id })
            }
            _ => Err(eyre!("{cmd}: command not found")),
        }
    }
}
