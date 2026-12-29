use super::{Context, Error};
use poise::serenity_prelude as serenity;
use songbird::events::{Event, EventContext, EventHandler, TrackEvent};
use songbird::input::{Compose, YoutubeDl};
use sqlx::Row;
use std::time::{SystemTime, UNIX_EPOCH};

fn youtube_source(client: reqwest::Client, query: &str, is_url: bool) -> YoutubeDl<'static> {
    let source = if is_url {
        YoutubeDl::new(client, query.to_owned())
    } else {
        YoutubeDl::new_search(client, query.to_owned())
    };
    let mut args = vec!["--ignore-config".to_owned()];
    let youtube = !is_url
        || reqwest::Url::parse(query)
            .ok()
            .and_then(|url| {
                url.host_str().map(|host| {
                    host == "youtu.be" || host == "youtube.com" || host.ends_with(".youtube.com")
                })
            })
            .unwrap_or(false);
    if youtube {
        if let Some(path) = std::env::var("YTDLP_COOKIES_FILE")
            .ok()
            .filter(|path| !path.trim().is_empty())
        {
            args.extend(["--cookies".to_owned(), path]);
        }
    }
    source.user_args(args)
}

fn soundcloud_search(client: reqwest::Client, query: &str) -> YoutubeDl<'static> {
    YoutubeDl::new(client, format!("scsearch1:{query}"))
        .user_args(vec!["--ignore-config".to_owned()])
}

fn youtube_login_required(detail: &str) -> bool {
    let detail = detail.to_ascii_lowercase();
    detail.contains("sign in to confirm")
        || detail.contains("not a bot")
        || detail.contains("login_required")
        || detail.contains("sign in to watch")
}

fn guild(ctx: &Context<'_>) -> Result<serenity::GuildId, Error> {
    ctx.guild_id()
        .ok_or_else(|| Box::new(std::io::Error::other("Use music commands in a server")) as Error)
}

async fn user_voice_channel(ctx: &Context<'_>) -> Result<Option<serenity::ChannelId>, Error> {
    let channel = sqlx::query_scalar::<_, String>(
        "SELECT channel_id FROM voice_presence WHERE guild_id = ? AND user_id = ?",
    )
    .bind(guild(ctx)?.to_string())
    .bind(ctx.author().id.to_string())
    .fetch_optional(&ctx.data().db)
    .await?;
    channel
        .map(|id| id.parse::<u64>().map(serenity::ChannelId::new))
        .transpose()
        .map_err(Into::into)
}

async fn voice_manager(ctx: &Context<'_>) -> Result<std::sync::Arc<songbird::Songbird>, Error> {
    songbird::get(ctx.serenity_context())
        .await
        .ok_or_else(|| std::io::Error::other("Voice service is unavailable").into())
}

async fn current_call(
    ctx: &Context<'_>,
) -> Result<Option<std::sync::Arc<tokio::sync::Mutex<songbird::Call>>>, Error> {
    Ok(voice_manager(ctx).await?.get(guild(ctx)?))
}

#[poise::command(prefix_command, aliases("connect"), category = "Music")]
pub async fn join(ctx: Context<'_>) -> Result<(), Error> {
    let Some(channel_id) = user_voice_channel(&ctx).await? else {
        crate::commands::send_embed(ctx, "Join a voice channel first.").await?;
        return Ok(());
    };
    voice_manager(&ctx)
        .await?
        .join(guild(&ctx)?, channel_id)
        .await?;
    crate::commands::send_embed(ctx, format!("Joined <#{channel_id}>.")).await?;
    Ok(())
}

#[poise::command(prefix_command, aliases("disconnect"), category = "Music")]
pub async fn leave(ctx: Context<'_>) -> Result<(), Error> {
    voice_manager(&ctx).await?.leave(guild(&ctx)?).await?;
    sqlx::query("DELETE FROM music_queue WHERE guild_id = ?")
        .bind(guild(&ctx)?.to_string())
        .execute(&ctx.data().db)
        .await?;
    crate::commands::send_embed(ctx, "Left the voice channel and cleared the queue.").await?;
    Ok(())
}

/// Play a YouTube URL or search phrase in your current voice channel.
///
/// Tunes joins your voice channel and queues the track.
/// Examples:
/// `,play never gonna give you up`
/// `,play https://www.youtube.com/watch?v=dQw4w9WgXcQ`
#[poise::command(prefix_command, aliases("p"), category = "Music")]
pub async fn play(
    ctx: Context<'_>,
    #[rest]
    #[description = "YouTube URL or search terms"]
    query: String,
) -> Result<(), Error> {
    let query = query.trim().to_owned();
    if query.is_empty() || query.chars().count() > 500 {
        crate::commands::send_embed(ctx, "Give me a URL or search phrase under 500 characters.")
            .await?;
        return Ok(());
    }
    let Some(channel_id) = user_voice_channel(&ctx).await? else {
        crate::commands::send_embed(ctx, "Join a voice channel first, then use `,play`.").await?;
        return Ok(());
    };

    let is_url = query.starts_with("https://") || query.starts_with("http://");
    let soundcloud_query = query.strip_prefix("sc:").map(str::trim);
    if soundcloud_query.is_some_and(str::is_empty) {
        crate::commands::send_embed(ctx, "Use `,play sc:artist song` to search SoundCloud.")
            .await?;
        return Ok(());
    }
    let mut used_soundcloud = soundcloud_query.is_some();
    let mut source = if let Some(query) = soundcloud_query {
        soundcloud_search(ctx.data().http_client.clone(), query)
    } else {
        youtube_source(ctx.data().http_client.clone(), &query, is_url)
    };
    let mut resolved = source.aux_metadata().await;
    if !is_url
        && !used_soundcloud
        && resolved
            .as_ref()
            .err()
            .is_some_and(|error| youtube_login_required(&error.to_string()))
    {
        used_soundcloud = true;
        source = soundcloud_search(ctx.data().http_client.clone(), &query);
        resolved = source.aux_metadata().await;
    }
    let metadata = match resolved {
        Ok(metadata) => metadata,
        Err(error) => {
            let detail = error.to_string();
            tracing::warn!(
                youtube_login_required = youtube_login_required(&detail),
                "Could not resolve requested music source"
            );
            let message = if detail.contains("could not find executable 'yt-dlp'") {
                "Music tools are missing from the host. In Bot-Hosting → Console → Shell, run `bash install-music-tools.sh`, then restart Tunes."
                    .to_owned()
            } else if youtube_login_required(&detail) {
                "YouTube requires sign-in for this host. Try a song search such as `,play sc:controlla drake` for SoundCloud, or ask the host owner to configure YouTube cookies.".to_owned()
            } else if used_soundcloud {
                "SoundCloud could not find a playable match. Try a different search or a direct audio URL.".to_owned()
            } else {
                "I couldn't resolve that source. Try another URL or search with `,play sc:artist song` for SoundCloud. The host owner can check the extractor installation.".to_owned()
            };
            crate::commands::send_embed(ctx, message).await?;
            return Ok(());
        }
    };
    let title = metadata.title.unwrap_or_else(|| query.clone());
    let duration_seconds = metadata.duration.map(|duration| duration.as_secs() as i64);
    let guild_id = guild(&ctx)?;
    let call = match voice_manager(&ctx).await?.join(guild_id, channel_id).await {
        Ok(call) => call,
        Err(error) => {
            tracing::warn!(%error, guild_id = %guild_id, "Could not connect music player to voice");
            crate::commands::send_embed(
                ctx,
                "I couldn't join that voice channel. Check my Connect and Speak permissions.",
            )
            .await?;
            return Ok(());
        }
    };
    let volume: i64 = sqlx::query_scalar(
        "SELECT COALESCE((SELECT volume FROM music_settings WHERE guild_id = ?), 100)",
    )
    .bind(guild_id.to_string())
    .fetch_one(&ctx.data().db)
    .await?;
    let handle = call.lock().await.enqueue_input(source.into()).await;
    let _ = handle.set_volume(volume as f32 / 100.0);
    let track_id = handle.uuid().to_string();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    sqlx::query(
        "INSERT OR REPLACE INTO music_queue
         (guild_id, track_id, title, source, requester_id, duration_seconds, added_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(guild_id.to_string())
    .bind(&track_id)
    .bind(&title)
    .bind(&query)
    .bind(ctx.author().id.to_string())
    .bind(duration_seconds)
    .bind(now)
    .execute(&ctx.data().db)
    .await?;
    handle.add_event(
        Event::Track(TrackEvent::End),
        QueueCleanup {
            db: ctx.data().db.clone(),
            track_id,
        },
    )?;
    crate::commands::send_embed(
        ctx,
        format!(
            "Queued **{}**{}{}",
            title.replace('@', "@\u{200B}"),
            duration_seconds
                .map(|seconds| format!(" · {}", format_duration(seconds)))
                .unwrap_or_default(),
            if used_soundcloud {
                " · SoundCloud"
            } else {
                ""
            }
        ),
    )
    .await?;
    Ok(())
}

#[poise::command(prefix_command, category = "Music")]
pub async fn queue(ctx: Context<'_>) -> Result<(), Error> {
    let Some(call) = current_call(&ctx).await? else {
        crate::commands::send_embed(ctx, "I'm not in a voice channel.").await?;
        return Ok(());
    };
    let handles = call.lock().await.queue().current_queue();
    if handles.is_empty() {
        crate::commands::send_embed(ctx, "The music queue is empty.").await?;
        return Ok(());
    }
    let mut lines = vec![format!("**Music queue · {} track(s)**", handles.len())];
    let guild_id = guild(&ctx)?;
    for (index, handle) in handles.iter().take(10).enumerate() {
        let track_id = handle.uuid().to_string();
        let row = sqlx::query(
            "SELECT title, duration_seconds FROM music_queue WHERE guild_id = ? AND track_id = ?",
        )
        .bind(guild_id.to_string())
        .bind(track_id)
        .fetch_optional(&ctx.data().db)
        .await?;
        let label = if let Some(row) = row {
            let title: String = row.try_get("title")?;
            let duration: Option<i64> = row.try_get("duration_seconds")?;
            format!(
                "{}{}",
                title.replace('@', "@\u{200B}"),
                duration
                    .map(|seconds| format!(" · {}", format_duration(seconds)))
                    .unwrap_or_default()
            )
        } else {
            "Track details unavailable".to_owned()
        };
        let state = handle.get_info().await.ok();
        let marker = if index == 0 {
            match state.as_ref().map(|state| &state.playing) {
                Some(songbird::tracks::PlayMode::Pause) => "Paused",
                _ => "Playing",
            }
        } else {
            "Queued"
        };
        lines.push(format!("**{}. {marker}:** {label}", index + 1));
    }
    if handles.len() > 10 {
        lines.push(format!("…and {} more", handles.len() - 10));
    }
    crate::commands::send_embed(ctx, lines.join("\n")).await?;
    Ok(())
}

#[poise::command(prefix_command, aliases("next"), category = "Music")]
pub async fn skip(ctx: Context<'_>) -> Result<(), Error> {
    let Some(call) = current_call(&ctx).await? else {
        crate::commands::send_embed(ctx, "I'm not in a voice channel.").await?;
        return Ok(());
    };
    if call.lock().await.queue().skip().is_err() {
        crate::commands::send_embed(ctx, "There isn't a track to skip.").await?;
    } else {
        crate::commands::send_embed(ctx, "Skipped the current track.").await?;
    }
    Ok(())
}

#[poise::command(prefix_command, category = "Music")]
pub async fn pause(ctx: Context<'_>) -> Result<(), Error> {
    let Some(call) = current_call(&ctx).await? else {
        crate::commands::send_embed(ctx, "I'm not in a voice channel.").await?;
        return Ok(());
    };
    if call.lock().await.queue().pause().is_err() {
        crate::commands::send_embed(ctx, "There isn't a track to pause.").await?;
    } else {
        crate::commands::send_embed(ctx, "Paused playback.").await?;
    }
    Ok(())
}

#[poise::command(prefix_command, category = "Music")]
pub async fn resume(ctx: Context<'_>) -> Result<(), Error> {
    let Some(call) = current_call(&ctx).await? else {
        crate::commands::send_embed(ctx, "I'm not in a voice channel.").await?;
        return Ok(());
    };
    if call.lock().await.queue().resume().is_err() {
        crate::commands::send_embed(ctx, "There isn't a track to resume.").await?;
    } else {
        crate::commands::send_embed(ctx, "Resumed playback.").await?;
    }
    Ok(())
}

#[poise::command(prefix_command, category = "Music")]
pub async fn stop(ctx: Context<'_>) -> Result<(), Error> {
    let Some(call) = current_call(&ctx).await? else {
        crate::commands::send_embed(ctx, "I'm not in a voice channel.").await?;
        return Ok(());
    };
    call.lock().await.queue().stop();
    sqlx::query("DELETE FROM music_queue WHERE guild_id = ?")
        .bind(guild(&ctx)?.to_string())
        .execute(&ctx.data().db)
        .await?;
    crate::commands::send_embed(ctx, "Stopped playback and cleared the queue.").await?;
    Ok(())
}

#[poise::command(prefix_command, category = "Music")]
pub async fn volume(
    ctx: Context<'_>,
    #[description = "Playback volume from 0 to 200 percent"] volume: i64,
) -> Result<(), Error> {
    if !(0..=200).contains(&volume) {
        crate::commands::send_embed(ctx, "Volume must be from 0 to 200.").await?;
        return Ok(());
    }
    let guild_id = guild(&ctx)?;
    sqlx::query(
        "INSERT INTO music_settings (guild_id, volume) VALUES (?, ?)
         ON CONFLICT(guild_id) DO UPDATE SET volume = excluded.volume",
    )
    .bind(guild_id.to_string())
    .bind(volume)
    .execute(&ctx.data().db)
    .await?;
    if let Some(call) = current_call(&ctx).await? {
        for handle in call.lock().await.queue().current_queue() {
            let _ = handle.set_volume(volume as f32 / 100.0);
        }
    }
    crate::commands::send_embed(ctx, format!("Set music volume to {volume}%.")).await?;
    Ok(())
}

#[poise::command(prefix_command, aliases("np"), category = "Music")]
pub async fn nowplaying(ctx: Context<'_>) -> Result<(), Error> {
    let Some(call) = current_call(&ctx).await? else {
        crate::commands::send_embed(ctx, "I'm not in a voice channel.").await?;
        return Ok(());
    };
    let Some(handle) = call.lock().await.queue().current() else {
        crate::commands::send_embed(ctx, "Nothing is playing.").await?;
        return Ok(());
    };
    let track_id = handle.uuid().to_string();
    let row = sqlx::query(
        "SELECT title, duration_seconds FROM music_queue WHERE guild_id = ? AND track_id = ?",
    )
    .bind(guild(&ctx)?.to_string())
    .bind(track_id)
    .fetch_optional(&ctx.data().db)
    .await?;
    let Some(row) = row else {
        crate::commands::send_embed(ctx, "Track information is not available.").await?;
        return Ok(());
    };
    let title: String = row.try_get("title")?;
    let duration: Option<i64> = row.try_get("duration_seconds")?;
    let state = handle.get_info().await?;
    crate::commands::send_embed(
        ctx,
        format!(
            "**Now playing:** {} · {} / {}",
            title.replace('@', "@\u{200B}"),
            format_duration(state.position.as_secs() as i64),
            duration
                .map(format_duration)
                .unwrap_or_else(|| "live".to_owned())
        ),
    )
    .await?;
    Ok(())
}

#[poise::command(prefix_command, category = "Music")]
pub async fn seek(
    ctx: Context<'_>,
    #[description = "Position in seconds"] seconds: u64,
) -> Result<(), Error> {
    let Some(call) = current_call(&ctx).await? else {
        crate::commands::send_embed(ctx, "I'm not in a voice channel.").await?;
        return Ok(());
    };
    let current = call.lock().await.queue().current();
    let Some(current) = current else {
        crate::commands::send_embed(ctx, "Nothing is playing.").await?;
        return Ok(());
    };
    match current
        .seek_async(std::time::Duration::from_secs(seconds))
        .await
    {
        Ok(_) => {
            crate::commands::send_embed(
                ctx,
                format!("Sought to {}.", format_duration(seconds as i64)),
            )
            .await?;
        }
        Err(_) => {
            crate::commands::send_embed(
                ctx,
                "This source does not support seeking to that position.",
            )
            .await?;
        }
    }
    Ok(())
}

#[poise::command(prefix_command, category = "Music")]
pub async fn repeat(
    ctx: Context<'_>,
    #[description = "Turn repeating on or off"] state: String,
) -> Result<(), Error> {
    let Some(call) = current_call(&ctx).await? else {
        crate::commands::send_embed(ctx, "I'm not in a voice channel.").await?;
        return Ok(());
    };
    let Some(current) = call.lock().await.queue().current() else {
        crate::commands::send_embed(ctx, "Nothing is playing.").await?;
        return Ok(());
    };
    match state.to_ascii_lowercase().as_str() {
        "on" | "true" => {
            current.enable_loop()?;
            crate::commands::send_embed(ctx, "Repeating the current track.").await?;
        }
        "off" | "false" => {
            current.disable_loop()?;
            crate::commands::send_embed(ctx, "Track repeat is off.").await?;
        }
        _ => {
            crate::commands::send_embed(ctx, "Use `,repeat on` or `,repeat off`.").await?;
        }
    }
    Ok(())
}

fn format_duration(seconds: i64) -> String {
    let seconds = seconds.max(0) as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

struct QueueCleanup {
    db: sqlx::SqlitePool,
    track_id: String,
}

#[async_trait::async_trait]
impl EventHandler for QueueCleanup {
    async fn act(&self, _ctx: &EventContext<'_>) -> Option<Event> {
        if let Err(error) = sqlx::query("DELETE FROM music_queue WHERE track_id = ?")
            .bind(&self.track_id)
            .execute(&self.db)
            .await
        {
            tracing::warn!(%error, track_id = %self.track_id, "Could not remove finished track from music display queue");
        }
        Some(Event::Cancel)
    }
}
