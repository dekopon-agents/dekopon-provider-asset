use crate::{AssetProvider, Attach, Cat, List, Remove, Send, Stat, operations};
use clap::{Parser, Subcommand};
use dekopon_provider_sdk::provider::{Proposal, Usage};

const FILE_LIST_HELP: &str = "Finding files:
  asset ls lists every file in this chat, newest first.
  Each row shows the file's number, name, type and size.
  Pipe the list to grep to find PDFs.
    asset ls | grep -i pdf
  Pass the number to other commands as chat-asset:N.
    asset stat chat-asset:7";

#[derive(Parser)]
#[command(
    name = "asset",
    version,
    about = "Manage conversation assets; attaching does not send",
    after_help = FILE_LIST_HELP
)]
pub struct Args {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// List files in this chat.
    #[command(after_help = FILE_LIST_HELP)]
    Ls,
    /// Remove an unsent asset.
    Rm {
        /// Reference as its own unquoted word, for example chat-asset:7.
        #[arg(value_name = "chat-asset:N")]
        reference: String,
    },
    /// Queue an asset for this reply, optionally with --name.
    #[command(after_help = "Example:
  asset send chat-asset:7 --name days.txt

Sending the same file again reports already_sent and keeps the first name.")]
    Send {
        /// Reference as its own unquoted word, for example chat-asset:7.
        #[arg(value_name = "chat-asset:N")]
        reference: String,
        /// Request a file name for delivery. Quote names containing spaces.
        #[arg(long, value_name = "FILE")]
        name: Option<String>,
    },
    /// Stream an asset's UTF-8 text, or SVG source as text, to stdout.
    #[command(after_help = "Examples:
  asset cat chat-asset:7 | grep -n 'needle'
  asset cat chat-asset:7 | sed -n '39990,40010p'
  asset cat chat-asset:7 | tail -n 50")]
    Cat {
        /// Reference as its own unquoted word, for example chat-asset:7.
        #[arg(value_name = "chat-asset:N")]
        reference: String,
    },
    /// Print one asset's metadata.
    Stat {
        /// Reference as its own unquoted word, for example chat-asset:7.
        #[arg(value_name = "chat-asset:N")]
        reference: String,
    },
    /// Attach piped text without sending it.
    Attach {
        #[arg(long = "type")]
        content_type: String,
    },
}

pub fn propose(args: Args, stdin_piped: bool) -> Result<Proposal<AssetProvider>, Usage> {
    match args.command {
        Command::Ls => Ok(Proposal::to::<List>(operations::Empty {})),
        Command::Rm { reference } => Ok(Proposal::to::<Remove>(source(reference)?)),
        Command::Send { reference, name } => {
            let operations::Source { source } = source(reference)?;
            Ok(Proposal::to::<Send>(operations::SendInput { source, name }))
        }
        Command::Cat { reference } => Ok(Proposal::to::<Cat>(source(reference)?)),
        Command::Stat { reference } => Ok(Proposal::to::<Stat>(source(reference)?)),
        Command::Attach { content_type } => {
            operations::validate_type(&content_type).map_err(|e| Usage::new(e.to_string()))?;
            if !stdin_piped {
                return Err(Usage::new("asset attach requires piped UTF-8 text"));
            }
            Ok(Proposal::to::<Attach>(operations::Attachment {
                content_type,
                stdin_piped,
            }))
        }
    }
}

fn source(source: String) -> Result<operations::Source, Usage> {
    operations::validate_reference(&source).map_err(|_| {
        Usage::new(
            "expected chat-asset:N as an unquoted word, with N a canonical unsigned 64-bit decimal number",
        )
    })?;
    Ok(operations::Source { source })
}
