use super::{Context, Error};
use poise::serenity_prelude as serenity;
use sqlx::Row;

#[poise::command(
    prefix_command,
    aliases("log", "modlogs"),
    subcommands("logs_setup", "logs_channel", "logs_status", "logs_disable"),
    subcommand_required,
    category = "Configuration"
)]
pub async fn logs(_ctx: Context<'_>) -> Result<(), Error> {
    Ok(())
}

#[poise::command(
    prefix_command,
    rename = "setup",
    required_permissions = "MANAGE_GUILD"
)]
async fn logs_setup(ctx: Context<'_>) -> Result<(), Error> {
    let Some(guild_id) = ctx.guild_id() else {
        crate::commands::send_embed(ctx, "Use this command in a server.").await?;
        return Ok(());
    };
    if let Some(channel_id) = configured_channel(&ctx.data().db, guild_id).await? {
        crate::commands::send_embed(
            ctx,
            format!("Server event logs already go to <#{channel_id}>."),
        )
        .await?;
        return Ok(());
    }
    let channel = guild_id
        .create_channel(
            ctx.http(),
            serenity::CreateChannel::new("tunes-logs").kind(serenity::ChannelType::Text),
        )
        .await?;
    set_channel(&ctx.data().db, guild_id, Some(channel.id)).await?;
    crate::commands::send_embed(ctx, format!(
        "Created <#{}> and enabled server event logs there. Configure moderation case logs separately with `,settings modlog`.",
        channel.id
    ))
    .await?;
    Ok(())
}

#[poise::command(
    prefix_command,
    rename = "channel",
    required_permissions = "MANAGE_GUILD"
)]
async fn logs_channel(
    ctx: Context<'_>,
    #[description = "Log channel; omit to view the current channel"] channel: Option<
        serenity::ChannelId,
    >,
) -> Result<(), Error> {
    let Some(guild_id) = ctx.guild_id() else {
        crate::commands::send_embed(ctx, "Use this command in a server.").await?;
        return Ok(());
    };
    if let Some(channel_id) = channel {
        set_channel(&ctx.data().db, guild_id, Some(channel_id)).await?;
        crate::commands::send_embed(ctx, format!("Server event logs now go to <#{channel_id}>."))
            .await?;
    } else if let Some(channel_id) = configured_channel(&ctx.data().db, guild_id).await? {
        crate::commands::send_embed(ctx, format!("Server event logs go to <#{channel_id}>."))
            .await?;
    } else {
        crate::commands::send_embed(
            ctx,
            "No log channel is configured. Run `,logs setup` or `,logs channel #channel`.",
        )
        .await?;
    }
    Ok(())
}

#[poise::command(
    prefix_command,
    rename = "status",
    required_permissions = "MANAGE_GUILD"
)]
async fn logs_status(ctx: Context<'_>) -> Result<(), Error> {
    let Some(guild_id) = ctx.guild_id() else {
        crate::commands::send_embed(ctx, "Use this command in a server.").await?;
        return Ok(());
    };
    match configured_channel(&ctx.data().db, guild_id).await? {
        Some(channel_id) => crate::commands::send_embed(ctx, format!(
            "Server event logging is enabled in <#{channel_id}>. Logged events include message edits/deletes, channel changes, voice joins/moves/leaves, and bans."
        )).await?,
        None => crate::commands::send_embed(ctx, "Event logging is disabled. Run `,logs setup` to enable it.").await?,
    };
    Ok(())
}

#[poise::command(
    prefix_command,
    rename = "disable",
    required_permissions = "MANAGE_GUILD"
)]
async fn logs_disable(ctx: Context<'_>) -> Result<(), Error> {
    let Some(guild_id) = ctx.guild_id() else {
        crate::commands::send_embed(ctx, "Use this command in a server.").await?;
        return Ok(());
    };
    set_channel(&ctx.data().db, guild_id, None).await?;
    crate::commands::send_embed(ctx, "Server event logging is disabled. The moderation log configured by `,settings modlog` is unaffected.")
        .await?;
    Ok(())
}

async fn configured_channel(
    db: &sqlx::SqlitePool,
    guild_id: serenity::GuildId,
) -> Result<Option<String>, Error> {
    let row = sqlx::query("SELECT channel_id FROM event_log_settings WHERE guild_id = ?")
        .bind(guild_id.to_string())
        .fetch_optional(db)
        .await?;
    Ok(row
        .map(|row| row.try_get::<Option<String>, _>("channel_id"))
        .transpose()?
        .flatten())
}

async fn set_channel(
    db: &sqlx::SqlitePool,
    guild_id: serenity::GuildId,
    channel: Option<serenity::ChannelId>,
) -> Result<(), Error> {
    sqlx::query(
        "INSERT INTO event_log_settings (guild_id, channel_id)
         VALUES (?, ?)
         ON CONFLICT(guild_id) DO UPDATE SET
           channel_id = excluded.channel_id,
           updated_at = CURRENT_TIMESTAMP",
    )
    .bind(guild_id.to_string())
    .bind(channel.map(|channel| channel.to_string()))
    .execute(db)
    .await?;
    Ok(())
}

pub async fn event(
    db: &sqlx::SqlitePool,
    http: &serenity::Http,
    guild_id: serenity::GuildId,
    source_channel: Option<serenity::ChannelId>,
    message: String,
) {
    let result: Result<(), Error> = async {
        let Some(channel_id) = configured_channel(db, guild_id)
            .await?
            .and_then(|id| id.parse::<u64>().ok().map(serenity::ChannelId::new))
        else {
            return Ok(());
        };
        if source_channel == Some(channel_id) {
            return Ok(());
        }
        let message = message
            .replace('@', "@\u{200B}")
            .chars()
            .take(1_850)
            .collect::<String>();
        let embed = crate::commands::themed_embed("Server event", message);
        if let Err(error) = channel_id
            .send_message(http, serenity::CreateMessage::new().embed(embed))
            .await
        {
            tracing::warn!(guild_id = %guild_id, channel_id = %channel_id, %error, "Could not send server event log");
        }
        Ok(())
    }
    .await;
    if let Err(error) = result {
        tracing::warn!(guild_id = %guild_id, %error, "Could not load server event log configuration");
    }
}
