use super::{Context, Error};
use poise::serenity_prelude as serenity;
use sqlx::Row;
use time::OffsetDateTime;

const MAX_REMINDER_SECONDS: i64 = 30 * 24 * 60 * 60;

fn parse_duration(input: &str) -> Option<i64> {
    let input = input.trim().to_ascii_lowercase();
    let split = input.find(|ch: char| !ch.is_ascii_digit())?;
    let (digits, suffix) = input.split_at(split);
    let amount = digits.parse::<i64>().ok()?;
    if amount <= 0 {
        return None;
    }
    let multiplier = match suffix {
        "s" | "sec" | "secs" => 1,
        "m" | "min" | "mins" => 60,
        "h" | "hr" | "hrs" => 60 * 60,
        "d" | "day" | "days" => 24 * 60 * 60,
        _ => return None,
    };
    amount.checked_mul(multiplier)
}

#[poise::command(
    prefix_command,
    aliases("remind", "rm"),
    subcommands("reminder_set", "reminder_list", "reminder_remove"),
    subcommand_required,
    category = "Utility"
)]
pub async fn reminder(_ctx: Context<'_>) -> Result<(), Error> {
    Ok(())
}

#[poise::command(prefix_command, rename = "set", category = "Utility")]
async fn reminder_set(
    ctx: Context<'_>,
    #[description = "Delay like 30s, 10m, 2h or 1d"] delay: String,
    #[rest]
    #[description = "What to remind you about"]
    reminder: String,
) -> Result<(), Error> {
    let Some(seconds) = parse_duration(&delay) else {
        crate::commands::send_embed(ctx, "Use a duration like `30s`, `10m`, `2h`, or `1d`.")
            .await?;
        return Ok(());
    };
    if !(10..=MAX_REMINDER_SECONDS).contains(&seconds) {
        crate::commands::send_embed(
            ctx,
            "Reminders must be at least 10 seconds away and no more than 30 days away.",
        )
        .await?;
        return Ok(());
    }
    let reminder = reminder.trim();
    if reminder.is_empty() || reminder.chars().count() > 500 {
        crate::commands::send_embed(ctx, "Reminder text must contain 1 to 500 characters.").await?;
        return Ok(());
    }
    let Some(guild_id) = ctx.guild_id() else {
        crate::commands::send_embed(
            ctx,
            "Set reminders in a server channel so Tunes knows where to reply.",
        )
        .await?;
        return Ok(());
    };
    let due_at = OffsetDateTime::now_utc().unix_timestamp() + seconds;
    let result = sqlx::query(
        "INSERT INTO reminders (guild_id, user_id, channel_id, reminder_text, due_at)
         VALUES (?, ?, ?, ?, ?)",
    )
    .bind(guild_id.to_string())
    .bind(ctx.author().id.to_string())
    .bind(ctx.channel_id().to_string())
    .bind(reminder)
    .bind(due_at)
    .execute(&ctx.data().db)
    .await?;
    let id = result.last_insert_rowid();
    crate::commands::send_embed(ctx, format!("Reminder `#{id}` set for <t:{due_at}:R>.")).await?;
    Ok(())
}

#[poise::command(prefix_command, rename = "list", category = "Utility")]
async fn reminder_list(ctx: Context<'_>) -> Result<(), Error> {
    let Some(guild_id) = ctx.guild_id() else {
        crate::commands::send_embed(ctx, "Use this command in a server.").await?;
        return Ok(());
    };
    let rows = sqlx::query(
        "SELECT id, reminder_text, due_at FROM reminders
         WHERE guild_id = ? AND user_id = ? ORDER BY due_at LIMIT 15",
    )
    .bind(guild_id.to_string())
    .bind(ctx.author().id.to_string())
    .fetch_all(&ctx.data().db)
    .await?;
    if rows.is_empty() {
        crate::commands::send_embed(ctx, "You have no upcoming reminders.").await?;
        return Ok(());
    }
    let mut lines = vec!["**Your reminders**".to_owned()];
    for row in rows {
        let id: i64 = row.try_get("id")?;
        let text: String = row.try_get("reminder_text")?;
        let due_at: i64 = row.try_get("due_at")?;
        lines.push(format!(
            "`#{id}` · <t:{due_at}:R> · {}",
            text.replace('@', "@\u{200B}")
                .chars()
                .take(120)
                .collect::<String>()
        ));
    }
    crate::commands::send_embed(ctx, lines.join("\n")).await?;
    Ok(())
}

#[poise::command(prefix_command, rename = "remove", category = "Utility")]
async fn reminder_remove(
    ctx: Context<'_>,
    #[description = "Reminder number from ,reminder list"] id: i64,
) -> Result<(), Error> {
    let Some(guild_id) = ctx.guild_id() else {
        crate::commands::send_embed(ctx, "Use this command in a server.").await?;
        return Ok(());
    };
    let removed =
        sqlx::query("DELETE FROM reminders WHERE id = ? AND guild_id = ? AND user_id = ?")
            .bind(id)
            .bind(guild_id.to_string())
            .bind(ctx.author().id.to_string())
            .execute(&ctx.data().db)
            .await?
            .rows_affected();
    if removed == 0 {
        crate::commands::send_embed(ctx, "That reminder was not found.").await?;
    } else {
        crate::commands::send_embed(ctx, format!("Removed reminder `#{id}`.")).await?;
    }
    Ok(())
}

pub async fn run_scheduler(db: sqlx::SqlitePool, http: std::sync::Arc<serenity::Http>) {
    let mut interval = tokio::time::interval(std::time::Duration::from_secs(5));
    loop {
        interval.tick().await;
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let rows = match sqlx::query(
            "SELECT id, user_id, channel_id, reminder_text, attempts
             FROM reminders WHERE due_at <= ? ORDER BY due_at LIMIT 25",
        )
        .bind(now)
        .fetch_all(&db)
        .await
        {
            Ok(rows) => rows,
            Err(error) => {
                tracing::error!(%error, "Could not load due reminders");
                continue;
            }
        };

        for row in rows {
            let id: i64 = match row.try_get("id") {
                Ok(id) => id,
                Err(error) => {
                    tracing::warn!(%error, "Skipping malformed reminder row");
                    continue;
                }
            };
            let user_id: String = match row.try_get("user_id") {
                Ok(value) => value,
                Err(error) => {
                    tracing::warn!(reminder_id = id, %error, "Malformed reminder user ID");
                    continue;
                }
            };
            let channel_id: String = match row.try_get("channel_id") {
                Ok(value) => value,
                Err(error) => {
                    tracing::warn!(reminder_id = id, %error, "Malformed reminder channel ID");
                    continue;
                }
            };
            let text: String = match row.try_get("reminder_text") {
                Ok(value) => value,
                Err(error) => {
                    tracing::warn!(reminder_id = id, %error, "Malformed reminder text");
                    continue;
                }
            };
            let attempts: i64 = row.try_get("attempts").unwrap_or(0);
            let sent = match (user_id.parse::<u64>(), channel_id.parse::<u64>()) {
                (Ok(user_id), Ok(channel_id)) => {
                    let user_id = serenity::UserId::new(user_id);
                    serenity::ChannelId::new(channel_id)
                        .send_message(
                            &http,
                            serenity::CreateMessage::new()
                                .embed(crate::commands::themed_embed(
                                    "Reminder",
                                    format!("<@{user_id}> {}", text.replace('@', "@\u{200B}")),
                                ))
                                .allowed_mentions(
                                    serenity::CreateAllowedMentions::new().users([user_id]),
                                ),
                        )
                        .await
                        .is_ok()
                }
                _ => false,
            };
            if sent || attempts >= 2 {
                if let Err(error) = sqlx::query("DELETE FROM reminders WHERE id = ?")
                    .bind(id)
                    .execute(&db)
                    .await
                {
                    tracing::error!(reminder_id = id, %error, "Could not remove delivered reminder");
                }
            } else if let Err(error) =
                sqlx::query("UPDATE reminders SET attempts = attempts + 1 WHERE id = ?")
                    .bind(id)
                    .execute(&db)
                    .await
            {
                tracing::error!(reminder_id = id, %error, "Could not retry reminder");
            }
        }
    }
}
