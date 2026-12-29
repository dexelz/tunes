use super::{Context, Error};
use poise::serenity_prelude as serenity;
use time::OffsetDateTime;

const MAX_PURGE: usize = 100;
const MAX_BULK_DELETE_AGE_SECONDS: i64 = 14 * 24 * 60 * 60;

enum MessageFilter<'a> {
    All,
    User(serenity::UserId),
    Bots,
    Humans,
    Links,
    Images,
    Embeds,
    Contains(&'a str),
    StartsWith(&'a str),
    EndsWith(&'a str),
    Webhooks,
    Voice,
}

fn matches(message: &serenity::Message, filter: &MessageFilter<'_>) -> bool {
    match filter {
        MessageFilter::All => true,
        MessageFilter::User(user_id) => message.author.id == *user_id,
        MessageFilter::Bots => message.author.bot,
        MessageFilter::Humans => !message.author.bot,
        MessageFilter::Links => {
            let content = message.content.to_ascii_lowercase();
            content.contains("http://") || content.contains("https://")
        }
        MessageFilter::Images => {
            message.attachments.iter().any(|attachment| {
                attachment
                    .content_type
                    .as_deref()
                    .is_some_and(|kind| kind.starts_with("image/"))
            }) || message.embeds.iter().any(|embed| embed.image.is_some())
        }
        MessageFilter::Embeds => !message.embeds.is_empty(),
        MessageFilter::Contains(needle) => message
            .content
            .to_lowercase()
            .contains(&needle.to_lowercase()),
        MessageFilter::StartsWith(needle) => message
            .content
            .to_lowercase()
            .starts_with(&needle.to_lowercase()),
        MessageFilter::EndsWith(needle) => message
            .content
            .to_lowercase()
            .ends_with(&needle.to_lowercase()),
        MessageFilter::Webhooks => message.webhook_id.is_some(),
        MessageFilter::Voice => message.attachments.iter().any(|attachment| {
            attachment
                .content_type
                .as_deref()
                .is_some_and(|kind| kind.starts_with("audio/"))
        }),
    }
}

async fn purge(ctx: Context<'_>, count: u64, filter: MessageFilter<'_>) -> Result<(), Error> {
    if !(1..=MAX_PURGE as u64).contains(&count) {
        crate::commands::send_embed(ctx, format!("Choose a count from 1 to {MAX_PURGE}.")).await?;
        return Ok(());
    }
    if ctx.guild_id().is_none() {
        crate::commands::send_embed(ctx, "Use this command in a server.").await?;
        return Ok(());
    }

    let messages = ctx
        .channel_id()
        .messages(
            ctx.http(),
            serenity::GetMessages::new().limit(MAX_PURGE as u8),
        )
        .await?;
    let invocation_id = match ctx {
        poise::Context::Prefix(prefix_ctx) => Some(prefix_ctx.msg.id),
        poise::Context::Application(_) => None,
    };
    let cutoff = OffsetDateTime::now_utc().unix_timestamp() - MAX_BULK_DELETE_AGE_SECONDS;
    let ids: Vec<_> = messages
        .iter()
        .filter(|message| Some(message.id) != invocation_id)
        .filter(|message| message.timestamp.unix_timestamp() >= cutoff)
        .filter(|message| matches(message, &filter))
        .take(count as usize)
        .map(|message| message.id)
        .collect();

    if ids.is_empty() {
        crate::commands::send_embed(
            ctx,
            "No matching messages from the last 14 days were found.",
        )
        .await?;
        return Ok(());
    }

    let deleted = ids.len();
    ctx.channel_id().delete_messages(ctx.http(), ids).await?;
    crate::commands::send_clean_result(ctx, format!("Deleted **{deleted}** message(s).")).await?;
    Ok(())
}

#[poise::command(
    prefix_command,
    rename = "purge",
    subcommands(
        "messages",
        "bots",
        "humans",
        "links",
        "images",
        "embeds",
        "contains",
        "startswith",
        "endswith",
        "webhooks",
        "voice"
    ),
    subcommand_required,
    category = "Moderation",
    required_permissions = "MANAGE_MESSAGES",
    required_bot_permissions = "MANAGE_MESSAGES"
)]
pub async fn purge_root(_ctx: Context<'_>) -> Result<(), Error> {
    Ok(())
}

/// Delete recent messages without choosing a filter, with Bleed-style shortcuts.
#[poise::command(
    prefix_command,
    rename = "clear",
    aliases("clean", "prune", "c"),
    category = "Moderation",
    required_permissions = "MANAGE_MESSAGES",
    required_bot_permissions = "MANAGE_MESSAGES"
)]
pub async fn clear_messages(
    ctx: Context<'_>,
    #[description = "How many recent messages to delete (1-100)"] count: u64,
) -> Result<(), Error> {
    purge(ctx, count, MessageFilter::All).await
}

/// Delete recent bot messages from this channel.
#[poise::command(
    prefix_command,
    aliases("bc"),
    category = "Moderation",
    required_permissions = "MANAGE_MESSAGES",
    required_bot_permissions = "MANAGE_MESSAGES"
)]
pub async fn botclear(
    ctx: Context<'_>,
    #[description = "Maximum bot messages to delete (1-100)"] count: u64,
) -> Result<(), Error> {
    purge(ctx, count, MessageFilter::Bots).await
}

/// Delete a member's recent messages from this channel.
#[poise::command(
    prefix_command,
    aliases("puser"),
    category = "Moderation",
    required_permissions = "MANAGE_MESSAGES",
    required_bot_permissions = "MANAGE_MESSAGES"
)]
pub async fn purgeuser(
    ctx: Context<'_>,
    #[description = "Member whose messages to delete"] user: serenity::User,
    #[description = "Maximum matching messages to delete (1-100)"] count: u64,
) -> Result<(), Error> {
    purge(ctx, count, MessageFilter::User(user.id)).await
}

#[poise::command(
    prefix_command,
    category = "Moderation",
    required_permissions = "MANAGE_MESSAGES",
    required_bot_permissions = "MANAGE_MESSAGES"
)]
async fn messages(
    ctx: Context<'_>,
    #[description = "How many recent messages to delete (1-100)"] count: u64,
    #[description = "Only delete this member's messages"] user: Option<serenity::User>,
) -> Result<(), Error> {
    match user {
        Some(user) => purge(ctx, count, MessageFilter::User(user.id)).await,
        None => purge(ctx, count, MessageFilter::All).await,
    }
}

macro_rules! simple_purge_command {
    ($name:ident, $filter:expr) => {
        #[poise::command(
            prefix_command,
            category = "Moderation",
            required_permissions = "MANAGE_MESSAGES",
            required_bot_permissions = "MANAGE_MESSAGES"
        )]
        async fn $name(
            ctx: Context<'_>,
            #[description = "Maximum matching messages to delete (1-100)"] count: u64,
        ) -> Result<(), Error> {
            purge(ctx, count, $filter).await
        }
    };
}

simple_purge_command!(bots, MessageFilter::Bots);
simple_purge_command!(humans, MessageFilter::Humans);
simple_purge_command!(links, MessageFilter::Links);
simple_purge_command!(images, MessageFilter::Images);
simple_purge_command!(embeds, MessageFilter::Embeds);
simple_purge_command!(webhooks, MessageFilter::Webhooks);
simple_purge_command!(voice, MessageFilter::Voice);

macro_rules! text_purge_command {
    ($name:ident, $filter:ident, $description:literal) => {
        #[poise::command(
            prefix_command,
            category = "Moderation",
            required_permissions = "MANAGE_MESSAGES",
            required_bot_permissions = "MANAGE_MESSAGES"
        )]
        async fn $name(
            ctx: Context<'_>,
            #[description = "Maximum matching messages to delete (1-100)"] count: u64,
            #[rest]
            #[description = $description]
            text: String,
        ) -> Result<(), Error> {
            purge(ctx, count, MessageFilter::$filter(&text)).await
        }
    };
}

text_purge_command!(contains, Contains, "Text the message must contain");
text_purge_command!(startswith, StartsWith, "Text the message must start with");
text_purge_command!(endswith, EndsWith, "Text the message must end with");
