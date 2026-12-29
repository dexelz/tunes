use poise::serenity_prelude as serenity;
use rand::Rng;
use sqlx::Row;
use std::future::Future;
use std::pin::Pin;
use time::OffsetDateTime;

type EventFuture<'a> =
    Pin<Box<dyn Future<Output = Result<(), crate::commands::Error>> + Send + 'a>>;

pub fn handle<'a>(
    framework: poise::FrameworkContext<'a, crate::state::BotData, crate::commands::Error>,
    event: &'a serenity::FullEvent,
) -> EventFuture<'a> {
    Box::pin(async move {
        match event {
            serenity::FullEvent::InteractionCreate {
                interaction: serenity::Interaction::Component(component),
            } if component.data.custom_id.starts_with("tunes_help:") => {
                handle_help_menu(framework, component).await
            }
            serenity::FullEvent::InteractionCreate {
                interaction: serenity::Interaction::Component(component),
            } if component.data.custom_id.starts_with("tunes_vm:") => {
                crate::commands::voice::handle_control_interaction(framework, component).await
            }
            serenity::FullEvent::InteractionCreate {
                interaction: serenity::Interaction::Modal(modal),
            } if modal.data.custom_id.starts_with("tunes_vm:rename:") => {
                crate::commands::voice::handle_rename_modal(framework, modal).await
            }
            serenity::FullEvent::GuildCreate { guild, .. } => {
                let added = framework.user_data.guild_ids.write().await.insert(guild.id);
                if added {
                    update_streaming_presence(
                        framework.serenity_context,
                        framework.user_data.guild_ids.read().await.len(),
                    );
                }
                crate::commands::voice::initialize_guild_presence(
                    &framework.user_data.db,
                    &framework.serenity_context.http,
                    framework.bot_id(),
                    guild,
                )
                .await;
                Ok(())
            }
            serenity::FullEvent::GuildDelete { incomplete, .. } if !incomplete.unavailable => {
                let removed = framework
                    .user_data
                    .guild_ids
                    .write()
                    .await
                    .remove(&incomplete.id);
                if removed {
                    update_streaming_presence(
                        framework.serenity_context,
                        framework.user_data.guild_ids.read().await.len(),
                    );
                }
                Ok(())
            }
            serenity::FullEvent::GuildMemberAddition { new_member } => {
                if framework.user_data.member_features {
                    handle_member_join(framework, new_member).await?;
                }
                Ok(())
            }
            serenity::FullEvent::VoiceStateUpdate { old, new } => {
                crate::commands::voice::handle_voice_state(
                    &framework.user_data.db,
                    &framework.serenity_context.http,
                    framework.bot_id(),
                    old.as_ref(),
                    new,
                )
                .await;
                if new.user_id != framework.bot_id() {
                    if let Some(guild_id) = new.guild_id {
                        let event_text = match (
                            old.as_ref().and_then(|state| state.channel_id),
                            new.channel_id,
                        ) {
                            (None, Some(channel)) => {
                                Some(format!("<@{}> joined <#{}>.", new.user_id, channel))
                            }
                            (Some(previous), Some(channel)) if previous != channel => {
                                Some(format!(
                                    "<@{}> moved from <#{}> to <#{}>.",
                                    new.user_id, previous, channel
                                ))
                            }
                            (Some(channel), None) => {
                                Some(format!("<@{}> left <#{}>.", new.user_id, channel))
                            }
                            _ => None,
                        };
                        if let Some(text) = event_text {
                            crate::commands::logging::event(
                                &framework.user_data.db,
                                &framework.serenity_context.http,
                                guild_id,
                                new.channel_id
                                    .or_else(|| old.as_ref().and_then(|state| state.channel_id)),
                                text,
                            )
                            .await;
                        }
                    }
                }
                Ok(())
            }
            serenity::FullEvent::ReactionAdd { add_reaction } => {
                track_giveaway_reaction(
                    &framework.user_data.db,
                    framework.bot_id(),
                    add_reaction,
                    true,
                )
                .await?;
                return Ok(());
            }
            serenity::FullEvent::ReactionRemove { removed_reaction } => {
                track_giveaway_reaction(
                    &framework.user_data.db,
                    framework.bot_id(),
                    removed_reaction,
                    false,
                )
                .await?;
                return Ok(());
            }
            serenity::FullEvent::Message { new_message } => {
                handle_message(framework, new_message).await
            }
            serenity::FullEvent::MessageDelete {
                channel_id,
                deleted_message_id,
                guild_id: Some(guild_id),
            } => {
                crate::snipes::record_delete(*channel_id, *deleted_message_id);
                crate::commands::logging::event(
                    &framework.user_data.db,
                    &framework.serenity_context.http,
                    *guild_id,
                    Some(*channel_id),
                    format!("Message `{deleted_message_id}` was deleted in <#{channel_id}>."),
                )
                .await;
                Ok(())
            }
            serenity::FullEvent::MessageDeleteBulk {
                channel_id,
                multiple_deleted_messages_ids,
                guild_id: Some(guild_id),
            } => {
                crate::commands::logging::event(
                    &framework.user_data.db,
                    &framework.serenity_context.http,
                    *guild_id,
                    Some(*channel_id),
                    format!(
                        "{} messages were bulk deleted in <#{channel_id}>.",
                        multiple_deleted_messages_ids.len()
                    ),
                )
                .await;
                Ok(())
            }
            serenity::FullEvent::MessageUpdate {
                old_if_available,
                new: Some(message),
                ..
            } if old_if_available
                .as_ref()
                .is_none_or(|old| old.content != message.content) =>
            {
                crate::snipes::record_edit(
                    message.channel_id,
                    message.id,
                    old_if_available.as_ref().map(|old| old.content.as_str()),
                    &message.content,
                    message.author.id,
                    &message.author.name,
                    message.timestamp.unix_timestamp(),
                );
                if let Some(guild_id) = message.guild_id {
                    let before = old_if_available
                        .as_ref()
                        .map(|old| old.content.as_str())
                        .unwrap_or("unavailable");
                    crate::commands::logging::event(
                        &framework.user_data.db,
                        &framework.serenity_context.http,
                        guild_id,
                        Some(message.channel_id),
                        format!(
                            "<@{}> edited a message in <#{}>. Before: `{}` After: `{}`",
                            message.author.id,
                            message.channel_id,
                            before.chars().take(400).collect::<String>(),
                            message.content.chars().take(400).collect::<String>()
                        ),
                    )
                    .await;
                }
                Ok(())
            }
            serenity::FullEvent::ChannelCreate { channel } => {
                crate::commands::logging::event(
                    &framework.user_data.db,
                    &framework.serenity_context.http,
                    channel.guild_id,
                    Some(channel.id),
                    format!(
                        "Channel **{}** (`{}`) was created.",
                        channel.name, channel.id
                    ),
                )
                .await;
                Ok(())
            }
            serenity::FullEvent::ChannelDelete { channel, .. } => {
                crate::commands::logging::event(
                    &framework.user_data.db,
                    &framework.serenity_context.http,
                    channel.guild_id,
                    Some(channel.id),
                    format!(
                        "Channel **{}** (`{}`) was deleted.",
                        channel.name, channel.id
                    ),
                )
                .await;
                Ok(())
            }
            serenity::FullEvent::GuildBanAddition {
                guild_id,
                banned_user,
            } => {
                crate::commands::logging::event(
                    &framework.user_data.db,
                    &framework.serenity_context.http,
                    *guild_id,
                    None,
                    format!(
                        "**{}** (`{}`) was banned.",
                        banned_user.name, banned_user.id
                    ),
                )
                .await;
                Ok(())
            }
            serenity::FullEvent::GuildBanRemoval {
                guild_id,
                unbanned_user,
            } => {
                crate::commands::logging::event(
                    &framework.user_data.db,
                    &framework.serenity_context.http,
                    *guild_id,
                    None,
                    format!(
                        "**{}** (`{}`) was unbanned.",
                        unbanned_user.name, unbanned_user.id
                    ),
                )
                .await;
                Ok(())
            }
            _ => Ok(()),
        }
    })
}

async fn handle_help_menu(
    framework: poise::FrameworkContext<'_, crate::state::BotData, crate::commands::Error>,
    component: &serenity::ComponentInteraction,
) -> Result<(), crate::commands::Error> {
    let owner = component
        .data
        .custom_id
        .strip_prefix("tunes_help:")
        .and_then(|value| value.parse::<u64>().ok());
    if owner != Some(component.user.id.get()) {
        let response = serenity::CreateInteractionResponse::Message(
            serenity::CreateInteractionResponseMessage::new()
                .embed(crate::commands::themed_embed(
                    "Help menu",
                    "Only the person who opened this help menu can use it.",
                ))
                .ephemeral(true),
        );
        component
            .create_response(framework.serenity_context, response)
            .await?;
        return Ok(());
    }

    let Some(value) = (match &component.data.kind {
        serenity::ComponentInteractionDataKind::StringSelect { values } => values.first(),
        _ => None,
    }) else {
        return Ok(());
    };

    let commands = &framework.options.commands;
    let avatar = component.message.author.avatar_url();
    let banner = component.message.author.banner_url();
    let selected = if value == "home" {
        None
    } else {
        Some(value.as_str())
    };
    let embed = match selected {
        Some(category) => crate::commands::general::help_category_embed(
            commands,
            category,
            avatar.as_deref(),
            banner.as_deref(),
        ),
        None => crate::commands::general::help_home_embed(
            commands,
            crate::commands::general::help_module_count(commands),
            avatar.as_deref(),
            banner.as_deref(),
        ),
    };
    let menu = crate::commands::general::help_menu(commands, component.user.id, selected);
    let response = serenity::CreateInteractionResponse::UpdateMessage(
        serenity::CreateInteractionResponseMessage::new()
            .embed(embed)
            .components(vec![menu]),
    );
    component
        .create_response(framework.serenity_context, response)
        .await?;
    Ok(())
}

fn update_streaming_presence(ctx: &serenity::Context, server_count: usize) {
    let activity = serenity::ActivityData::streaming(
        format!(
            "in {server_count} server{}",
            if server_count == 1 { "" } else { "s" }
        ),
        "https://twitch.tv/aa",
    );
    match activity {
        Ok(activity) => ctx.set_presence(Some(activity), serenity::OnlineStatus::Online),
        Err(error) => tracing::warn!(%error, "Could not set Tunes streaming presence"),
    }
}

async fn track_giveaway_reaction(
    db: &sqlx::SqlitePool,
    bot_id: serenity::UserId,
    reaction: &serenity::Reaction,
    add: bool,
) -> Result<(), crate::commands::Error> {
    if reaction.emoji != serenity::ReactionType::Unicode("🎉".to_owned()) {
        return Ok(());
    }
    let (Some(guild_id), Some(user_id)) = (reaction.guild_id, reaction.user_id) else {
        return Ok(());
    };
    if user_id == bot_id
        || reaction
            .member
            .as_ref()
            .is_some_and(|member| member.user.bot)
    {
        return Ok(());
    }
    let now = OffsetDateTime::now_utc().unix_timestamp();
    if add {
        sqlx::query(
            "INSERT OR IGNORE INTO giveaway_entries (giveaway_id, user_id, entered_at)
             SELECT id, ?, ? FROM giveaways
             WHERE guild_id = ? AND message_id = ? AND status = 'active' AND ends_at > ?",
        )
        .bind(user_id.to_string())
        .bind(now)
        .bind(guild_id.to_string())
        .bind(reaction.message_id.to_string())
        .bind(now)
        .execute(db)
        .await?;
    } else {
        sqlx::query(
            "DELETE FROM giveaway_entries
             WHERE user_id = ? AND giveaway_id IN (
               SELECT id FROM giveaways WHERE guild_id = ? AND message_id = ? AND status = 'active'
             )",
        )
        .bind(user_id.to_string())
        .bind(guild_id.to_string())
        .bind(reaction.message_id.to_string())
        .execute(db)
        .await?;
    }
    Ok(())
}

async fn handle_message(
    framework: poise::FrameworkContext<'_, crate::state::BotData, crate::commands::Error>,
    new_message: &serenity::Message,
) -> Result<(), crate::commands::Error> {
    if new_message.author.bot {
        return Ok(());
    }
    let Some(guild_id) = new_message.guild_id else {
        return Ok(());
    };
    let guild_key = guild_id.to_string();
    let user_key = new_message.author.id.to_string();

    let auto_delete: i64 = sqlx::query_scalar(
        "SELECT EXISTS(
            SELECT 1 FROM autodelete_rules
            WHERE guild_id = ? AND channel_id = ? AND user_id = ?
        )",
    )
    .bind(&guild_key)
    .bind(new_message.channel_id.to_string())
    .bind(&user_key)
    .fetch_one(&framework.user_data.db)
    .await?;
    if auto_delete != 0 {
        if let Err(error) = new_message.delete(framework.serenity_context).await {
            tracing::warn!(%error, guild_id = %guild_id, channel_id = %new_message.channel_id, user_id = %new_message.author.id, "Could not auto-delete configured member message");
        }
        return Ok(());
    }

    let anti_invite: i64 =
        sqlx::query_scalar("SELECT anti_invite FROM guild_automations WHERE guild_id = ?")
            .bind(&guild_key)
            .fetch_optional(&framework.user_data.db)
            .await?
            .unwrap_or(0);
    let lowered = new_message.content.to_ascii_lowercase();
    if anti_invite != 0
        && (lowered.contains("discord.gg/")
            || lowered.contains("discord.com/invite/")
            || lowered.contains("discordapp.com/invite/"))
    {
        if let Err(error) = new_message.delete(framework.serenity_context).await {
            tracing::warn!(%error, guild_id = %guild_id, channel_id = %new_message.channel_id, "Could not remove a Discord invite link");
        }
        return Ok(());
    }

    if !new_message.content.starts_with(',') {
        crate::snipes::remember(new_message);
    }

    // Speaking again clears the member's AFK status.
    sqlx::query("DELETE FROM afk_status WHERE guild_id = ? AND user_id = ?")
        .bind(&guild_key)
        .bind(&user_key)
        .execute(&framework.user_data.db)
        .await?;

    // Keep one busy message from producing a large burst of AFK replies.
    for mentioned in new_message.mentions.iter().take(3) {
        let row = sqlx::query_as::<_, (String,)>(
            "SELECT reason FROM afk_status WHERE guild_id = ? AND user_id = ?",
        )
        .bind(&guild_key)
        .bind(mentioned.id.to_string())
        .fetch_optional(&framework.user_data.db)
        .await?;
        if let Some((reason,)) = row {
            let reason = reason.replace('@', "@\u{200B}");
            new_message
                .channel_id
                .send_message(
                    framework.serenity_context,
                    serenity::CreateMessage::new()
                        .embed(crate::commands::themed_embed(
                            "Member is AFK",
                            format!("**{}** is AFK: {}", mentioned.name, reason),
                        ))
                        .allowed_mentions(crate::commands::no_mentions()),
                )
                .await?;
        }
    }

    let now = OffsetDateTime::now_utc().unix_timestamp();
    let reward: i64 = rand::thread_rng().gen_range(15..=25);
    sqlx::query("INSERT OR IGNORE INTO member_levels (guild_id, user_id) VALUES (?, ?)")
        .bind(&guild_key)
        .bind(&user_key)
        .execute(&framework.user_data.db)
        .await?;
    let previous_xp: i64 =
        sqlx::query_scalar("SELECT xp FROM member_levels WHERE guild_id = ? AND user_id = ?")
            .bind(&guild_key)
            .bind(&user_key)
            .fetch_one(&framework.user_data.db)
            .await?;
    let awarded = sqlx::query(
        "UPDATE member_levels SET xp = xp + ?, last_xp_at = ?
             WHERE guild_id = ? AND user_id = ?
               AND (last_xp_at IS NULL OR last_xp_at <= ?)",
    )
    .bind(reward)
    .bind(now)
    .bind(&guild_key)
    .bind(&user_key)
    .bind(now - 60)
    .execute(&framework.user_data.db)
    .await?
    .rows_affected();
    if awarded > 0 {
        let current_xp: i64 =
            sqlx::query_scalar("SELECT xp FROM member_levels WHERE guild_id = ? AND user_id = ?")
                .bind(&guild_key)
                .bind(&user_key)
                .fetch_one(&framework.user_data.db)
                .await?;
        let old_level = level_for(previous_xp);
        let new_level = level_for(current_xp);
        if new_level > old_level {
            new_message
                .channel_id
                .send_message(
                    framework.serenity_context,
                    serenity::CreateMessage::new()
                        .embed(crate::commands::themed_embed(
                            "Level up",
                            format!(
                                "<@{}> reached level **{new_level}**!",
                                new_message.author.id
                            ),
                        ))
                        .allowed_mentions(
                            serenity::CreateAllowedMentions::new()
                                .users([new_message.author.id])
                                .everyone(false)
                                .all_roles(false),
                        ),
                )
                .await?;
        }
    }
    Ok(())
}

async fn handle_member_join(
    framework: poise::FrameworkContext<'_, crate::state::BotData, crate::commands::Error>,
    member: &serenity::Member,
) -> Result<(), crate::commands::Error> {
    let guild_id = member.guild_id;
    let row = sqlx::query(
        "SELECT autorole_id, welcome_channel_id, welcome_message, join_dm
         FROM guild_automations WHERE guild_id = ?",
    )
    .bind(guild_id.to_string())
    .fetch_optional(&framework.user_data.db)
    .await?;
    let Some(row) = row else {
        return Ok(());
    };

    let autorole_id = row.try_get::<Option<String>, _>("autorole_id")?;
    if let Some(role_id) = autorole_id.and_then(|id| id.parse::<u64>().ok()) {
        if let Err(error) = member
            .add_role(framework.serenity_context, serenity::RoleId::new(role_id))
            .await
        {
            tracing::warn!(%error, guild_id = %guild_id, user_id = %member.user.id, role_id, "Could not assign configured autorole");
        }
    }

    let server_name = framework
        .serenity_context
        .http
        .get_guild(guild_id)
        .await
        .map(|guild| guild.name)
        .unwrap_or_else(|_| "the server".to_owned());
    let mention = format!("<@{}>", member.user.id);
    if let (Some(channel_id), Some(template)) = (
        row.try_get::<Option<String>, _>("welcome_channel_id")?,
        row.try_get::<Option<String>, _>("welcome_message")?,
    ) {
        if let Ok(channel_id) = channel_id.parse::<u64>() {
            let body = template
                .replace("{user}", &mention)
                .replace("{username}", &member.user.name)
                .replace("{server}", &server_name);
            let message = crate::commands::themed_embed("Welcome", body);
            let allowed_mentions = serenity::CreateAllowedMentions::new()
                .users([member.user.id])
                .everyone(false)
                .all_roles(false);
            if let Err(error) = serenity::ChannelId::new(channel_id)
                .send_message(
                    &framework.serenity_context.http,
                    serenity::CreateMessage::new()
                        .embed(message)
                        .allowed_mentions(allowed_mentions),
                )
                .await
            {
                tracing::warn!(%error, guild_id = %guild_id, channel_id, "Could not post configured welcome message");
            }
        }
    }

    if let Some(template) = row.try_get::<Option<String>, _>("join_dm")? {
        let body = template
            .replace("{user}", &member.user.name)
            .replace("{username}", &member.user.name)
            .replace("{server}", &server_name);
        if let Err(error) = async {
            let dm = member
                .user
                .create_dm_channel(&framework.serenity_context.http)
                .await?;
            dm.send_message(
                &framework.serenity_context.http,
                serenity::CreateMessage::new()
                    .embed(crate::commands::themed_embed(
                        format!("Welcome to {server_name}"),
                        body,
                    ))
                    .allowed_mentions(crate::commands::no_mentions()),
            )
            .await
        }
        .await
        {
            tracing::debug!(%error, guild_id = %guild_id, user_id = %member.user.id, "Could not send configured join DM");
        }
    }

    Ok(())
}

pub fn level_for(xp: i64) -> i64 {
    ((xp.max(0) as f64 / 100.0).sqrt().floor()) as i64
}

pub async fn set_afk(
    ctx: crate::commands::Context<'_>,
    reason: Option<String>,
) -> Result<(), crate::commands::Error> {
    let Some(guild_id) = ctx.guild_id() else {
        crate::commands::send_embed(ctx, "Use this command in a server.").await?;
        return Ok(());
    };
    let reason = reason.unwrap_or_else(|| "AFK".to_owned());
    let reason = reason.trim();
    if reason.eq_ignore_ascii_case("off") || reason.eq_ignore_ascii_case("clear") {
        sqlx::query("DELETE FROM afk_status WHERE guild_id = ? AND user_id = ?")
            .bind(guild_id.to_string())
            .bind(ctx.author().id.to_string())
            .execute(&ctx.data().db)
            .await?;
        crate::commands::send_titled_embed(
            ctx,
            "AFK status cleared",
            "Your AFK status was cleared.",
        )
        .await?;
        return Ok(());
    }
    let reason = reason.chars().take(300).collect::<String>();
    let now = OffsetDateTime::now_utc().unix_timestamp();
    sqlx::query(
        "INSERT INTO afk_status (guild_id, user_id, reason, updated_at)
         VALUES (?, ?, ?, ?)
         ON CONFLICT(guild_id, user_id) DO UPDATE SET
           reason = excluded.reason, updated_at = excluded.updated_at",
    )
    .bind(guild_id.to_string())
    .bind(ctx.author().id.to_string())
    .bind(&reason)
    .bind(now)
    .execute(&ctx.data().db)
    .await?;
    crate::commands::send_titled_embed(
        ctx,
        "AFK status set",
        format!("You are now AFK: {}", reason.replace('@', "@\u{200B}")),
    )
    .await?;
    Ok(())
}
