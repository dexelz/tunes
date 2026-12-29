use anyhow::{Context, Result};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};
use std::collections::HashSet;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone)]
pub struct BotData {
    pub db: SqlitePool,
    pub http_client: reqwest::Client,
    pub started_at: std::time::Instant,
    pub member_features: bool,
    pub guild_ids: Arc<tokio::sync::RwLock<HashSet<poise::serenity_prelude::GuildId>>>,
}

pub async fn connect_database() -> Result<SqlitePool> {
    let url = std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite://tunes.db".to_owned());
    let options = SqliteConnectOptions::from_str(&url)
        .with_context(|| format!("invalid DATABASE_URL: {url}"))?
        .create_if_missing(true)
        .foreign_keys(true)
        .journal_mode(SqliteJournalMode::Wal)
        .busy_timeout(Duration::from_secs(5));

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await
        .context("could not open the Tunes database")?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS guild_settings (
            guild_id TEXT PRIMARY KEY NOT NULL,
            mod_log_channel_id TEXT,
            updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        )",
    )
    .execute(&pool)
    .await
    .context("could not create guild_settings")?;
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS event_log_settings (
            guild_id TEXT PRIMARY KEY NOT NULL,
            channel_id TEXT,
            updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        )",
    )
    .execute(&pool)
    .await
    .context("could not create event_log_settings")?;
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS command_aliases (
            guild_id TEXT NOT NULL,
            alias TEXT NOT NULL,
            target TEXT NOT NULL,
            created_by TEXT NOT NULL,
            created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
            PRIMARY KEY (guild_id, alias)
        )",
    )
    .execute(&pool)
    .await
    .context("could not create command_aliases")?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS guild_prefixes (
            guild_id TEXT PRIMARY KEY NOT NULL,
            prefix TEXT NOT NULL,
            updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        )",
    )
    .execute(&pool)
    .await
    .context("could not create guild_prefixes")?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS guild_automations (
            guild_id TEXT PRIMARY KEY NOT NULL,
            anti_invite INTEGER NOT NULL DEFAULT 0,
            autorole_id TEXT,
            welcome_channel_id TEXT,
            welcome_message TEXT,
            join_dm TEXT,
            updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        )",
    )
    .execute(&pool)
    .await
    .context("could not create guild_automations")?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS autodelete_rules (
            guild_id TEXT NOT NULL,
            channel_id TEXT NOT NULL,
            user_id TEXT NOT NULL,
            configured_by TEXT NOT NULL,
            created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
            PRIMARY KEY (guild_id, channel_id, user_id)
        )",
    )
    .execute(&pool)
    .await
    .context("could not create autodelete_rules")?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS moderation_cases (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            guild_id TEXT NOT NULL,
            target_id TEXT NOT NULL,
            moderator_id TEXT NOT NULL,
            action TEXT NOT NULL,
            reason TEXT NOT NULL,
            created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        )",
    )
    .execute(&pool)
    .await
    .context("could not create moderation_cases")?;

    sqlx::query(
        "CREATE INDEX IF NOT EXISTS moderation_cases_lookup
         ON moderation_cases (guild_id, target_id, action, id DESC)",
    )
    .execute(&pool)
    .await
    .context("could not create moderation_cases_lookup")?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS economy_accounts (
            guild_id TEXT NOT NULL,
            user_id TEXT NOT NULL,
            balance INTEGER NOT NULL DEFAULT 0 CHECK (balance >= 0),
            daily_claimed_at INTEGER,
            work_claimed_at INTEGER,
            PRIMARY KEY (guild_id, user_id)
        )",
    )
    .execute(&pool)
    .await
    .context("could not create economy_accounts")?;

    sqlx::query(
        "CREATE INDEX IF NOT EXISTS economy_leaderboard
         ON economy_accounts (guild_id, balance DESC)",
    )
    .execute(&pool)
    .await
    .context("could not create economy_leaderboard")?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS economy_profiles (
            guild_id TEXT NOT NULL,
            user_id TEXT NOT NULL,
            beg_claimed_at INTEGER,
            profession TEXT,
            PRIMARY KEY (guild_id, user_id)
        )",
    )
    .execute(&pool)
    .await
    .context("could not create economy_profiles")?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS afk_status (
            guild_id TEXT NOT NULL,
            user_id TEXT NOT NULL,
            reason TEXT NOT NULL,
            updated_at INTEGER NOT NULL,
            PRIMARY KEY (guild_id, user_id)
        )",
    )
    .execute(&pool)
    .await
    .context("could not create afk_status")?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS reminders (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            guild_id TEXT NOT NULL,
            user_id TEXT NOT NULL,
            channel_id TEXT NOT NULL,
            reminder_text TEXT NOT NULL,
            due_at INTEGER NOT NULL,
            attempts INTEGER NOT NULL DEFAULT 0
        )",
    )
    .execute(&pool)
    .await
    .context("could not create reminders")?;
    sqlx::query("CREATE INDEX IF NOT EXISTS reminders_due ON reminders (due_at)")
        .execute(&pool)
        .await
        .context("could not create reminders_due")?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS member_levels (
            guild_id TEXT NOT NULL,
            user_id TEXT NOT NULL,
            xp INTEGER NOT NULL DEFAULT 0 CHECK (xp >= 0),
            last_xp_at INTEGER,
            PRIMARY KEY (guild_id, user_id)
        )",
    )
    .execute(&pool)
    .await
    .context("could not create member_levels")?;
    sqlx::query(
        "CREATE INDEX IF NOT EXISTS member_levels_leaderboard
         ON member_levels (guild_id, xp DESC)",
    )
    .execute(&pool)
    .await
    .context("could not create member_levels_leaderboard")?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS giveaways (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            guild_id TEXT NOT NULL,
            channel_id TEXT NOT NULL,
            message_id TEXT NOT NULL,
            host_id TEXT NOT NULL,
            prize TEXT NOT NULL,
            winner_count INTEGER NOT NULL,
            ends_at INTEGER NOT NULL,
            status TEXT NOT NULL DEFAULT 'active',
            draw_count INTEGER NOT NULL DEFAULT 0
        )",
    )
    .execute(&pool)
    .await
    .context("could not create giveaways")?;
    let giveaway_columns = sqlx::query("PRAGMA table_info(giveaways)")
        .fetch_all(&pool)
        .await
        .context("could not inspect giveaway schema")?;
    let has_result_posted = giveaway_columns.iter().any(|column| {
        column
            .try_get::<String, _>("name")
            .is_ok_and(|name| name == "result_posted")
    });
    if !has_result_posted {
        sqlx::query("ALTER TABLE giveaways ADD COLUMN result_posted INTEGER NOT NULL DEFAULT 0")
            .execute(&pool)
            .await
            .context("could not add giveaway result retry state")?;
    }
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS giveaway_entries (
            giveaway_id INTEGER NOT NULL,
            user_id TEXT NOT NULL,
            entered_at INTEGER NOT NULL,
            PRIMARY KEY (giveaway_id, user_id),
            FOREIGN KEY (giveaway_id) REFERENCES giveaways(id) ON DELETE CASCADE
        )",
    )
    .execute(&pool)
    .await
    .context("could not create giveaway_entries")?;
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS giveaway_winners (
            giveaway_id INTEGER NOT NULL,
            draw_number INTEGER NOT NULL,
            user_id TEXT NOT NULL,
            PRIMARY KEY (giveaway_id, draw_number, user_id),
            FOREIGN KEY (giveaway_id) REFERENCES giveaways(id) ON DELETE CASCADE
        )",
    )
    .execute(&pool)
    .await
    .context("could not create giveaway_winners")?;
    sqlx::query(
        "CREATE INDEX IF NOT EXISTS giveaways_due
         ON giveaways (status, ends_at)",
    )
    .execute(&pool)
    .await
    .context("could not create giveaways_due")?;
    sqlx::query(
        "CREATE INDEX IF NOT EXISTS giveaways_message
         ON giveaways (guild_id, message_id, status)",
    )
    .execute(&pool)
    .await
    .context("could not create giveaways_message")?;
    sqlx::query(
        "CREATE INDEX IF NOT EXISTS giveaway_entries_lookup
         ON giveaway_entries (giveaway_id)",
    )
    .execute(&pool)
    .await
    .context("could not create giveaway_entries_lookup")?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS polls (
            message_id TEXT PRIMARY KEY NOT NULL,
            channel_id TEXT NOT NULL,
            question TEXT NOT NULL,
            ends_at INTEGER NOT NULL,
            attempts INTEGER NOT NULL DEFAULT 0
        )",
    )
    .execute(&pool)
    .await
    .context("could not create polls")?;
    sqlx::query("CREATE INDEX IF NOT EXISTS polls_due ON polls (ends_at)")
        .execute(&pool)
        .await
        .context("could not create polls_due")?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS voice_master_hubs (
            guild_id TEXT PRIMARY KEY NOT NULL,
            category_id TEXT NOT NULL,
            hub_channel_id TEXT NOT NULL,
            control_channel_id TEXT,
            control_message_id TEXT
        )",
    )
    .execute(&pool)
    .await
    .context("could not create voice_master_hubs")?;
    let voice_hub_columns = sqlx::query("PRAGMA table_info(voice_master_hubs)")
        .fetch_all(&pool)
        .await
        .context("could not inspect VoiceMaster schema")?;
    for (column_name, column_definition) in [
        ("control_channel_id", "TEXT"),
        ("control_message_id", "TEXT"),
    ] {
        let exists = voice_hub_columns.iter().any(|column| {
            column
                .try_get::<String, _>("name")
                .is_ok_and(|name| name == column_name)
        });
        if !exists {
            sqlx::query(&format!(
                "ALTER TABLE voice_master_hubs ADD COLUMN {column_name} {column_definition}"
            ))
            .execute(&pool)
            .await
            .with_context(|| format!("could not add VoiceMaster column {column_name}"))?;
        }
    }
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS voice_rooms (
            guild_id TEXT NOT NULL,
            channel_id TEXT PRIMARY KEY NOT NULL,
            owner_id TEXT NOT NULL,
            created_at INTEGER NOT NULL
        )",
    )
    .execute(&pool)
    .await
    .context("could not create voice_rooms")?;
    sqlx::query("CREATE INDEX IF NOT EXISTS voice_rooms_guild ON voice_rooms (guild_id)")
        .execute(&pool)
        .await
        .context("could not create voice_rooms_guild")?;
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS voice_presence (
            guild_id TEXT NOT NULL,
            user_id TEXT NOT NULL,
            channel_id TEXT NOT NULL,
            PRIMARY KEY (guild_id, user_id)
        )",
    )
    .execute(&pool)
    .await
    .context("could not create voice_presence")?;
    sqlx::query(
        "CREATE INDEX IF NOT EXISTS voice_presence_channel
         ON voice_presence (guild_id, channel_id)",
    )
    .execute(&pool)
    .await
    .context("could not create voice_presence_channel")?;
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS voice_names (
            guild_id TEXT NOT NULL,
            user_id TEXT NOT NULL,
            template TEXT NOT NULL,
            PRIMARY KEY (guild_id, user_id)
        )",
    )
    .execute(&pool)
    .await
    .context("could not create voice_names")?;
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS music_settings (
            guild_id TEXT PRIMARY KEY NOT NULL,
            volume INTEGER NOT NULL DEFAULT 100 CHECK (volume >= 0 AND volume <= 200)
        )",
    )
    .execute(&pool)
    .await
    .context("could not create music_settings")?;
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS music_queue (
            guild_id TEXT NOT NULL,
            track_id TEXT PRIMARY KEY NOT NULL,
            title TEXT NOT NULL,
            source TEXT NOT NULL,
            requester_id TEXT NOT NULL,
            duration_seconds INTEGER,
            added_at INTEGER NOT NULL
        )",
    )
    .execute(&pool)
    .await
    .context("could not create music_queue")?;
    sqlx::query("CREATE INDEX IF NOT EXISTS music_queue_guild ON music_queue (guild_id, added_at)")
        .execute(&pool)
        .await
        .context("could not create music_queue_guild")?;
    // Audio tracks do not survive a process restart, so stale labels should not be shown.
    sqlx::query("DELETE FROM music_queue")
        .execute(&pool)
        .await
        .context("could not clear stale music_queue")?;

    Ok(pool)
}
