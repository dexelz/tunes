use super::{Context, Error};
use poise::serenity_prelude as serenity;
use sqlx::Row;
use time::OffsetDateTime;

#[poise::command(prefix_command, aliases("createpoll"), category = "Utility")]
pub async fn poll(
    ctx: Context<'_>,
    #[description = "Poll length in seconds (15-86400)"] seconds: u64,
    #[rest]
    #[description = "Poll question"]
    question: String,
) -> Result<(), Error> {
    if !(15..=86_400).contains(&seconds) {
        crate::commands::send_embed(ctx, "Poll duration must be from 15 seconds to 24 hours.")
            .await?;
        return Ok(());
    }
    let question = question.trim().replace('@', "@\u{200B}");
    if question.is_empty() || question.chars().count() > 1_700 {
        crate::commands::send_embed(ctx, "Poll questions must contain 1 to 1700 characters.")
            .await?;
        return Ok(());
    }
    let ends_at = OffsetDateTime::now_utc().unix_timestamp() + seconds as i64;
    let channel_id = ctx.channel_id();
    let message = channel_id
        .send_message(
            ctx.http(),
            serenity::CreateMessage::new().embed(
                crate::commands::themed_embed("Poll", question.clone())
                    .field("Vote", "👍 Yes  ·  👎 No", false)
                    .field("Ends", format!("<t:{ends_at}:R>"), true),
            ),
        )
        .await?;
    message
        .react(ctx.http(), serenity::ReactionType::Unicode("👍".to_owned()))
        .await?;
    message
        .react(ctx.http(), serenity::ReactionType::Unicode("👎".to_owned()))
        .await?;
    sqlx::query(
        "INSERT INTO polls (message_id, channel_id, question, ends_at)
         VALUES (?, ?, ?, ?)",
    )
    .bind(message.id.to_string())
    .bind(channel_id.to_string())
    .bind(question)
    .bind(ends_at)
    .execute(&ctx.data().db)
    .await?;

    crate::commands::delete_invocation(ctx).await;

    Ok(())
}

pub async fn run_scheduler(db: sqlx::SqlitePool, http: std::sync::Arc<serenity::Http>) {
    let mut interval = tokio::time::interval(std::time::Duration::from_secs(5));
    loop {
        interval.tick().await;
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let rows = match sqlx::query(
            "SELECT message_id, channel_id, question, attempts
             FROM polls WHERE ends_at <= ? ORDER BY ends_at LIMIT 25",
        )
        .bind(now)
        .fetch_all(&db)
        .await
        {
            Ok(rows) => rows,
            Err(error) => {
                tracing::error!(%error, "Could not load polls that are ready to close");
                continue;
            }
        };

        for row in rows {
            let (Ok(message_id), Ok(channel_id), Ok(question), Ok(attempts)) = (
                row.try_get::<String, _>("message_id"),
                row.try_get::<String, _>("channel_id"),
                row.try_get::<String, _>("question"),
                row.try_get::<i64, _>("attempts"),
            ) else {
                tracing::warn!("Skipping a poll row with invalid stored data");
                continue;
            };
            let poll_key = message_id.clone();
            let (Ok(channel_id), Ok(message_id)) =
                (channel_id.parse::<u64>(), message_id.parse::<u64>())
            else {
                tracing::warn!(message_id = %poll_key, "Skipping a poll with invalid Discord IDs");
                continue;
            };
            let updated = async {
                let channel = serenity::ChannelId::new(channel_id);
                let message = serenity::MessageId::new(message_id);
                let mut message = channel.message(&http, message).await?;
                let count_for = |emoji: &str| {
                    message
                        .reactions
                        .iter()
                        .find(|reaction| {
                            reaction.reaction_type
                                == serenity::ReactionType::Unicode(emoji.to_owned())
                        })
                        .map(|reaction| reaction.count.saturating_sub(1))
                        .unwrap_or(0)
                };
                let yes = count_for("👍");
                let no = count_for("👎");
                let ending = if yes > no {
                    "Yes wins!"
                } else if no > yes {
                    "No wins!"
                } else {
                    "The poll is tied."
                };
                message
                    .edit(
                        &http,
                        serenity::EditMessage::new().embed(
                            crate::commands::themed_embed("Poll ended", question)
                                .field("Results", format!("👍 **{yes}**  ·  👎 **{no}**"), true)
                                .field("Outcome", ending, true),
                        ),
                    )
                    .await?;
                Ok::<(), serenity::Error>(())
            }
            .await;

            if let Err(error) = updated {
                tracing::warn!(%error, message_id = %poll_key, "Could not edit the ended poll; it will be retried");
                if attempts >= 2 {
                    if let Err(db_error) = sqlx::query("DELETE FROM polls WHERE message_id = ?")
                        .bind(&poll_key)
                        .execute(&db)
                        .await
                    {
                        tracing::error!(%db_error, message_id = %poll_key, "Could not discard a poll after retries");
                    }
                } else if let Err(db_error) =
                    sqlx::query("UPDATE polls SET attempts = attempts + 1 WHERE message_id = ?")
                        .bind(&poll_key)
                        .execute(&db)
                        .await
                {
                    tracing::error!(%db_error, message_id = %poll_key, "Could not schedule a poll retry");
                }
            } else if let Err(error) = sqlx::query("DELETE FROM polls WHERE message_id = ?")
                .bind(&poll_key)
                .execute(&db)
                .await
            {
                tracing::error!(%error, message_id = %poll_key, "Could not remove a closed poll from the scheduler");
            }
        }
    }
}
