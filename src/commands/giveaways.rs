use super::{Context, Error};
use poise::serenity_prelude as serenity;
use rand::seq::SliceRandom;
use sqlx::Row;
use time::OffsetDateTime;

const MAX_DURATION_SECONDS: i64 = 30 * 24 * 60 * 60;

fn parse_duration(input: &str) -> Option<i64> {
    let input = input.trim().to_ascii_lowercase();
    let split = input.find(|ch: char| !ch.is_ascii_digit())?;
    let (digits, suffix) = input.split_at(split);
    let amount = digits.parse::<i64>().ok()?;
    if amount <= 0 {
        return None;
    }
    let multiplier = match suffix {
        "s" => 1,
        "m" => 60,
        "h" => 60 * 60,
        "d" => 24 * 60 * 60,
        _ => return None,
    };
    amount.checked_mul(multiplier)
}

#[poise::command(
    prefix_command,
    aliases("giveaways", "gw"),
    subcommands("giveaway_start", "giveaway_list", "giveaway_end", "giveaway_reroll"),
    subcommand_required,
    category = "Community"
)]
pub async fn giveaway(_ctx: Context<'_>) -> Result<(), Error> {
    Ok(())
}

#[poise::command(
    prefix_command,
    rename = "start",
    required_permissions = "MANAGE_GUILD"
)]
async fn giveaway_start(
    ctx: Context<'_>,
    #[description = "Duration such as 30m, 2h, or 1d"] duration: String,
    #[description = "Number of winners (1-10)"] winners: i64,
    #[rest]
    #[description = "Prize to give away"]
    prize: String,
) -> Result<(), Error> {
    let Some(seconds) = parse_duration(&duration) else {
        crate::commands::send_embed(ctx, "Use a duration like `30m`, `2h`, or `1d`.").await?;
        return Ok(());
    };
    if !(30..=MAX_DURATION_SECONDS).contains(&seconds) {
        crate::commands::send_embed(
            ctx,
            "Giveaways must run for at least 30 seconds and at most 30 days.",
        )
        .await?;
        return Ok(());
    }
    if !(1..=10).contains(&winners) {
        crate::commands::send_embed(ctx, "Choose between 1 and 10 winners.").await?;
        return Ok(());
    }
    let prize = prize.trim();
    if prize.is_empty() || prize.chars().count() > 300 {
        crate::commands::send_embed(ctx, "The prize must contain 1 to 300 characters.").await?;
        return Ok(());
    }
    let Some(guild_id) = ctx.guild_id() else {
        crate::commands::send_embed(ctx, "Giveaways can only be started in a server.").await?;
        return Ok(());
    };

    let ends_at = OffsetDateTime::now_utc().unix_timestamp() + seconds;
    let message = ctx
        .channel_id()
        .send_message(
            ctx.http(),
            serenity::CreateMessage::new()
                .embed(
                    crate::commands::themed_embed("Giveaway", "React with 🎉 below to enter.")
                        .field("Prize", prize.replace('@', "@\u{200B}"), false)
                        .field("Hosted by", format!("<@{}>", ctx.author().id), true)
                        .field("Winners", winners.to_string(), true)
                        .field("Ends", format!("<t:{ends_at}:R>"), true),
                )
                .allowed_mentions(crate::commands::no_mentions()),
        )
        .await?;
    sqlx::query(
        "INSERT INTO giveaways (guild_id, channel_id, message_id, host_id, prize, winner_count, ends_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(guild_id.to_string())
    .bind(ctx.channel_id().to_string())
    .bind(message.id.to_string())
    .bind(ctx.author().id.to_string())
    .bind(prize)
    .bind(winners)
    .bind(ends_at)
    .execute(&ctx.data().db)
    .await?;
    if let Err(error) = message
        .react(ctx.http(), serenity::ReactionType::Unicode("🎉".to_owned()))
        .await
    {
        tracing::warn!(%error, message_id = %message.id, "Could not add giveaway entry reaction");
        crate::commands::send_embed(ctx, "Giveaway created, but I couldn't add the entry reaction. Check my Add Reactions permission.")
            .await?;
    } else {
        crate::commands::delete_invocation(ctx).await;
    }
    Ok(())
}

#[poise::command(prefix_command, rename = "list")]
async fn giveaway_list(ctx: Context<'_>) -> Result<(), Error> {
    let Some(guild_id) = ctx.guild_id() else {
        crate::commands::send_embed(ctx, "Use this command in a server.").await?;
        return Ok(());
    };
    let rows = sqlx::query(
        "SELECT id, channel_id, message_id, prize, ends_at, winner_count FROM giveaways
         WHERE guild_id = ? AND status = 'active' ORDER BY ends_at LIMIT 15",
    )
    .bind(guild_id.to_string())
    .fetch_all(&ctx.data().db)
    .await?;
    if rows.is_empty() {
        crate::commands::send_embed(ctx, "There are no active giveaways.").await?;
        return Ok(());
    }
    let mut embed = crate::commands::themed_embed(
        "Active giveaways",
        "End one with `,gw end <giveaway ID or message link>`. The giveaway ID is the number shown after `#`.",
    );
    for row in rows {
        let id: i64 = row.try_get("id")?;
        let channel_id: String = row.try_get("channel_id")?;
        let message_id: String = row.try_get("message_id")?;
        let prize: String = row.try_get("prize")?;
        let ends_at: i64 = row.try_get("ends_at")?;
        let winners: i64 = row.try_get("winner_count")?;
        let message_link =
            format!("https://discord.com/channels/{guild_id}/{channel_id}/{message_id}");
        let description = format!(
            "**Prize:** {}\n**Ends:** <t:{ends_at}:R>\n[Open giveaway]({message_link}) · end with `,gw end {id}`",
            prize.replace('@', "@\u{200B}").chars().take(180).collect::<String>()
        );
        embed = embed.field(
            format!("Giveaway #{id} · {winners} winner(s)"),
            description,
            false,
        );
    }
    ctx.send(
        poise::CreateReply::default()
            .embed(embed)
            .allowed_mentions(crate::commands::no_mentions()),
    )
    .await?;
    Ok(())
}

#[poise::command(prefix_command, rename = "end", required_permissions = "MANAGE_GUILD")]
async fn giveaway_end(
    ctx: Context<'_>,
    #[description = "Giveaway number from ,gw list, its message ID, or its Discord message link"]
    reference: String,
) -> Result<(), Error> {
    let Some(guild_id) = ctx.guild_id() else {
        crate::commands::send_embed(ctx, "Use this command in a server.").await?;
        return Ok(());
    };
    match draw_winners(&ctx.data().db, guild_id, &reference, false).await? {
        Some(result) => {
            let giveaway_id = result.giveaway_id;
            announce_result(ctx.http(), result).await?;
            mark_result_posted(&ctx.data().db, giveaway_id).await?;
            crate::commands::delete_invocation(ctx).await;
        }
        None => {
            crate::commands::send_titled_embed(
                ctx,
                "Active giveaway not found",
                "I couldn't match that to an active giveaway in this server. Run `,gw list` and use the number after `#`, the giveaway message ID, or its Discord message link.",
            )
            .await?;
        }
    }
    Ok(())
}

#[poise::command(
    prefix_command,
    rename = "reroll",
    required_permissions = "MANAGE_GUILD"
)]
async fn giveaway_reroll(
    ctx: Context<'_>,
    #[description = "Giveaway number from ,gw list, its message ID, or its Discord message link"]
    reference: String,
) -> Result<(), Error> {
    let Some(guild_id) = ctx.guild_id() else {
        crate::commands::send_embed(ctx, "Use this command in a server.").await?;
        return Ok(());
    };
    match draw_winners(&ctx.data().db, guild_id, &reference, true).await? {
        Some(result) => {
            let giveaway_id = result.giveaway_id;
            announce_result(ctx.http(), result).await?;
            mark_result_posted(&ctx.data().db, giveaway_id).await?;
            crate::commands::delete_invocation(ctx).await;
        }
        None => {
            crate::commands::send_titled_embed(
                ctx,
                "Ended giveaway not found",
                "I couldn't match that to an ended giveaway with an eligible new winner. Use the giveaway number, its message ID, or its Discord message link. Previous winners cannot win again.",
            )
            .await?;
        }
    }
    Ok(())
}

struct DrawResult {
    channel_id: serenity::ChannelId,
    message_id: serenity::MessageId,
    giveaway_id: i64,
    prize: String,
    winners: Vec<serenity::UserId>,
    draw_number: i64,
}

async fn draw_winners(
    db: &sqlx::SqlitePool,
    guild_id: serenity::GuildId,
    reference: &str,
    reroll: bool,
) -> Result<Option<DrawResult>, Error> {
    let Some((numeric_id, message_id)) = parse_giveaway_reference(reference) else {
        return Ok(None);
    };
    let mut tx = db.begin().await?;
    let row = sqlx::query(
        "SELECT id, channel_id, message_id, prize, winner_count, draw_count, status
         FROM giveaways WHERE guild_id = ? AND (id = ? OR message_id = ?)
         ORDER BY CASE WHEN id = ? THEN 0 ELSE 1 END LIMIT 1",
    )
    .bind(guild_id.to_string())
    .bind(numeric_id)
    .bind(message_id)
    .bind(numeric_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        tx.rollback().await?;
        return Ok(None);
    };
    let giveaway_id: i64 = row.try_get("id")?;
    let message_id: serenity::MessageId =
        serenity::MessageId::new(row.try_get::<String, _>("message_id")?.parse::<u64>()?);
    let status: String = row.try_get("status")?;
    if (reroll && status != "ended") || (!reroll && status != "active") {
        tx.rollback().await?;
        return Ok(None);
    }
    let channel: String = row.try_get("channel_id")?;
    let prize: String = row.try_get("prize")?;
    let winner_count: i64 = row.try_get("winner_count")?;
    let previous_draws: i64 = row.try_get("draw_count")?;
    let draw_number = previous_draws + 1;

    let mut entries: Vec<String> =
        sqlx::query_scalar("SELECT user_id FROM giveaway_entries WHERE giveaway_id = ?")
            .bind(giveaway_id)
            .fetch_all(&mut *tx)
            .await?;
    if reroll {
        let previous: Vec<String> =
            sqlx::query_scalar("SELECT user_id FROM giveaway_winners WHERE giveaway_id = ?")
                .bind(giveaway_id)
                .fetch_all(&mut *tx)
                .await?;
        let previous = previous
            .into_iter()
            .collect::<std::collections::HashSet<_>>();
        entries.retain(|user_id| !previous.contains(user_id));
    }
    entries.shuffle(&mut rand::thread_rng());
    let winners = entries
        .into_iter()
        .take(winner_count.max(0) as usize)
        .filter_map(|id| id.parse::<u64>().ok().map(serenity::UserId::new))
        .collect::<Vec<_>>();
    if winners.is_empty() {
        if reroll {
            tx.rollback().await?;
            return Ok(None);
        }
        sqlx::query(
            "UPDATE giveaways SET status = 'ended', draw_count = ?, result_posted = 0 WHERE id = ?",
        )
        .bind(draw_number)
        .bind(giveaway_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        let Ok(channel_id) = channel.parse::<u64>() else {
            return Ok(None);
        };
        return Ok(Some(DrawResult {
            channel_id: serenity::ChannelId::new(channel_id),
            message_id,
            giveaway_id,
            prize,
            winners,
            draw_number,
        }));
    }
    for user_id in &winners {
        sqlx::query(
            "INSERT INTO giveaway_winners (giveaway_id, draw_number, user_id) VALUES (?, ?, ?)",
        )
        .bind(giveaway_id)
        .bind(draw_number)
        .bind(user_id.to_string())
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query(
        "UPDATE giveaways SET status = 'ended', draw_count = ?, result_posted = 0 WHERE id = ?",
    )
    .bind(draw_number)
    .bind(giveaway_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    let Ok(channel_id) = channel.parse::<u64>() else {
        return Ok(None);
    };
    Ok(Some(DrawResult {
        channel_id: serenity::ChannelId::new(channel_id),
        message_id,
        giveaway_id,
        prize,
        winners,
        draw_number,
    }))
}

fn parse_giveaway_reference(input: &str) -> Option<(i64, String)> {
    let trimmed = input.trim().trim_matches(['<', '>']).trim_end_matches('/');
    let last_segment = trimmed.rsplit('/').next()?.split('?').next()?;
    let message_id = last_segment.parse::<u64>().ok()?;
    if message_id == 0 {
        return None;
    }
    let numeric_id = i64::try_from(message_id).unwrap_or(-1);
    Some((numeric_id, message_id.to_string()))
}

async fn announce_result(http: &serenity::Http, result: DrawResult) -> Result<(), Error> {
    let mentions = if result.winners.is_empty() {
        "No eligible entries".to_owned()
    } else {
        result
            .winners
            .iter()
            .map(|winner| format!("<@{winner}>"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let title = if result.draw_number > 1 {
        "Giveaway rerolled"
    } else {
        "Giveaway ended"
    };
    result
        .channel_id
        .edit_message(
            http,
            result.message_id,
            serenity::EditMessage::new()
                .embed(
                    crate::commands::themed_embed(
                        title,
                        format!(
                            "Giveaway `#{}` · draw {} · entries are closed.",
                            result.giveaway_id, result.draw_number
                        ),
                    )
                    .field("Prize", result.prize.replace('@', "@\u{200B}"), false)
                    .field("Winner(s)", mentions, false)
                    .footer(serenity::CreateEmbedFooter::new(
                        "This original giveaway post was updated.",
                    )),
                )
                .allowed_mentions(serenity::CreateAllowedMentions::new().users(result.winners)),
        )
        .await?;
    Ok(())
}

async fn mark_result_posted(db: &sqlx::SqlitePool, giveaway_id: i64) -> Result<(), Error> {
    sqlx::query("UPDATE giveaways SET result_posted = 1 WHERE id = ? AND status = 'ended'")
        .bind(giveaway_id)
        .execute(db)
        .await?;
    Ok(())
}

async fn pending_results(db: &sqlx::SqlitePool) -> Result<Vec<DrawResult>, Error> {
    let rows = sqlx::query(
        "SELECT id, channel_id, message_id, prize, draw_count
         FROM giveaways WHERE status = 'ended' AND result_posted = 0
         ORDER BY id LIMIT 25",
    )
    .fetch_all(db)
    .await?;
    let mut results = Vec::with_capacity(rows.len());
    for row in rows {
        let giveaway_id: i64 = row.try_get("id")?;
        let channel_id: serenity::ChannelId =
            serenity::ChannelId::new(row.try_get::<String, _>("channel_id")?.parse::<u64>()?);
        let message_id: serenity::MessageId =
            serenity::MessageId::new(row.try_get::<String, _>("message_id")?.parse::<u64>()?);
        let prize: String = row.try_get("prize")?;
        let draw_number: i64 = row.try_get("draw_count")?;
        let winners: Vec<String> = sqlx::query_scalar(
            "SELECT user_id FROM giveaway_winners
             WHERE giveaway_id = ? AND draw_number = ? ORDER BY user_id",
        )
        .bind(giveaway_id)
        .bind(draw_number)
        .fetch_all(db)
        .await?;
        results.push(DrawResult {
            channel_id,
            message_id,
            giveaway_id,
            prize,
            winners: winners
                .into_iter()
                .filter_map(|id| id.parse::<u64>().ok().map(serenity::UserId::new))
                .collect(),
            draw_number,
        });
    }
    Ok(results)
}

pub async fn run_scheduler(db: sqlx::SqlitePool, http: std::sync::Arc<serenity::Http>) {
    let mut interval = tokio::time::interval(std::time::Duration::from_secs(5));
    loop {
        interval.tick().await;
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let rows = match sqlx::query(
            "SELECT id, guild_id FROM giveaways WHERE status = 'active' AND ends_at <= ? LIMIT 25",
        )
        .bind(now)
        .fetch_all(&db)
        .await
        {
            Ok(rows) => rows,
            Err(error) => {
                tracing::error!(%error, "Could not load due giveaways");
                continue;
            }
        };
        for row in rows {
            let (Ok(id), Ok(guild_id)) = (
                row.try_get::<i64, _>("id"),
                row.try_get::<String, _>("guild_id"),
            ) else {
                continue;
            };
            let Ok(guild_id) = guild_id.parse::<u64>() else {
                continue;
            };
            match draw_winners(
                &db,
                serenity::GuildId::new(guild_id),
                &id.to_string(),
                false,
            )
            .await
            {
                Ok(Some(result)) => match announce_result(&http, result).await {
                    Ok(()) => {
                        if let Err(error) = mark_result_posted(&db, id).await {
                            tracing::error!(giveaway_id = id, %error, "Could not record the posted giveaway result");
                        }
                    }
                    Err(error) => {
                        tracing::error!(giveaway_id = id, %error, "Could not edit the original giveaway post; it will be retried");
                    }
                },
                Ok(None) => {}
                Err(error) => {
                    tracing::error!(giveaway_id = id, %error, "Could not draw giveaway winners")
                }
            }
        }

        let pending = match pending_results(&db).await {
            Ok(results) => results,
            Err(error) => {
                tracing::error!(%error, "Could not load giveaway result edits to retry");
                continue;
            }
        };
        for result in pending {
            let giveaway_id = result.giveaway_id;
            match announce_result(&http, result).await {
                Ok(()) => {
                    if let Err(error) = mark_result_posted(&db, giveaway_id).await {
                        tracing::error!(giveaway_id, %error, "Could not record the retried giveaway result");
                    }
                }
                Err(error) => {
                    tracing::warn!(giveaway_id, %error, "Giveaway result edit still failed; retrying next scheduler cycle");
                }
            }
        }
    }
}
