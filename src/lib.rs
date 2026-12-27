mod commands;
mod operations;

use dekopon_provider_sdk::provider::{Assets, Capability, Proposal, Provider, Stdout, Usage};
use dekopon_provider_sdk::{EffectKind, RiskLevel};

pub(crate) const MAX_TEXT_BYTES: usize = 128 * 1024;
pub(crate) const MAX_ENVELOPE_BYTES: usize = 1_000_000;

pub struct AssetProvider;
pub struct List;
pub struct Remove;
pub struct Send;
pub struct Cat;
pub struct Stat;
pub struct Attach;

impl Provider for AssetProvider {
    const ID: &'static str = "asset";
    const COMMAND_WORDS: &'static [&'static str] = &["asset"];
    const DESCRIPTION: &'static str =
        "Manage conversation assets through broker-owned handles; attach is not send";
    type Args = commands::Args;
    type Capabilities = (List, Remove, Send, Cat, Stat, Attach);

    fn propose(args: Self::Args, stdin_piped: bool) -> Result<Proposal<Self>, Usage> {
        commands::propose(args, stdin_piped)
    }
}

macro_rules! capability {
    ($name:ident, $suffix:literal, $description:literal, $effect:expr, $risk:expr, $input:ty, $method:ident) => {
        impl Capability for $name {
            type Provider = AssetProvider;
            const NAME: &'static str = $suffix;
            const DESCRIPTION: &'static str = $description;
            const EFFECT: EffectKind = $effect;
            const RISK: RiskLevel = $risk;
            type Input = $input;
            type Needs = Assets;
            type Error = operations::AssetFailure;
            fn run(
                input: Self::Input,
                assets: Assets,
                out: &mut Stdout,
            ) -> Result<(), Self::Error> {
                operations::$method(&operations::Host(assets), input, out)
            }
        }
    };
}
capability!(
    List,
    "ls",
    "asset ls lists every file in this chat, newest first, with its number, name, type and size. Filter with asset ls | grep -i pdf. Pass the number to other commands as chat-asset:N. Outside a gateway, asset ls prints nothing.",
    EffectKind::ReadOnly,
    RiskLevel::Low,
    operations::Empty,
    list
);
capability!(
    Remove,
    "rm",
    "Remove an unsent asset (requires asset.remove)",
    EffectKind::LocalWrite,
    RiskLevel::Low,
    operations::Source,
    remove
);
capability!(
    Send,
    "send",
    "Queue a file for this reply (requires asset.send). To request a file name, use asset send chat-asset:7 --name days.txt. A repeat reports already_sent and keeps the first name.",
    EffectKind::ExternalWrite,
    RiskLevel::Medium,
    operations::SendInput,
    send
);
capability!(
    Cat,
    "cat",
    "Stream UTF-8 text or SVG source raw to stdout; binary refused; metadata from asset.stat",
    EffectKind::ReadOnly,
    RiskLevel::Low,
    operations::Source,
    cat
);
capability!(
    Stat,
    "stat",
    "Print one referenced asset's metadata as JSON, not its bytes",
    EffectKind::ReadOnly,
    RiskLevel::Low,
    operations::Source,
    stat
);
capability!(
    Attach,
    "attach",
    "Attach stdin text without sending it (requires asset.attach)",
    EffectKind::LocalWrite,
    RiskLevel::Low,
    operations::Attachment,
    attach
);

#[allow(unsafe_code)]
mod export {
    dekopon_provider_sdk::export!(super::AssetProvider);
}

#[cfg(test)]
mod tests;
