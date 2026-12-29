mod commands;
mod events;
mod snipes;
mod state;

use anyhow::{Context as _, Result};
use poise::serenity_prelude as serenity;
use songbird::SerenityInit;
use std::collections::HashSet;
use std::sync::Arc;
use tracing::info;
use tracing_subscriber::EnvFilter;

fn add_deployment_tool_paths() -> Result<()> {
    let mut paths = vec![
        std::env::current_dir()?.join(".local/bin"),
        std::env::current_dir()?.join(".deno/bin"),
    ];
    if let Some(existing_path) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&existing_path));
    }
    let path = std::env::join_paths(paths).context("could not prepare PATH for music tools")?;
    std::env::set_var("PATH", path);
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let _ = dotenvy::dotenv();
    add_deployment_tool_paths()?;
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_target(false)
        .init();

    let token = std::env::var("DISCORD_TOKEN")
        .context("DISCORD_TOKEN is missing; copy .env.example to .env and set it")?;
    let database = state::connect_database().await?;
    let enable_prefix_commands = std::env::var("ENABLE_PREFIX_COMMANDS")
        .map(|value| matches!(value.to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
        .unwrap_or(true);
    let enable_member_features = std::env::var("ENABLE_MEMBER_FEATURES")
        .map(|value| matches!(value.to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
        .unwrap_or(false);
    let setup_database = database.clone();
    let setup_member_features = enable_member_features;
    let setup_http_client = reqwest::Client::builder()
        .user_agent("Tunes Discord bot")
        .build()
        .context("could not create the shared audio HTTP client")?;

    let framework = poise::Framework::builder()
        .options(poise::FrameworkOptions {
            commands: commands::all(),
            on_error: commands::handle_error,
            event_handler: events::handle,
            prefix_options: poise::PrefixFrameworkOptions {
                prefix: enable_prefix_commands.then_some(std::borrow::Cow::Borrowed(",")),
                dynamic_prefix: enable_prefix_commands.then_some(commands::dynamic_prefix),
                ..Default::default()
            },
            ..Default::default()
        })
        .setup(move |ctx, ready, framework| {
            let database = setup_database.clone();
            let http_client = setup_http_client.clone();
            Box::pin(async move {
                let server_count = ready.guilds.len();
                let guild_ids = Arc::new(tokio::sync::RwLock::new(
                    ready
                        .guilds
                        .iter()
                        .map(|guild| guild.id)
                        .collect::<HashSet<_>>(),
                ));
                let activity = serenity::ActivityData::streaming(
                    format!(
                        "in {server_count} server{}",
                        if server_count == 1 { "" } else { "s" }
                    ),
                    "https://twitch.tv/aa",
                )?;
                ctx.set_presence(Some(activity), serenity::OnlineStatus::Online);
                info!(bot = %ready.user.name, server_count, "Tunes connected to Discord");

                if let Some(guild_id) = std::env::var("DISCORD_GUILD_ID")
                    .ok()
                    .filter(|value| !value.trim().is_empty())
                {
                    let guild_id = guild_id
                        .trim()
                        .parse::<u64>()
                        .context("DISCORD_GUILD_ID must be a numeric Discord server ID")?;
                    poise::builtins::register_in_guild(
                        ctx,
                        &framework.options().commands,
                        serenity::GuildId::new(guild_id),
                    )
                    .await?;
                    info!(
                        guild_id,
                        "Registered Tunes commands in the development server"
                    );
                } else {
                    poise::builtins::register_globally(ctx, &framework.options().commands).await?;
                    info!("Registered Tunes commands globally");
                }

                Ok(state::BotData {
                    db: database,
                    http_client,
                    started_at: std::time::Instant::now(),
                    member_features: setup_member_features,
                    guild_ids,
                })
            })
        })
        .build();

    let mut intents =
        serenity::GatewayIntents::GUILDS | serenity::GatewayIntents::GUILD_VOICE_STATES;
    if enable_prefix_commands {
        intents |= serenity::GatewayIntents::GUILD_MESSAGES
            | serenity::GatewayIntents::MESSAGE_CONTENT
            | serenity::GatewayIntents::GUILD_MESSAGE_REACTIONS
            | serenity::GatewayIntents::GUILD_MODERATION;
    }
    if enable_member_features {
        intents |= serenity::GatewayIntents::GUILD_MEMBERS;
    }
    let mut client = serenity::ClientBuilder::new(token, intents)
        .framework(framework)
        .register_songbird()
        .await
        .context("could not create the Discord client")?;

    let reminder_db = database.clone();
    let reminder_http = client.http.clone();
    tokio::spawn(async move {
        commands::run_reminder_scheduler(reminder_db, reminder_http).await;
    });
    let giveaway_db = database.clone();
    let giveaway_http = client.http.clone();
    tokio::spawn(async move {
        commands::run_giveaway_scheduler(giveaway_db, giveaway_http).await;
    });
    let poll_db = database.clone();
    let poll_http = client.http.clone();
    tokio::spawn(async move {
        commands::run_poll_scheduler(poll_db, poll_http).await;
    });

    info!(
        prefix_commands = enable_prefix_commands,
        member_features = enable_member_features,
        "Starting Tunes"
    );
    if let Err(error) = client.start().await {
        if matches!(
            &error,
            serenity::Error::Gateway(serenity::GatewayError::DisallowedGatewayIntents)
        ) {
            anyhow::bail!(
                "Discord rejected a privileged Gateway intent (code 4014). ENABLE_MEMBER_FEATURES=true requests Server Members Intent; enable it in the Discord Developer Portal under your application → Bot → Privileged Gateway Intents, save, then restart Tunes. ENABLE_PREFIX_COMMANDS=true also requires Message Content Intent for prefix commands."
            );
        }
        return Err(error).context("Discord gateway stopped");
    }
    Ok(())
}
