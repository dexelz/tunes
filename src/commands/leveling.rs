use super::{Context, Error};
use poise::serenity_prelude as serenity;
use sqlx::Row;

fn require_guild(ctx: &Context<'_>) -> Result<serenity::GuildId, Error> {
    ctx.guild_id()
        .ok_or_else(|| Box::new(std::io::Error::other("Use this command in a server")) as Error)
}

fn xp_to_next_level(level: i64) -> i64 {
    level
        .saturating_add(1)
        .saturating_mul(level.saturating_add(1))
        .saturating_mul(100)
}

#[poise::command(
    prefix_command,
    subcommands("level_rank", "level_leaderboard", "level_reset", "level_setxp"),
    subcommand_required,
    category = "Leveling"
)]
pub async fn level(_ctx: Context<'_>) -> Result<(), Error> {
    Ok(())
}

#[poise::command(prefix_command, rename = "rank", category = "Leveling")]
async fn level_rank(
    ctx: Context<'_>,
    #[description = "Member whose rank to show"] user: Option<serenity::User>,
) -> Result<(), Error> {
    let guild_id = require_guild(&ctx)?;
    let user = user.unwrap_or_else(|| ctx.author().clone());
    let xp: i64 = sqlx::query_scalar(
        "SELECT COALESCE((SELECT xp FROM member_levels WHERE guild_id = ? AND user_id = ?), 0)",
    )
    .bind(guild_id.to_string())
    .bind(user.id.to_string())
    .fetch_one(&ctx.data().db)
    .await?;
    let level = crate::events::level_for(xp);
    let next = xp_to_next_level(level);
    crate::commands::send_embed(
        ctx,
        format!(
            "**{}** · Level **{level}** · **{xp} XP** · **{} XP** to level {}",
            user.name,
            next.saturating_sub(xp),
            level + 1
        ),
    )
    .await?;
    Ok(())
}

#[poise::command(prefix_command, rename = "leaderboard", category = "Leveling")]
async fn level_leaderboard(ctx: Context<'_>) -> Result<(), Error> {
    let guild_id = require_guild(&ctx)?;
    let rows = sqlx::query(
        "SELECT user_id, xp FROM member_levels WHERE guild_id = ?
         ORDER BY xp DESC, user_id ASC LIMIT 10",
    )
    .bind(guild_id.to_string())
    .fetch_all(&ctx.data().db)
    .await?;
    if rows.is_empty() {
        crate::commands::send_embed(ctx, "Nobody has earned XP yet.").await?;
        return Ok(());
    }
    let mut lines = vec!["**Level leaderboard**".to_owned()];
    for (index, row) in rows.iter().enumerate() {
        let user_id: String = row.try_get("user_id")?;
        let xp: i64 = row.try_get("xp")?;
        lines.push(format!(
            "**{}.** User `{user_id}` · Level {} · {xp} XP",
            index + 1,
            crate::events::level_for(xp)
        ));
    }
    crate::commands::send_embed(ctx, lines.join("\n")).await?;
    Ok(())
}

#[poise::command(
    prefix_command,
    rename = "reset",
    category = "Leveling",
    required_permissions = "MANAGE_GUILD"
)]
async fn level_reset(
    ctx: Context<'_>,
    #[description = "Member whose XP to reset"] user: serenity::User,
) -> Result<(), Error> {
    let guild_id = require_guild(&ctx)?;
    sqlx::query(
        "INSERT INTO member_levels (guild_id, user_id, xp, last_xp_at) VALUES (?, ?, 0, NULL)
         ON CONFLICT(guild_id, user_id) DO UPDATE SET xp = 0, last_xp_at = NULL",
    )
    .bind(guild_id.to_string())
    .bind(user.id.to_string())
    .execute(&ctx.data().db)
    .await?;
    crate::commands::send_embed(ctx, format!("Reset **{}**'s XP.", user.name)).await?;
    Ok(())
}

#[poise::command(
    prefix_command,
    rename = "setxp",
    category = "Leveling",
    required_permissions = "MANAGE_GUILD"
)]
async fn level_setxp(
    ctx: Context<'_>,
    #[description = "Member whose XP to set"] user: serenity::User,
    #[description = "New XP amount (0 to 1 billion)"] xp: i64,
) -> Result<(), Error> {
    if !(0..=1_000_000_000).contains(&xp) {
        crate::commands::send_embed(ctx, "XP must be between 0 and 1,000,000,000.").await?;
        return Ok(());
    }
    let guild_id = require_guild(&ctx)?;
    sqlx::query(
        "INSERT INTO member_levels (guild_id, user_id, xp, last_xp_at) VALUES (?, ?, ?, NULL)
         ON CONFLICT(guild_id, user_id) DO UPDATE SET xp = excluded.xp",
    )
    .bind(guild_id.to_string())
    .bind(user.id.to_string())
    .bind(xp)
    .execute(&ctx.data().db)
    .await?;
    crate::commands::send_embed(ctx, format!("Set **{}** to **{xp} XP**.", user.name)).await?;
    Ok(())
}
