use super::{Context, Error};
use poise::serenity_prelude as serenity;
use rand::Rng;
use sqlx::Row;
use time::OffsetDateTime;

const DAILY_REWARD: i64 = 100;
const DAILY_COOLDOWN: i64 = 86_400;
const WORK_COOLDOWN: i64 = 3_600;
const BEG_COOLDOWN: i64 = 1_800;
const PROFESSIONS: &[&str] = &["artist", "chef", "farmer", "miner", "programmer"];

fn require_guild(ctx: &Context<'_>) -> Result<serenity::GuildId, Error> {
    ctx.guild_id().ok_or_else(|| {
        Box::new(std::io::Error::other(
            "Economy commands must be used in a server",
        )) as Error
    })
}

async fn ensure_account(
    ctx: &Context<'_>,
    guild_id: serenity::GuildId,
    user_id: serenity::UserId,
) -> Result<(), Error> {
    sqlx::query("INSERT OR IGNORE INTO economy_accounts (guild_id, user_id) VALUES (?, ?)")
        .bind(guild_id.to_string())
        .bind(user_id.to_string())
        .execute(&ctx.data().db)
        .await?;
    Ok(())
}

async fn ensure_profile(
    ctx: &Context<'_>,
    guild_id: serenity::GuildId,
    user_id: serenity::UserId,
) -> Result<(), Error> {
    sqlx::query("INSERT OR IGNORE INTO economy_profiles (guild_id, user_id) VALUES (?, ?)")
        .bind(guild_id.to_string())
        .bind(user_id.to_string())
        .execute(&ctx.data().db)
        .await?;
    Ok(())
}

async fn balance_impl(ctx: Context<'_>, target: Option<serenity::User>) -> Result<(), Error> {
    let guild_id = require_guild(&ctx)?;
    let user = target.unwrap_or_else(|| ctx.author().clone());
    ensure_account(&ctx, guild_id, user.id).await?;

    let balance: i64 = sqlx::query_scalar(
        "SELECT balance FROM economy_accounts WHERE guild_id = ? AND user_id = ?",
    )
    .bind(guild_id.to_string())
    .bind(user.id.to_string())
    .fetch_one(&ctx.data().db)
    .await?;

    crate::commands::send_embed(ctx, format!("**{}** has **{balance}** coins.", user.name)).await?;
    Ok(())
}

async fn daily_impl(ctx: Context<'_>) -> Result<(), Error> {
    let guild_id = require_guild(&ctx)?;
    let user_id = ctx.author().id;
    ensure_account(&ctx, guild_id, user_id).await?;
    let now = OffsetDateTime::now_utc().unix_timestamp();

    let result = sqlx::query(
        "UPDATE economy_accounts
         SET balance = balance + ?, daily_claimed_at = ?
         WHERE guild_id = ? AND user_id = ?
           AND (daily_claimed_at IS NULL OR daily_claimed_at <= ?)",
    )
    .bind(DAILY_REWARD)
    .bind(now)
    .bind(guild_id.to_string())
    .bind(user_id.to_string())
    .bind(now - DAILY_COOLDOWN)
    .execute(&ctx.data().db)
    .await?;

    if result.rows_affected() == 0 {
        let last_claim: i64 = sqlx::query_scalar(
            "SELECT daily_claimed_at FROM economy_accounts WHERE guild_id = ? AND user_id = ?",
        )
        .bind(guild_id.to_string())
        .bind(user_id.to_string())
        .fetch_one(&ctx.data().db)
        .await?;
        let ready_at = last_claim + DAILY_COOLDOWN;
        crate::commands::send_embed(
            ctx,
            format!("You already claimed your daily coins. Try again <t:{ready_at}:R>."),
        )
        .await?;
        return Ok(());
    }

    crate::commands::send_embed(ctx, format!("You claimed **{DAILY_REWARD}** daily coins!"))
        .await?;
    Ok(())
}

async fn work_impl(ctx: Context<'_>) -> Result<(), Error> {
    let guild_id = require_guild(&ctx)?;
    let user_id = ctx.author().id;
    ensure_account(&ctx, guild_id, user_id).await?;
    ensure_profile(&ctx, guild_id, user_id).await?;
    let now = OffsetDateTime::now_utc().unix_timestamp();
    let mut reward: i64 = {
        let mut rng = rand::thread_rng();
        rng.gen_range(35..=100)
    };
    let has_profession: i64 = sqlx::query_scalar(
        "SELECT profession IS NOT NULL FROM economy_profiles WHERE guild_id = ? AND user_id = ?",
    )
    .bind(guild_id.to_string())
    .bind(user_id.to_string())
    .fetch_one(&ctx.data().db)
    .await?;
    if has_profession != 0 {
        reward = reward * 110 / 100;
    }

    let result = sqlx::query(
        "UPDATE economy_accounts
         SET balance = balance + ?, work_claimed_at = ?
         WHERE guild_id = ? AND user_id = ?
           AND (work_claimed_at IS NULL OR work_claimed_at <= ?)",
    )
    .bind(reward)
    .bind(now)
    .bind(guild_id.to_string())
    .bind(user_id.to_string())
    .bind(now - WORK_COOLDOWN)
    .execute(&ctx.data().db)
    .await?;

    if result.rows_affected() == 0 {
        let last_claim: i64 = sqlx::query_scalar(
            "SELECT work_claimed_at FROM economy_accounts WHERE guild_id = ? AND user_id = ?",
        )
        .bind(guild_id.to_string())
        .bind(user_id.to_string())
        .fetch_one(&ctx.data().db)
        .await?;
        let ready_at = last_claim + WORK_COOLDOWN;
        crate::commands::send_embed(
            ctx,
            format!("You have finished your shift. Try again <t:{ready_at}:R>."),
        )
        .await?;
        return Ok(());
    }

    crate::commands::send_embed(
        ctx,
        format!("You worked a shift and earned **{reward}** coins!"),
    )
    .await?;
    Ok(())
}

async fn beg_impl(ctx: Context<'_>) -> Result<(), Error> {
    let guild_id = require_guild(&ctx)?;
    let user_id = ctx.author().id;
    ensure_account(&ctx, guild_id, user_id).await?;
    ensure_profile(&ctx, guild_id, user_id).await?;
    let now = OffsetDateTime::now_utc().unix_timestamp();

    let mut tx = ctx.data().db.begin().await?;
    let claim = sqlx::query(
        "UPDATE economy_profiles SET beg_claimed_at = ?
         WHERE guild_id = ? AND user_id = ?
           AND (beg_claimed_at IS NULL OR beg_claimed_at <= ?)",
    )
    .bind(now)
    .bind(guild_id.to_string())
    .bind(user_id.to_string())
    .bind(now - BEG_COOLDOWN)
    .execute(&mut *tx)
    .await?;

    if claim.rows_affected() == 0 {
        tx.rollback().await?;
        let last_claim: i64 = sqlx::query_scalar(
            "SELECT beg_claimed_at FROM economy_profiles WHERE guild_id = ? AND user_id = ?",
        )
        .bind(guild_id.to_string())
        .bind(user_id.to_string())
        .fetch_one(&ctx.data().db)
        .await?;
        let ready_at = last_claim + BEG_COOLDOWN;
        crate::commands::send_embed(
            ctx,
            format!("You already asked recently. Try again <t:{ready_at}:R>."),
        )
        .await?;
        return Ok(());
    }

    let reward: i64 = {
        let mut rng = rand::thread_rng();
        if rng.gen_ratio(3, 4) {
            rng.gen_range(5..=45)
        } else {
            0
        }
    };
    if reward > 0 {
        sqlx::query(
            "UPDATE economy_accounts SET balance = balance + ? WHERE guild_id = ? AND user_id = ?",
        )
        .bind(reward)
        .bind(guild_id.to_string())
        .bind(user_id.to_string())
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    if reward == 0 {
        crate::commands::send_embed(ctx, "Nobody gave you coins this time. Try again later.")
            .await?;
    } else {
        crate::commands::send_embed(ctx, format!("Someone gave you **{reward}** coins!")).await?;
    }
    Ok(())
}

async fn profession_impl(ctx: Context<'_>, requested: Option<String>) -> Result<(), Error> {
    let guild_id = require_guild(&ctx)?;
    let user_id = ctx.author().id;
    ensure_account(&ctx, guild_id, user_id).await?;
    ensure_profile(&ctx, guild_id, user_id).await?;

    if let Some(requested) = requested {
        let profession = requested.trim().to_ascii_lowercase();
        if profession == "none" || profession == "clear" {
            sqlx::query(
                "UPDATE economy_profiles SET profession = NULL WHERE guild_id = ? AND user_id = ?",
            )
            .bind(guild_id.to_string())
            .bind(user_id.to_string())
            .execute(&ctx.data().db)
            .await?;
            crate::commands::send_embed(
                ctx,
                "You left your profession. Work rewards are back to normal.",
            )
            .await?;
            return Ok(());
        }
        if !PROFESSIONS.contains(&profession.as_str()) {
            crate::commands::send_embed(
                ctx,
                format!(
                    "Choose one of: {}. Use `none` to leave your profession.",
                    PROFESSIONS.join(", ")
                ),
            )
            .await?;
            return Ok(());
        }
        sqlx::query(
            "UPDATE economy_profiles SET profession = ? WHERE guild_id = ? AND user_id = ?",
        )
        .bind(&profession)
        .bind(guild_id.to_string())
        .bind(user_id.to_string())
        .execute(&ctx.data().db)
        .await?;
        crate::commands::send_embed(
            ctx,
            format!("Your profession is now **{profession}**. Work rewards gain 10%."),
        )
        .await?;
        return Ok(());
    }

    let current: Option<String> = sqlx::query_scalar(
        "SELECT profession FROM economy_profiles WHERE guild_id = ? AND user_id = ?",
    )
    .bind(guild_id.to_string())
    .bind(user_id.to_string())
    .fetch_one(&ctx.data().db)
    .await?;
    match current {
        Some(profession) => {
            crate::commands::send_embed(
                ctx,
                format!(
                    "Your profession is **{profession}**. Available: {}.",
                    PROFESSIONS.join(", ")
                ),
            )
            .await?;
        }
        None => {
            crate::commands::send_embed(
                ctx,
                format!("Choose a profession: {}.", PROFESSIONS.join(", ")),
            )
            .await?;
        }
    }
    Ok(())
}

async fn transfer_impl(
    ctx: Context<'_>,
    recipient: serenity::User,
    amount: i64,
) -> Result<(), Error> {
    if amount <= 0 {
        crate::commands::send_embed(ctx, "Transfer amount must be greater than zero.").await?;
        return Ok(());
    }
    if amount > i64::MAX / 2 {
        crate::commands::send_embed(ctx, "That amount is too large.").await?;
        return Ok(());
    }
    if recipient.id == ctx.author().id {
        crate::commands::send_embed(ctx, "You cannot transfer coins to yourself.").await?;
        return Ok(());
    }

    let guild_id = require_guild(&ctx)?;
    let sender_id = ctx.author().id;
    ensure_account(&ctx, guild_id, sender_id).await?;
    ensure_account(&ctx, guild_id, recipient.id).await?;

    let mut tx = ctx.data().db.begin().await?;
    let debit = sqlx::query(
        "UPDATE economy_accounts SET balance = balance - ?
         WHERE guild_id = ? AND user_id = ? AND balance >= ?",
    )
    .bind(amount)
    .bind(guild_id.to_string())
    .bind(sender_id.to_string())
    .bind(amount)
    .execute(&mut *tx)
    .await?;

    if debit.rows_affected() == 0 {
        tx.rollback().await?;
        crate::commands::send_embed(ctx, "You do not have enough coins for that transfer.").await?;
        return Ok(());
    }

    let credit = sqlx::query(
        "UPDATE economy_accounts SET balance = balance + ?
         WHERE guild_id = ? AND user_id = ? AND balance <= ? - ?",
    )
    .bind(amount)
    .bind(guild_id.to_string())
    .bind(recipient.id.to_string())
    .bind(i64::MAX)
    .bind(amount)
    .execute(&mut *tx)
    .await?;
    if credit.rows_affected() == 0 {
        tx.rollback().await?;
        crate::commands::send_embed(ctx, "That account cannot receive any more coins.").await?;
        return Ok(());
    }
    tx.commit().await?;

    crate::commands::send_embed(
        ctx,
        format!("Transferred **{amount}** coins to **{}**.", recipient.name),
    )
    .await?;
    Ok(())
}

async fn leaderboard_impl(ctx: Context<'_>) -> Result<(), Error> {
    let guild_id = require_guild(&ctx)?;
    let rows = sqlx::query(
        "SELECT user_id, balance FROM economy_accounts
         WHERE guild_id = ? AND balance > 0
         ORDER BY balance DESC, user_id ASC LIMIT 10",
    )
    .bind(guild_id.to_string())
    .fetch_all(&ctx.data().db)
    .await?;

    if rows.is_empty() {
        crate::commands::send_embed(ctx, "The economy leaderboard is empty so far.").await?;
        return Ok(());
    }

    let mut lines = vec!["**Top balances**".to_owned()];
    for (index, row) in rows.iter().enumerate() {
        let user_id: String = row.try_get("user_id")?;
        let balance: i64 = row.try_get("balance")?;
        lines.push(format!(
            "**{}.** User `{user_id}` — **{balance}** coins",
            index + 1
        ));
    }
    crate::commands::send_embed(ctx, lines.join("\n")).await?;
    Ok(())
}

/// Economy commands.
#[poise::command(
    slash_command,
    subcommands(
        "eco_balance",
        "eco_daily",
        "eco_work",
        "eco_beg",
        "eco_profession",
        "eco_transfer",
        "eco_leaderboard"
    ),
    subcommand_required,
    category = "Economy"
)]
pub async fn eco(_ctx: Context<'_>) -> Result<(), Error> {
    Ok(())
}

#[poise::command(slash_command, rename = "balance", category = "Economy")]
async fn eco_balance(
    ctx: Context<'_>,
    #[description = "Member whose balance to view"] user: Option<serenity::User>,
) -> Result<(), Error> {
    balance_impl(ctx, user).await
}

#[poise::command(slash_command, rename = "daily", category = "Economy")]
async fn eco_daily(ctx: Context<'_>) -> Result<(), Error> {
    daily_impl(ctx).await
}

#[poise::command(slash_command, rename = "work", category = "Economy")]
async fn eco_work(ctx: Context<'_>) -> Result<(), Error> {
    work_impl(ctx).await
}

#[poise::command(slash_command, rename = "beg", category = "Economy")]
async fn eco_beg(ctx: Context<'_>) -> Result<(), Error> {
    beg_impl(ctx).await
}

#[poise::command(slash_command, rename = "profession", category = "Economy")]
async fn eco_profession(
    ctx: Context<'_>,
    #[description = "Profession to choose, or none to leave"] profession: Option<String>,
) -> Result<(), Error> {
    profession_impl(ctx, profession).await
}

#[poise::command(slash_command, rename = "transfer", category = "Economy")]
async fn eco_transfer(
    ctx: Context<'_>,
    #[description = "Member receiving the coins"] user: serenity::User,
    #[description = "Number of coins to send"] amount: i64,
) -> Result<(), Error> {
    transfer_impl(ctx, user, amount).await
}

#[poise::command(slash_command, rename = "leaderboard", category = "Economy")]
async fn eco_leaderboard(ctx: Context<'_>) -> Result<(), Error> {
    leaderboard_impl(ctx).await
}

// Greed-style prefix names stay available only when ENABLE_PREFIX_COMMANDS=true.
#[poise::command(prefix_command, category = "Economy")]
pub async fn balance(
    ctx: Context<'_>,
    #[description = "Member whose balance to view"] user: Option<serenity::User>,
) -> Result<(), Error> {
    balance_impl(ctx, user).await
}

#[poise::command(prefix_command, category = "Economy")]
pub async fn daily(ctx: Context<'_>) -> Result<(), Error> {
    daily_impl(ctx).await
}

#[poise::command(prefix_command, category = "Economy")]
pub async fn work(ctx: Context<'_>) -> Result<(), Error> {
    work_impl(ctx).await
}

#[poise::command(prefix_command, category = "Economy")]
pub async fn beg(ctx: Context<'_>) -> Result<(), Error> {
    beg_impl(ctx).await
}

#[poise::command(prefix_command, category = "Economy")]
pub async fn profession(
    ctx: Context<'_>,
    #[description = "Profession to choose, or none to leave"] profession: Option<String>,
) -> Result<(), Error> {
    profession_impl(ctx, profession).await
}

#[poise::command(prefix_command, category = "Economy")]
pub async fn transfer(
    ctx: Context<'_>,
    #[description = "Member receiving the coins"] user: serenity::User,
    #[description = "Number of coins to send"] amount: i64,
) -> Result<(), Error> {
    transfer_impl(ctx, user, amount).await
}

#[poise::command(prefix_command, category = "Economy")]
pub async fn leaderboard(ctx: Context<'_>) -> Result<(), Error> {
    leaderboard_impl(ctx).await
}
