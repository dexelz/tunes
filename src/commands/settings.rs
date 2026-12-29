use super::{Context, Error};
use poise::serenity_prelude as serenity;
use sqlx::Row;

#[poise::command(
    slash_command,
    prefix_command,
    subcommands("modlog"),
    subcommand_required,
    category = "Configuration",
    default_member_permissions = "MANAGE_GUILD",
    required_permissions = "MANAGE_GUILD"
)]
pub async fn settings(_ctx: Context<'_>) -> Result<(), Error> {
    Ok(())
}

/// Set or view the channel where Tunes posts moderation cases.
#[poise::command(
    slash_command,
    prefix_command,
    category = "Configuration",
    default_member_permissions = "MANAGE_GUILD",
    required_permissions = "MANAGE_GUILD"
)]
pub async fn modlog(
    ctx: Context<'_>,
    #[description = "Channel for moderation case logs"] channel: Option<serenity::ChannelId>,
) -> Result<(), Error> {
    let guild_id = ctx
        .guild_id()
        .ok_or_else(|| std::io::Error::other("This command must be used in a server"))?;

    if let Some(channel_id) = channel {
        sqlx::query(
            "INSERT INTO guild_settings (guild_id, mod_log_channel_id)
             VALUES (?, ?)
             ON CONFLICT(guild_id) DO UPDATE SET
                 mod_log_channel_id = excluded.mod_log_channel_id,
                 updated_at = CURRENT_TIMESTAMP",
        )
        .bind(guild_id.to_string())
        .bind(channel_id.to_string())
        .execute(&ctx.data().db)
        .await?;
        crate::commands::send_embed(
            ctx,
            format!("Moderation log channel set to <#{channel_id}>."),
        )
        .await?;
        return Ok(());
    }

    let row = sqlx::query("SELECT mod_log_channel_id FROM guild_settings WHERE guild_id = ?")
        .bind(guild_id.to_string())
        .fetch_optional(&ctx.data().db)
        .await?;
    let channel_id = row
        .map(|row| row.try_get::<Option<String>, _>("mod_log_channel_id"))
        .transpose()?
        .flatten();
    match channel_id {
        Some(channel_id) => {
            crate::commands::send_embed(
                ctx,
                format!("Moderation logs are sent to <#{channel_id}>."),
            )
            .await?
        }
        None => {
            crate::commands::send_embed(ctx, "No moderation log channel is configured.").await?
        }
    };
    Ok(())
}
