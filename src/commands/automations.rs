use super::{Context, Error};
use poise::serenity_prelude as serenity;
use sqlx::Row;

fn embed(title: impl Into<String>, description: impl Into<String>) -> serenity::CreateEmbed {
    crate::commands::themed_embed(title, description)
}

async fn send(ctx: Context<'_>, message: serenity::CreateEmbed) -> Result<(), Error> {
    ctx.send(
        poise::CreateReply::default()
            .embed(message)
            .allowed_mentions(crate::commands::no_mentions())
            .ephemeral(true),
    )
    .await?;
    Ok(())
}

fn require_guild(ctx: &Context<'_>) -> Result<serenity::GuildId, Error> {
    ctx.guild_id()
        .ok_or_else(|| Box::new(std::io::Error::other("Use this command in a server")) as Error)
}

fn member_features_note(ctx: &Context<'_>) -> Option<&'static str> {
    (!ctx.data().member_features).then_some(
        "Set `ENABLE_MEMBER_FEATURES=true` in `.env` and enable **Server Members Intent** in the Discord Developer Portal, then restart Tunes.",
    )
}

fn automation_id(input: &str, marker: &str) -> Option<u64> {
    input
        .trim()
        .trim_start_matches(marker)
        .trim_end_matches('>')
        .parse()
        .ok()
}

fn parse_user_id(input: &str) -> Option<serenity::UserId> {
    let id = input
        .trim()
        .trim_start_matches("<@!")
        .trim_start_matches("<@")
        .trim_end_matches('>')
        .parse::<u64>()
        .ok()?;
    Some(serenity::UserId::new(id))
}

/// Delete a selected member's messages in the current channel.
#[poise::command(
    prefix_command,
    category = "Moderation",
    required_permissions = "MANAGE_MESSAGES",
    required_bot_permissions = "MANAGE_MESSAGES"
)]
pub async fn autodelete(
    ctx: Context<'_>,
    #[rest]
    #[description = "User mention or ID to enable; `off [user]` disables one or all rules in this channel; omit to list"]
    setting: Option<String>,
) -> Result<(), Error> {
    let guild_id = require_guild(&ctx)?;
    let channel_id = ctx.channel_id();
    let configured_by = ctx.author().id;
    let Some(setting) = setting.filter(|text| !text.trim().is_empty()) else {
        let rows = sqlx::query(
            "SELECT user_id FROM autodelete_rules
             WHERE guild_id = ? AND channel_id = ? ORDER BY created_at, user_id LIMIT 25",
        )
        .bind(guild_id.to_string())
        .bind(channel_id.to_string())
        .fetch_all(&ctx.data().db)
        .await?;
        let users = rows
            .iter()
            .filter_map(|row| row.try_get::<String, _>("user_id").ok())
            .filter_map(|id| id.parse::<u64>().ok())
            .map(|id| format!("<@{id}>"))
            .collect::<Vec<_>>();
        let description = if users.is_empty() {
            "No auto-delete rules are set for this channel. Use `,autodelete @user` to add one."
                .to_owned()
        } else {
            format!(
                "Messages from these members are deleted in this channel:\n{}\n\nUse `,autodelete off @user` to remove one, or `,autodelete off` to clear all.",
                users.join(", ")
            )
        };
        send(ctx, embed("Auto-delete rules", description)).await?;
        return Ok(());
    };

    let mut parts = setting.split_whitespace();
    let first = parts.next().unwrap_or_default();
    if first.eq_ignore_ascii_case("off") || first.eq_ignore_ascii_case("disable") {
        let target = parts.next();
        if parts.next().is_some() {
            send(
                ctx,
                embed(
                    "Auto-delete",
                    "Use `,autodelete off [@user]` to remove one rule or all rules in this channel.",
                ),
            )
            .await?;
            return Ok(());
        }
        if let Some(target) = target {
            let Some(user_id) = parse_user_id(target) else {
                send(
                    ctx,
                    embed(
                        "Auto-delete",
                        "Mention a user or provide their numeric user ID.",
                    ),
                )
                .await?;
                return Ok(());
            };
            let result = sqlx::query(
                "DELETE FROM autodelete_rules WHERE guild_id = ? AND channel_id = ? AND user_id = ?",
            )
            .bind(guild_id.to_string())
            .bind(channel_id.to_string())
            .bind(user_id.to_string())
            .execute(&ctx.data().db)
            .await?;
            let description = if result.rows_affected() == 0 {
                format!("No auto-delete rule for <@{user_id}> was set in this channel.")
            } else {
                crate::commands::delete_invocation(ctx).await;
                format!("Messages from <@{user_id}> will no longer be deleted in this channel.")
            };
            send(ctx, embed("Auto-delete disabled", description)).await?;
        } else {
            sqlx::query("DELETE FROM autodelete_rules WHERE guild_id = ? AND channel_id = ?")
                .bind(guild_id.to_string())
                .bind(channel_id.to_string())
                .execute(&ctx.data().db)
                .await?;
            crate::commands::delete_invocation(ctx).await;
            send(
                ctx,
                embed(
                    "Auto-delete disabled",
                    "All auto-delete rules have been removed from this channel.",
                ),
            )
            .await?;
        }
        return Ok(());
    }

    if parts.next().is_some() {
        send(
            ctx,
            embed(
                "Auto-delete",
                "Use `,autodelete @user` to enable it for one member in this channel.",
            ),
        )
        .await?;
        return Ok(());
    }
    let Some(user_id) = parse_user_id(first) else {
        send(
            ctx,
            embed(
                "Auto-delete",
                "Mention a user or provide their numeric user ID. Use `,autodelete off` to disable the rules in this channel.",
            ),
        )
        .await?;
        return Ok(());
    };
    sqlx::query(
        "INSERT OR IGNORE INTO autodelete_rules (guild_id, channel_id, user_id, configured_by)
         VALUES (?, ?, ?, ?)",
    )
    .bind(guild_id.to_string())
    .bind(channel_id.to_string())
    .bind(user_id.to_string())
    .bind(configured_by.to_string())
    .execute(&ctx.data().db)
    .await?;
    crate::commands::delete_invocation(ctx).await;
    send(
        ctx,
        embed(
            "Auto-delete enabled",
            format!("Messages from <@{user_id}> will be deleted in <#{channel_id}>."),
        ),
    )
    .await?;
    Ok(())
}

/// Turn Discord invite cleanup on or off for this server.
#[poise::command(
    prefix_command,
    aliases("antilinks"),
    category = "Configuration",
    required_permissions = "MANAGE_GUILD"
)]
pub async fn antiinvite(
    ctx: Context<'_>,
    #[description = "Use on or off"] setting: String,
) -> Result<(), Error> {
    let enabled = match setting.trim().to_ascii_lowercase().as_str() {
        "on" | "enable" | "true" => true,
        "off" | "disable" | "false" => false,
        _ => {
            send(ctx, embed("Anti-invite", "Choose `on` or `off`.")).await?;
            return Ok(());
        }
    };
    let guild_id = require_guild(&ctx)?;
    sqlx::query(
        "INSERT INTO guild_automations (guild_id, anti_invite) VALUES (?, ?)
         ON CONFLICT(guild_id) DO UPDATE SET anti_invite = excluded.anti_invite, updated_at = CURRENT_TIMESTAMP",
    )
    .bind(guild_id.to_string())
    .bind(i64::from(enabled))
    .execute(&ctx.data().db)
    .await?;
    let status = if enabled {
        "Discord invite links will be deleted from member messages."
    } else {
        "Discord invite link cleanup is off."
    };
    send(ctx, embed("Anti-invite updated", status)).await
}

/// Set or clear the role Tunes gives to new members.
#[poise::command(
    prefix_command,
    aliases("ar"),
    category = "Configuration",
    required_permissions = "MANAGE_GUILD",
    required_bot_permissions = "MANAGE_ROLES"
)]
pub async fn autorole(
    ctx: Context<'_>,
    #[description = "Role mention or ID, or `off`"] setting: String,
) -> Result<(), Error> {
    let guild_id = require_guild(&ctx)?;
    let setting = setting.trim();
    if setting.eq_ignore_ascii_case("off") || setting.eq_ignore_ascii_case("disable") {
        sqlx::query(
            "INSERT INTO guild_automations (guild_id, autorole_id) VALUES (?, NULL)
             ON CONFLICT(guild_id) DO UPDATE SET autorole_id = NULL, updated_at = CURRENT_TIMESTAMP",
        )
        .bind(guild_id.to_string())
        .execute(&ctx.data().db)
        .await?;
        send(
            ctx,
            embed(
                "Autorole disabled",
                "New members will not be assigned an automatic role.",
            ),
        )
        .await?;
        return Ok(());
    }
    let Some(role_id) = automation_id(setting, "<@&") else {
        send(
            ctx,
            embed(
                "Autorole",
                "Give me a role mention or role ID, or use `,autorole off`.",
            ),
        )
        .await?;
        return Ok(());
    };
    let role_id = serenity::RoleId::new(role_id);
    let guild = ctx.http().get_guild(guild_id).await?;
    let Some(role) = guild.roles.get(&role_id) else {
        send(
            ctx,
            embed("Autorole", "That role does not belong to this server."),
        )
        .await?;
        return Ok(());
    };
    sqlx::query(
        "INSERT INTO guild_automations (guild_id, autorole_id) VALUES (?, ?)
         ON CONFLICT(guild_id) DO UPDATE SET autorole_id = excluded.autorole_id, updated_at = CURRENT_TIMESTAMP",
    )
    .bind(guild_id.to_string())
    .bind(role_id.to_string())
    .execute(&ctx.data().db)
    .await?;
    let mut message = embed(
        "Autorole updated",
        format!("New members will receive <@&{role_id}>. Put Tunes' role above it in Server Settings → Roles."),
    );
    if let Some(icon) = role.icon_url() {
        message = message.thumbnail(icon);
    }
    if let Some(note) = member_features_note(&ctx) {
        message = message.field("One more setup step", note, false);
    }
    send(ctx, message).await
}

/// Configure a channel and message for member welcomes.
#[poise::command(
    prefix_command,
    aliases("welc", "wlc"),
    category = "Configuration",
    required_permissions = "MANAGE_GUILD"
)]
pub async fn welcome(
    ctx: Context<'_>,
    #[rest]
    #[description = "`#channel message`, `off`, or leave blank to view"]
    setting: Option<String>,
) -> Result<(), Error> {
    let guild_id = require_guild(&ctx)?;
    let Some(setting) = setting.filter(|setting| !setting.trim().is_empty()) else {
        let row = sqlx::query(
            "SELECT welcome_channel_id, welcome_message FROM guild_automations WHERE guild_id = ?",
        )
        .bind(guild_id.to_string())
        .fetch_optional(&ctx.data().db)
        .await?;
        let description = match row {
            Some(row) => {
                let channel = row.try_get::<Option<String>, _>("welcome_channel_id")?;
                let message = row.try_get::<Option<String>, _>("welcome_message")?;
                match (channel, message) {
                    (Some(channel), Some(message)) => format!(
                        "Welcome posts go to <#{channel}>. Message: `{}`",
                        message.chars().take(180).collect::<String>()
                    ),
                    _ => "Welcome messages are disabled. Set them with `,welcome #channel Welcome {user} to {server}!`.".to_owned(),
                }
            }
            None => "Welcome messages are disabled. Set them with `,welcome #channel Welcome {user} to {server}!`.".to_owned(),
        };
        let mut message = embed("Welcome messages", description);
        if let Some(note) = member_features_note(&ctx) {
            message = message.field("Member events setup", note, false);
        }
        send(ctx, message).await?;
        return Ok(());
    };
    if setting.trim().eq_ignore_ascii_case("off") {
        sqlx::query(
            "INSERT INTO guild_automations (guild_id, welcome_channel_id, welcome_message) VALUES (?, NULL, NULL)
             ON CONFLICT(guild_id) DO UPDATE SET welcome_channel_id = NULL, welcome_message = NULL, updated_at = CURRENT_TIMESTAMP",
        )
        .bind(guild_id.to_string())
        .execute(&ctx.data().db)
        .await?;
        send(
            ctx,
            embed(
                "Welcome messages disabled",
                "New members will not receive a welcome post.",
            ),
        )
        .await?;
        return Ok(());
    }
    let Some((channel_token, message_text)) = setting.trim().split_once(char::is_whitespace) else {
        send(
            ctx,
            embed(
                "Welcome setup",
                "Use `,welcome #channel Welcome {user} to {server}!` or `,welcome off`.",
            ),
        )
        .await?;
        return Ok(());
    };
    let Some(channel_id) = automation_id(channel_token, "<#") else {
        send(
            ctx,
            embed(
                "Welcome setup",
                "Use a channel mention or numeric channel ID.",
            ),
        )
        .await?;
        return Ok(());
    };
    let message_text = message_text.trim();
    if message_text.is_empty() || message_text.chars().count() > 1000 {
        send(
            ctx,
            embed(
                "Welcome setup",
                "The welcome text must contain 1 to 1,000 characters.",
            ),
        )
        .await?;
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO guild_automations (guild_id, welcome_channel_id, welcome_message) VALUES (?, ?, ?)
         ON CONFLICT(guild_id) DO UPDATE SET welcome_channel_id = excluded.welcome_channel_id,
           welcome_message = excluded.welcome_message, updated_at = CURRENT_TIMESTAMP",
    )
    .bind(guild_id.to_string())
    .bind(channel_id.to_string())
    .bind(message_text)
    .execute(&ctx.data().db)
    .await?;
    let mut message = embed(
        "Welcome message saved",
        format!("New members will be welcomed in <#{channel_id}>. Placeholders: `{{user}}`, `{{username}}`, `{{server}}`."),
    );
    if let Some(note) = member_features_note(&ctx) {
        message = message.field("Member events setup", note, false);
    }
    send(ctx, message).await
}

/// Configure a direct message sent to new members.
#[poise::command(
    prefix_command,
    aliases("jdm", "welcomedm"),
    category = "Configuration",
    required_permissions = "MANAGE_GUILD"
)]
pub async fn joindm(
    ctx: Context<'_>,
    #[rest]
    #[description = "Message text, `off`, or leave blank to view"]
    setting: Option<String>,
) -> Result<(), Error> {
    let guild_id = require_guild(&ctx)?;
    let Some(setting) = setting.filter(|setting| !setting.trim().is_empty()) else {
        let text = sqlx::query_scalar::<_, String>(
            "SELECT join_dm FROM guild_automations WHERE guild_id = ?",
        )
        .bind(guild_id.to_string())
        .fetch_optional(&ctx.data().db)
        .await?
        .unwrap_or_else(|| {
            "Join DMs are disabled. Set text with `,joindm Welcome to {server}, {username}!`."
                .to_owned()
        });
        let mut message = embed("Join DM", text);
        if let Some(note) = member_features_note(&ctx) {
            message = message.field("Member events setup", note, false);
        }
        send(ctx, message).await?;
        return Ok(());
    };
    if setting.trim().eq_ignore_ascii_case("off") {
        sqlx::query(
            "INSERT INTO guild_automations (guild_id, join_dm) VALUES (?, NULL)
             ON CONFLICT(guild_id) DO UPDATE SET join_dm = NULL, updated_at = CURRENT_TIMESTAMP",
        )
        .bind(guild_id.to_string())
        .execute(&ctx.data().db)
        .await?;
        send(
            ctx,
            embed(
                "Join DM disabled",
                "New members will not receive a direct message.",
            ),
        )
        .await?;
        return Ok(());
    }
    let setting = setting.trim();
    if setting.chars().count() > 1000 {
        send(
            ctx,
            embed("Join DM", "The message must be 1,000 characters or fewer."),
        )
        .await?;
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO guild_automations (guild_id, join_dm) VALUES (?, ?)
         ON CONFLICT(guild_id) DO UPDATE SET join_dm = excluded.join_dm, updated_at = CURRENT_TIMESTAMP",
    )
    .bind(guild_id.to_string())
    .bind(setting)
    .execute(&ctx.data().db)
    .await?;
    let mut message = embed(
        "Join DM saved",
        "New members will receive this message. Placeholders: `{user}`, `{username}`, `{server}`.",
    );
    if let Some(note) = member_features_note(&ctx) {
        message = message.field("Member events setup", note, false);
    }
    send(ctx, message).await
}
