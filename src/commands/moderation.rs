use super::{Context, Error};
use poise::serenity_prelude as serenity;
use sqlx::Row;
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

fn safe_text(text: &str) -> String {
    text.replace('@', "@\u{200B}")
}

fn require_guild(ctx: &Context<'_>) -> Result<serenity::GuildId, Error> {
    ctx.guild_id().ok_or_else(|| {
        Box::new(std::io::Error::other(
            "This command must be used in a server",
        )) as Error
    })
}

async fn record_case(
    ctx: &Context<'_>,
    target: serenity::UserId,
    action: &str,
    reason: &str,
) -> Result<i64, Error> {
    let guild_id = require_guild(ctx)?;
    let result = sqlx::query(
        "INSERT INTO moderation_cases (guild_id, target_id, moderator_id, action, reason)
         VALUES (?, ?, ?, ?, ?)",
    )
    .bind(guild_id.to_string())
    .bind(target.to_string())
    .bind(ctx.author().id.to_string())
    .bind(action)
    .bind(reason)
    .execute(&ctx.data().db)
    .await?;

    let case_id = result.last_insert_rowid();
    if let Err(error) = post_modlog(ctx, guild_id, case_id, target, action, reason).await {
        tracing::warn!(case_id, %error, "Could not send a moderation case to the configured log channel");
    }
    Ok(case_id)
}

async fn post_modlog(
    ctx: &Context<'_>,
    guild_id: serenity::GuildId,
    case_id: i64,
    target: serenity::UserId,
    action: &str,
    reason: &str,
) -> Result<(), Error> {
    let row = sqlx::query("SELECT mod_log_channel_id FROM guild_settings WHERE guild_id = ?")
        .bind(guild_id.to_string())
        .fetch_optional(&ctx.data().db)
        .await?;
    let Some(row) = row else {
        return Ok(());
    };
    let Some(channel_id) = row.try_get::<Option<String>, _>("mod_log_channel_id")? else {
        return Ok(());
    };
    let channel_id = channel_id.parse::<u64>()?;
    serenity::ChannelId::new(channel_id)
        .send_message(
            ctx.http(),
            serenity::builder::CreateMessage::new()
                .embed(
                    crate::commands::themed_embed(
                        format!("Case #{case_id} · {action}"),
                        "A moderation action was recorded.",
                    )
                    .field("Member", format!("<@{target}> (`{target}`)"), true)
                    .field("Moderator", format!("<@{}>", ctx.author().id), true)
                    .field("Reason", safe_text(reason), false),
                )
                .allowed_mentions(crate::commands::no_mentions()),
        )
        .await?;
    Ok(())
}

#[poise::command(
    slash_command,
    prefix_command,
    category = "Moderation",
    default_member_permissions = "BAN_MEMBERS",
    required_permissions = "BAN_MEMBERS",
    required_bot_permissions = "BAN_MEMBERS"
)]
pub async fn ban(
    ctx: Context<'_>,
    #[description = "Member to ban"] user: serenity::User,
    #[rest]
    #[description = "Reason recorded in the audit log"]
    reason: Option<String>,
) -> Result<(), Error> {
    let Some(guild_id) = ctx.guild_id() else {
        crate::commands::send_embed(ctx, "Use this command in a server.").await?;
        return Ok(());
    };
    if user.id == ctx.author().id {
        crate::commands::send_embed(ctx, "You cannot ban yourself.").await?;
        return Ok(());
    }

    let reason = reason.unwrap_or_else(|| "Banned by a moderator using Tunes".to_owned());
    guild_id
        .ban_with_reason(ctx.http(), user.id, 0, &reason)
        .await?;
    let case_id = record_case(&ctx, user.id, "ban", &reason).await?;
    crate::commands::send_clean_result(ctx, format!("Banned **{}**. Case #{case_id}.", user.name))
        .await?;
    Ok(())
}

#[poise::command(
    slash_command,
    prefix_command,
    category = "Moderation",
    default_member_permissions = "KICK_MEMBERS",
    required_permissions = "KICK_MEMBERS",
    required_bot_permissions = "KICK_MEMBERS"
)]
pub async fn kick(
    ctx: Context<'_>,
    #[description = "Member to remove"] user: serenity::User,
    #[rest]
    #[description = "Reason recorded in the audit log"]
    reason: Option<String>,
) -> Result<(), Error> {
    let Some(guild_id) = ctx.guild_id() else {
        crate::commands::send_embed(ctx, "Use this command in a server.").await?;
        return Ok(());
    };
    if user.id == ctx.author().id {
        crate::commands::send_embed(ctx, "You cannot kick yourself.").await?;
        return Ok(());
    }

    let reason = reason.unwrap_or_else(|| "Kicked by a moderator using Tunes".to_owned());
    guild_id
        .kick_with_reason(ctx.http(), user.id, &reason)
        .await?;
    let case_id = record_case(&ctx, user.id, "kick", &reason).await?;
    crate::commands::send_clean_result(ctx, format!("Kicked **{}**. Case #{case_id}.", user.name))
        .await?;
    Ok(())
}

#[poise::command(
    slash_command,
    prefix_command,
    category = "Moderation",
    default_member_permissions = "BAN_MEMBERS",
    required_permissions = "BAN_MEMBERS",
    required_bot_permissions = "BAN_MEMBERS"
)]
pub async fn unban(
    ctx: Context<'_>,
    #[description = "Discord user ID to unban"] user_id: String,
    #[rest]
    #[description = "Reason recorded in the audit log"]
    reason: Option<String>,
) -> Result<(), Error> {
    let guild_id = require_guild(&ctx)?;
    let user_id = match user_id.trim().parse::<u64>() {
        Ok(id) => serenity::UserId::new(id),
        Err(_) => {
            crate::commands::send_embed(ctx, "Enter a valid Discord user ID.").await?;
            return Ok(());
        }
    };
    let reason = reason.unwrap_or_else(|| "Unbanned by a moderator using Tunes".to_owned());
    ctx.http()
        .remove_ban(guild_id, user_id, Some(&reason))
        .await?;
    let case_id = record_case(&ctx, user_id, "unban", &reason).await?;
    crate::commands::send_clean_result(ctx, format!("Unbanned <@{user_id}>. Case #{case_id}."))
        .await?;
    Ok(())
}

/// Ban a user by ID even if they are not currently in the server.
#[poise::command(
    prefix_command,
    aliases("hban"),
    category = "Moderation",
    required_permissions = "BAN_MEMBERS",
    required_bot_permissions = "BAN_MEMBERS"
)]
pub async fn hackban(
    ctx: Context<'_>,
    #[description = "Discord user ID"] user_id: String,
    #[rest]
    #[description = "Reason recorded in the audit log"]
    reason: Option<String>,
) -> Result<(), Error> {
    let guild_id = require_guild(&ctx)?;
    let raw_id = user_id
        .trim()
        .trim_start_matches("<@!")
        .trim_start_matches("<@")
        .trim_end_matches('>');
    let target = match raw_id.parse::<u64>() {
        Ok(id) => serenity::UserId::new(id),
        Err(_) => {
            crate::commands::send_embed(ctx, "Enter a valid Discord user ID.").await?;
            return Ok(());
        }
    };
    if target == ctx.author().id {
        crate::commands::send_embed(ctx, "You cannot ban yourself.").await?;
        return Ok(());
    }
    let reason = reason.unwrap_or_else(|| "Banned by ID using Tunes".to_owned());
    guild_id
        .ban_with_reason(ctx.http(), target, 0, &reason)
        .await?;
    let case_id = record_case(&ctx, target, "hackban", &reason).await?;
    crate::commands::send_clean_result(ctx, format!("Banned user `{target}`. Case #{case_id}."))
        .await?;
    Ok(())
}

#[poise::command(
    slash_command,
    prefix_command,
    category = "Moderation",
    default_member_permissions = "MODERATE_MEMBERS",
    required_permissions = "MODERATE_MEMBERS"
)]
pub async fn warn(
    ctx: Context<'_>,
    #[description = "Member to warn"] user: serenity::User,
    #[rest]
    #[description = "Reason for the warning"]
    reason: String,
) -> Result<(), Error> {
    if user.id == ctx.author().id {
        crate::commands::send_embed(ctx, "You cannot warn yourself.").await?;
        return Ok(());
    }
    let case_id = record_case(&ctx, user.id, "warn", &reason).await?;
    crate::commands::send_clean_result(ctx, format!("Warned **{}**. Case #{case_id}.", user.name))
        .await?;
    Ok(())
}

#[poise::command(
    slash_command,
    prefix_command,
    aliases("warns"),
    category = "Moderation",
    default_member_permissions = "MODERATE_MEMBERS",
    required_permissions = "MODERATE_MEMBERS"
)]
pub async fn warnings(
    ctx: Context<'_>,
    #[description = "Member whose warnings to view"] user: serenity::User,
) -> Result<(), Error> {
    let guild_id = require_guild(&ctx)?;
    let rows = sqlx::query(
        "SELECT id, reason, created_at FROM moderation_cases
         WHERE guild_id = ? AND target_id = ? AND action = 'warn'
         ORDER BY id DESC LIMIT 10",
    )
    .bind(guild_id.to_string())
    .bind(user.id.to_string())
    .fetch_all(&ctx.data().db)
    .await?;

    if rows.is_empty() {
        crate::commands::send_embed(ctx, format!("**{}** has no recorded warnings.", user.name))
            .await?;
        return Ok(());
    }

    let mut lines = vec![format!("Recent warnings for **{}**:", user.name)];
    for row in rows {
        let id: i64 = row.try_get("id")?;
        let reason: String = row.try_get("reason")?;
        let created_at: String = row.try_get("created_at")?;
        lines.push(format!(
            "`#{id}` · {} · {}",
            created_at,
            safe_text(&reason.chars().take(180).collect::<String>())
        ));
    }
    crate::commands::send_embed(ctx, lines.join("\n")).await?;
    Ok(())
}

#[poise::command(
    slash_command,
    prefix_command,
    aliases("history", "casehistory"),
    category = "Moderation",
    default_member_permissions = "MODERATE_MEMBERS",
    required_permissions = "MODERATE_MEMBERS"
)]
pub async fn cases(
    ctx: Context<'_>,
    #[description = "Member whose cases to view"] user: serenity::User,
) -> Result<(), Error> {
    let guild_id = require_guild(&ctx)?;
    let rows = sqlx::query(
        "SELECT id, action, reason, created_at FROM moderation_cases
         WHERE guild_id = ? AND target_id = ?
         ORDER BY id DESC LIMIT 10",
    )
    .bind(guild_id.to_string())
    .bind(user.id.to_string())
    .fetch_all(&ctx.data().db)
    .await?;

    if rows.is_empty() {
        crate::commands::send_embed(ctx, format!("**{}** has no moderation cases.", user.name))
            .await?;
        return Ok(());
    }

    let mut lines = vec![format!("Recent cases for **{}**:", user.name)];
    for row in rows {
        let id: i64 = row.try_get("id")?;
        let action: String = row.try_get("action")?;
        let reason: String = row.try_get("reason")?;
        let created_at: String = row.try_get("created_at")?;
        lines.push(format!(
            "`#{id}` **{action}** · {} · {}",
            created_at,
            safe_text(&reason.chars().take(140).collect::<String>())
        ));
    }
    crate::commands::send_embed(ctx, lines.join("\n")).await?;
    Ok(())
}

#[poise::command(
    slash_command,
    prefix_command,
    aliases("clearwarn"),
    category = "Moderation",
    default_member_permissions = "MODERATE_MEMBERS",
    required_permissions = "MODERATE_MEMBERS"
)]
pub async fn clearwarnings(
    ctx: Context<'_>,
    #[description = "Member whose warnings to clear"] user: serenity::User,
) -> Result<(), Error> {
    let guild_id = require_guild(&ctx)?;
    let result = sqlx::query(
        "DELETE FROM moderation_cases WHERE guild_id = ? AND target_id = ? AND action = 'warn'",
    )
    .bind(guild_id.to_string())
    .bind(user.id.to_string())
    .execute(&ctx.data().db)
    .await?;
    let removed = result.rows_affected();
    let reason = format!("Cleared {removed} warning(s)");
    let case_id = record_case(&ctx, user.id, "clearwarnings", &reason).await?;
    crate::commands::send_clean_result(
        ctx,
        format!(
            "Cleared {removed} warning(s) for **{}**. Case #{case_id}.",
            user.name
        ),
    )
    .await?;
    Ok(())
}

#[poise::command(
    prefix_command,
    category = "Moderation",
    required_permissions = "MODERATE_MEMBERS"
)]
pub async fn unwarn(
    ctx: Context<'_>,
    #[description = "Member whose warning to remove"] user: serenity::User,
    #[description = "Warning case number shown by ,warnings"] case_id: i64,
) -> Result<(), Error> {
    let guild_id = require_guild(&ctx)?;
    let deleted = sqlx::query(
        "DELETE FROM moderation_cases
         WHERE guild_id = ? AND target_id = ? AND action = 'warn' AND id = ?",
    )
    .bind(guild_id.to_string())
    .bind(user.id.to_string())
    .bind(case_id)
    .execute(&ctx.data().db)
    .await?
    .rows_affected();
    if deleted == 0 {
        crate::commands::send_embed(ctx, "That warning case was not found for this member.")
            .await?;
        return Ok(());
    }
    let recorded = record_case(
        &ctx,
        user.id,
        "unwarn",
        &format!("Removed warning case #{case_id}"),
    )
    .await?;
    crate::commands::send_clean_result(
        ctx,
        format!(
            "Removed warning case #{case_id} from **{}**. Case #{recorded}.",
            user.name
        ),
    )
    .await?;
    Ok(())
}

#[poise::command(
    prefix_command,
    category = "Moderation",
    required_permissions = "BAN_MEMBERS",
    required_bot_permissions = "BAN_MEMBERS"
)]
pub async fn softban(
    ctx: Context<'_>,
    #[description = "Member to softban"] user: serenity::User,
    #[description = "Recent message history to delete (0-7 days)"] delete_days: u8,
    #[rest]
    #[description = "Reason recorded in the audit log"]
    reason: Option<String>,
) -> Result<(), Error> {
    if delete_days > 7 {
        crate::commands::send_embed(ctx, "Softban message deletion must be from 0 to 7 days.")
            .await?;
        return Ok(());
    }
    if user.id == ctx.author().id {
        crate::commands::send_embed(ctx, "You cannot softban yourself.").await?;
        return Ok(());
    }
    let guild_id = require_guild(&ctx)?;
    let reason = reason.unwrap_or_else(|| "Softbanned by a moderator using Tunes".to_owned());
    guild_id
        .ban_with_reason(ctx.http(), user.id, delete_days, &reason)
        .await?;
    ctx.http()
        .remove_ban(guild_id, user.id, Some(&reason))
        .await?;
    let case_id = record_case(&ctx, user.id, "softban", &reason).await?;
    crate::commands::send_clean_result(
        ctx,
        format!("Softbanned **{}**. Case #{case_id}.", user.name),
    )
    .await?;
    Ok(())
}

#[poise::command(
    slash_command,
    prefix_command,
    aliases("mute"),
    category = "Moderation",
    default_member_permissions = "MODERATE_MEMBERS",
    required_permissions = "MODERATE_MEMBERS",
    required_bot_permissions = "MODERATE_MEMBERS"
)]
pub async fn timeout(
    ctx: Context<'_>,
    #[description = "Member to time out"] user: serenity::User,
    #[description = "Timeout length in seconds, up to 28 days"] seconds: u64,
    #[rest]
    #[description = "Reason recorded in the audit log"]
    reason: Option<String>,
) -> Result<(), Error> {
    if !(1..=2_419_200).contains(&seconds) {
        crate::commands::send_embed(ctx, "Timeout length must be between 1 second and 28 days.")
            .await?;
        return Ok(());
    }
    if user.id == ctx.author().id {
        crate::commands::send_embed(ctx, "You cannot time yourself out.").await?;
        return Ok(());
    }
    let guild_id = require_guild(&ctx)?;
    let reason = reason.unwrap_or_else(|| "Timed out by a moderator using Tunes".to_owned());
    let until =
        (OffsetDateTime::now_utc() + time::Duration::seconds(seconds as i64)).format(&Rfc3339)?;
    guild_id
        .edit_member(
            ctx.http(),
            user.id,
            serenity::builder::EditMember::new()
                .disable_communication_until(until)
                .audit_log_reason(&reason),
        )
        .await?;
    let case_id = record_case(&ctx, user.id, "timeout", &reason).await?;
    crate::commands::send_clean_result(
        ctx,
        format!("Timed out **{}**. Case #{case_id}.", user.name),
    )
    .await?;
    Ok(())
}

#[poise::command(
    slash_command,
    prefix_command,
    aliases("unmute"),
    category = "Moderation",
    default_member_permissions = "MODERATE_MEMBERS",
    required_permissions = "MODERATE_MEMBERS",
    required_bot_permissions = "MODERATE_MEMBERS"
)]
pub async fn untimeout(
    ctx: Context<'_>,
    #[description = "Member to un-timeout"] user: serenity::User,
    #[rest]
    #[description = "Reason recorded in the audit log"]
    reason: Option<String>,
) -> Result<(), Error> {
    let guild_id = require_guild(&ctx)?;
    let reason = reason.unwrap_or_else(|| "Timeout removed by a moderator using Tunes".to_owned());
    guild_id
        .edit_member(
            ctx.http(),
            user.id,
            serenity::builder::EditMember::new()
                .enable_communication()
                .audit_log_reason(&reason),
        )
        .await?;
    let case_id = record_case(&ctx, user.id, "untimeout", &reason).await?;
    crate::commands::send_clean_result(
        ctx,
        format!("Removed timeout for **{}**. Case #{case_id}.", user.name),
    )
    .await?;
    Ok(())
}
