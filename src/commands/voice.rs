use super::{Context, Error};
use poise::serenity_prelude as serenity;
use serenity::{
    ButtonStyle, CreateActionRow, CreateButton, CreateSelectMenu, CreateSelectMenuKind,
    PermissionOverwrite, PermissionOverwriteType, Permissions,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

fn voice_lock(guild_id: serenity::GuildId) -> Arc<tokio::sync::Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<serenity::GuildId, Arc<tokio::sync::Mutex<()>>>>> =
        OnceLock::new();
    LOCKS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .entry(guild_id)
        .or_default()
        .clone()
}

fn require_guild(ctx: &Context<'_>) -> Result<serenity::GuildId, Error> {
    ctx.guild_id()
        .ok_or_else(|| Box::new(std::io::Error::other("Use this command in a server")) as Error)
}

#[poise::command(
    prefix_command,
    subcommands(
        "vm_setup",
        "vm_reset",
        "vm_hubs",
        "vm_myname",
        "vm_lock",
        "vm_unlock",
        "vm_hide",
        "vm_reveal",
        "vm_claim",
        "vm_info",
        "vm_delete",
        "vm_rename",
        "vm_limit",
        "vm_permit",
        "vm_reject",
        "vm_bitrate",
        "vm_region",
        "vm_drag"
    ),
    subcommand_required,
    category = "Voice"
)]
pub async fn voicemaster(_ctx: Context<'_>) -> Result<(), Error> {
    Ok(())
}

fn control_panel() -> (serenity::CreateEmbed, Vec<CreateActionRow>) {
    let buttons = |items: &[(&str, &str)]| {
        items
            .iter()
            .map(|(action, icon)| {
                CreateButton::new(format!("tunes_vm:{action}"))
                    .emoji(serenity::ReactionType::Unicode((*icon).to_owned()))
                    .style(ButtonStyle::Secondary)
            })
            .collect::<Vec<_>>()
    };
    let kick = CreateSelectMenu::new(
        "tunes_vm:kick",
        CreateSelectMenuKind::User {
            default_users: None,
        },
    )
    .placeholder("Choose someone to kick from your room")
    .min_values(1)
    .max_values(1);
    let permit = CreateSelectMenu::new(
        "tunes_vm:permit",
        CreateSelectMenuKind::User {
            default_users: None,
        },
    )
    .placeholder("Choose someone to permit into your room")
    .min_values(1)
    .max_values(1);
    let embed = serenity::CreateEmbed::new()
        .title("VoiceMaster Interface")
        .description("Join **Join to Create** to get your own room. Manage it with the buttons below.\n\n**Button usage**\n🔒 Lock · 🔓 Unlock\n👻 Hide · 👁️ Reveal\n✏️ Rename · 👑 Claim if the owner left\n➕ Increase limit · ➖ Decrease limit\n🗑️ Delete room · 📄 View room info\n\nUse the menus to kick or permit a member. Empty rooms are deleted automatically.")
        .color((0, 0, 0));
    (
        embed,
        vec![
            CreateActionRow::Buttons(buttons(&[
                ("lock", "🔒"),
                ("unlock", "🔓"),
                ("hide", "👻"),
                ("reveal", "👁️"),
                ("rename", "✏️"),
            ])),
            CreateActionRow::Buttons(buttons(&[
                ("claim", "👑"),
                ("increase", "➕"),
                ("decrease", "➖"),
                ("delete", "🗑️"),
                ("info", "📄"),
            ])),
            CreateActionRow::SelectMenu(kick),
            CreateActionRow::SelectMenu(permit),
        ],
    )
}

async fn create_control_channel(
    ctx: Context<'_>,
    guild_id: serenity::GuildId,
    category_id: serenity::ChannelId,
) -> Result<serenity::GuildChannel, Error> {
    let everyone = PermissionOverwrite {
        allow: Permissions::VIEW_CHANNEL | Permissions::READ_MESSAGE_HISTORY,
        deny: Permissions::SEND_MESSAGES,
        kind: PermissionOverwriteType::Role(guild_id.everyone_role()),
    };
    // @everyone can read the panel but cannot post. Discord administrators bypass
    // channel overwrites, so this leaves writing to admins and the bot only.
    let overwrites = vec![
        everyone,
        PermissionOverwrite {
            allow: Permissions::VIEW_CHANNEL
                | Permissions::SEND_MESSAGES
                | Permissions::EMBED_LINKS
                | Permissions::READ_MESSAGE_HISTORY,
            deny: Permissions::empty(),
            kind: PermissionOverwriteType::Member(ctx.framework().bot_id()),
        },
    ];
    Ok(guild_id
        .create_channel(
            ctx.http(),
            serenity::CreateChannel::new("interface")
                .kind(serenity::ChannelType::Text)
                .category(category_id)
                .topic("Voice room control panel. Regular members use the buttons; administrators can post here.")
                .permissions(overwrites),
        )
        .await?)
}

async fn send_control_panel(
    http: &serenity::Http,
    channel_id: serenity::ChannelId,
) -> Result<serenity::Message, Error> {
    let (embed, components) = control_panel();
    Ok(channel_id
        .send_message(
            http,
            serenity::CreateMessage::new()
                .embed(embed)
                .components(components)
                .allowed_mentions(crate::commands::no_mentions()),
        )
        .await?)
}

async fn refresh_control_panel(
    db: &sqlx::SqlitePool,
    http: &serenity::Http,
    guild_id: serenity::GuildId,
) {
    let row = sqlx::query_as::<_, (String, Option<String>, Option<String>)>(
        "SELECT category_id, control_channel_id, control_message_id FROM voice_master_hubs WHERE guild_id = ?",
    )
    .bind(guild_id.to_string())
    .fetch_optional(db)
    .await;
    let Ok(Some((category, control, message))) = row else {
        return;
    };
    for (id, old_name, new_name) in [
        (Some(category), "Tunes Voice", "VoiceMaster"),
        (control.clone(), "ctrl", "interface"),
    ] {
        let Some(id) = id.and_then(|id| id.parse::<u64>().ok()) else {
            continue;
        };
        let channel_id = serenity::ChannelId::new(id);
        if let Ok(channel) = channel_id.to_channel(http).await {
            if channel
                .guild()
                .is_some_and(|channel| channel.name == old_name)
            {
                if let Err(error) = channel_id
                    .edit(http, serenity::EditChannel::new().name(new_name))
                    .await
                {
                    tracing::warn!(%error, %channel_id, "Could not update VoiceMaster channel name");
                }
            }
        }
    }
    if let (Some(channel), Some(message)) = (
        control.and_then(|id| id.parse::<u64>().ok()),
        message.and_then(|id| id.parse::<u64>().ok()),
    ) {
        let (embed, components) = control_panel();
        if let Err(error) = serenity::ChannelId::new(channel)
            .edit_message(
                http,
                serenity::MessageId::new(message),
                serenity::EditMessage::new()
                    .embed(embed)
                    .components(components),
            )
            .await
        {
            tracing::warn!(%error, guild_id = %guild_id, "Could not refresh VoiceMaster panel");
        }
    }
}

#[poise::command(
    prefix_command,
    rename = "setup",
    required_permissions = "MANAGE_GUILD",
    required_bot_permissions = "MANAGE_CHANNELS | MANAGE_ROLES | MOVE_MEMBERS"
)]
async fn vm_setup(ctx: Context<'_>) -> Result<(), Error> {
    let guild_id = require_guild(&ctx)?;
    let existing = sqlx::query_as::<_, (String, String, Option<String>, Option<String>)>(
        "SELECT category_id, hub_channel_id, control_channel_id, control_message_id
         FROM voice_master_hubs WHERE guild_id = ?",
    )
    .bind(guild_id.to_string())
    .fetch_optional(&ctx.data().db)
    .await?;
    if let Some((category, hub, saved_control_channel, saved_control_message)) = existing {
        let category_id = serenity::ChannelId::new(category.parse::<u64>()?);
        let hub_id = serenity::ChannelId::new(hub.parse::<u64>()?);
        if category_id.to_channel(ctx.http()).await.is_err()
            || hub_id.to_channel(ctx.http()).await.is_err()
        {
            crate::commands::send_embed(
                ctx,
                "The saved VoiceMaster category or join-to-create channel was deleted. Run `,voicemaster reset`, then `,voicemaster setup` to rebuild it.",
            )
            .await?;
            return Ok(());
        }
        let control_channel = match saved_control_channel
            .as_deref()
            .and_then(|id| id.parse::<u64>().ok())
        {
            Some(id) => {
                let id = serenity::ChannelId::new(id);
                if id.to_channel(ctx.http()).await.is_ok() {
                    id
                } else {
                    create_control_channel(ctx, guild_id, category_id).await?.id
                }
            }
            None => create_control_channel(ctx, guild_id, category_id).await?.id,
        };
        let control_channel_key = control_channel.to_string();
        let panel_id = match saved_control_message
            .as_deref()
            .and_then(|id| id.parse::<u64>().ok())
        {
            Some(id)
                if saved_control_channel.as_deref() == Some(control_channel_key.as_str())
                    && control_channel
                        .message(ctx.http(), serenity::MessageId::new(id))
                        .await
                        .is_ok() =>
            {
                serenity::MessageId::new(id)
            }
            _ => send_control_panel(ctx.http(), control_channel).await?.id,
        };
        sqlx::query(
            "UPDATE voice_master_hubs SET control_channel_id = ?, control_message_id = ?
             WHERE guild_id = ?",
        )
        .bind(control_channel.to_string())
        .bind(panel_id.to_string())
        .bind(guild_id.to_string())
        .execute(&ctx.data().db)
        .await?;
        refresh_control_panel(&ctx.data().db, ctx.http(), guild_id).await;
        crate::commands::send_embed(
            ctx,
            format!("VoiceMaster is ready. Join <#{hub_id}> to create your room, then use the buttons in <#{control_channel}>."),
        )
        .await?;
        return Ok(());
    }

    let category = guild_id
        .create_channel(
            ctx.http(),
            serenity::CreateChannel::new("VoiceMaster").kind(serenity::ChannelType::Category),
        )
        .await?;

    let control = match create_control_channel(ctx, guild_id, category.id).await {
        Ok(channel) => channel,
        Err(error) => {
            let _ = category.delete(ctx.http()).await;
            return Err(error);
        }
    };
    let hub = match guild_id
        .create_channel(
            ctx.http(),
            serenity::CreateChannel::new("Join to Create")
                .kind(serenity::ChannelType::Voice)
                .category(category.id),
        )
        .await
    {
        Ok(channel) => channel,
        Err(error) => {
            let _ = control.delete(ctx.http()).await;
            let _ = category.delete(ctx.http()).await;
            return Err(error.into());
        }
    };
    let panel = match send_control_panel(ctx.http(), control.id).await {
        Ok(message) => message,
        Err(error) => {
            let _ = hub.delete(ctx.http()).await;
            let _ = control.delete(ctx.http()).await;
            let _ = category.delete(ctx.http()).await;
            return Err(error);
        }
    };
    if let Err(error) = sqlx::query(
        "INSERT INTO voice_master_hubs
         (guild_id, category_id, hub_channel_id, control_channel_id, control_message_id)
         VALUES (?, ?, ?, ?, ?)",
    )
    .bind(guild_id.to_string())
    .bind(category.id.to_string())
    .bind(hub.id.to_string())
    .bind(control.id.to_string())
    .bind(panel.id.to_string())
    .execute(&ctx.data().db)
    .await
    {
        let _ = hub.delete(ctx.http()).await;
        let _ = control.delete(ctx.http()).await;
        let _ = category.delete(ctx.http()).await;
        return Err(error.into());
    }
    crate::commands::send_embed(ctx, format!(
        "VoiceMaster is ready. Join <#{}> to create a private temporary room, then use the buttons in <#{}> to lock, hide, kick, and permit members. Only administrators can write in the control channel.",
        hub.id, control.id
    ))
    .await?;
    Ok(())
}

#[poise::command(
    prefix_command,
    rename = "reset",
    required_permissions = "MANAGE_GUILD",
    required_bot_permissions = "MANAGE_CHANNELS"
)]
async fn vm_reset(ctx: Context<'_>) -> Result<(), Error> {
    let guild_id = require_guild(&ctx)?;
    let hub = sqlx::query_as::<_, (String, String, Option<String>)>(
        "SELECT category_id, hub_channel_id, control_channel_id
         FROM voice_master_hubs WHERE guild_id = ?",
    )
    .bind(guild_id.to_string())
    .fetch_optional(&ctx.data().db)
    .await?;
    let Some((category_id, hub_id, control_channel_id)) = hub else {
        crate::commands::send_embed(ctx, "VoiceMaster is not set up in this server.").await?;
        return Ok(());
    };
    sqlx::query(
        "DELETE FROM voice_presence WHERE guild_id = ? AND channel_id IN (
           SELECT channel_id FROM voice_rooms WHERE guild_id = ?
         )",
    )
    .bind(guild_id.to_string())
    .bind(guild_id.to_string())
    .execute(&ctx.data().db)
    .await?;
    sqlx::query("DELETE FROM voice_presence WHERE guild_id = ? AND channel_id = ?")
        .bind(guild_id.to_string())
        .bind(&hub_id)
        .execute(&ctx.data().db)
        .await?;
    let rooms =
        sqlx::query_scalar::<_, String>("SELECT channel_id FROM voice_rooms WHERE guild_id = ?")
            .bind(guild_id.to_string())
            .fetch_all(&ctx.data().db)
            .await?;
    let channels = rooms
        .into_iter()
        .chain([hub_id])
        .chain(control_channel_id)
        .chain([category_id]);
    for channel in channels {
        if let Ok(id) = channel.parse::<u64>() {
            let _ = serenity::ChannelId::new(id).delete(ctx.http()).await;
        }
    }
    sqlx::query("DELETE FROM voice_master_hubs WHERE guild_id = ?")
        .bind(guild_id.to_string())
        .execute(&ctx.data().db)
        .await?;
    sqlx::query("DELETE FROM voice_rooms WHERE guild_id = ?")
        .bind(guild_id.to_string())
        .execute(&ctx.data().db)
        .await?;
    sqlx::query("DELETE FROM voice_names WHERE guild_id = ?")
        .bind(guild_id.to_string())
        .execute(&ctx.data().db)
        .await?;
    crate::commands::send_clean_result(
        ctx,
        "Removed the VoiceMaster hub, its temporary rooms, and saved room names.",
    )
    .await?;
    Ok(())
}

#[poise::command(prefix_command, rename = "hubs")]
async fn vm_hubs(ctx: Context<'_>) -> Result<(), Error> {
    let guild_id = require_guild(&ctx)?;
    let row = sqlx::query_as::<_, (String, String, Option<String>)>(
        "SELECT category_id, hub_channel_id, control_channel_id
         FROM voice_master_hubs WHERE guild_id = ?",
    )
    .bind(guild_id.to_string())
    .fetch_optional(&ctx.data().db)
    .await?;
    match row {
        Some((category, hub, control)) => {
            crate::commands::send_embed(
                ctx,
                format!(
                    "Join-to-create hub: <#{hub}> · controls: {} · category: <#{category}>",
                    control
                        .map(|id| format!("<#{id}>"))
                        .unwrap_or_else(|| "not set up".to_owned())
                ),
            )
            .await?
        }
        None => crate::commands::send_embed(
            ctx,
            "No VoiceMaster hub is configured. Ask a server manager to run `,voicemaster setup`.",
        )
        .await?,
    };
    Ok(())
}

#[poise::command(prefix_command, rename = "myname")]
async fn vm_myname(
    ctx: Context<'_>,
    #[rest]
    #[description = "Room name template with {user}, or reset"]
    template: Option<String>,
) -> Result<(), Error> {
    let guild_id = require_guild(&ctx)?;
    let Some(template) = template else {
        let current = sqlx::query_scalar::<_, String>(
            "SELECT template FROM voice_names WHERE guild_id = ? AND user_id = ?",
        )
        .bind(guild_id.to_string())
        .bind(ctx.author().id.to_string())
        .fetch_optional(&ctx.data().db)
        .await?;
        crate::commands::send_embed(ctx, format!(
            "Your room template: `{}`. Set one with `,voicemaster myname <template>` or clear it with `reset`.",
            current.unwrap_or_else(|| "{user}'s room".to_owned())
        )).await?;
        return Ok(());
    };
    if template.trim().eq_ignore_ascii_case("reset") {
        sqlx::query("DELETE FROM voice_names WHERE guild_id = ? AND user_id = ?")
            .bind(guild_id.to_string())
            .bind(ctx.author().id.to_string())
            .execute(&ctx.data().db)
            .await?;
        crate::commands::send_embed(ctx, "Your room name template was reset.").await?;
        return Ok(());
    }
    let template = template.trim();
    if template.is_empty() || template.chars().count() > 80 {
        crate::commands::send_embed(ctx, "Room name templates must contain 1 to 80 characters.")
            .await?;
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO voice_names (guild_id, user_id, template) VALUES (?, ?, ?)
         ON CONFLICT(guild_id, user_id) DO UPDATE SET template = excluded.template",
    )
    .bind(guild_id.to_string())
    .bind(ctx.author().id.to_string())
    .bind(template)
    .execute(&ctx.data().db)
    .await?;
    crate::commands::send_embed(
        ctx,
        "Saved your room template. Use `{user}` where your name should appear.",
    )
    .await?;
    Ok(())
}

#[derive(Clone)]
struct OwnedRoom {
    guild_id: serenity::GuildId,
    channel_id: serenity::ChannelId,
    owner_id: serenity::UserId,
}

async fn room_for_user(
    db: &sqlx::SqlitePool,
    guild_id: serenity::GuildId,
    user_id: serenity::UserId,
) -> Result<Option<OwnedRoom>, Error> {
    let row = sqlx::query_as::<_, (String, String)>(
        "SELECT presence.channel_id, room.owner_id
         FROM voice_presence AS presence
         JOIN voice_rooms AS room ON room.channel_id = presence.channel_id
         WHERE presence.guild_id = ? AND presence.user_id = ?",
    )
    .bind(guild_id.to_string())
    .bind(user_id.to_string())
    .fetch_optional(db)
    .await?;
    row.map(|(channel, owner)| {
        Ok(OwnedRoom {
            guild_id,
            channel_id: serenity::ChannelId::new(channel.parse::<u64>()?),
            owner_id: serenity::UserId::new(owner.parse::<u64>()?),
        })
    })
    .transpose()
}

async fn current_room(ctx: &Context<'_>) -> Result<OwnedRoom, Error> {
    let guild_id = require_guild(ctx)?;
    let Some(room) = room_for_user(&ctx.data().db, guild_id, ctx.author().id).await? else {
        return Err(std::io::Error::other("Join your temporary room first").into());
    };
    Ok(room)
}

async fn owned_room(ctx: &Context<'_>) -> Result<OwnedRoom, Error> {
    let room = current_room(ctx).await?;
    if room.owner_id != ctx.author().id {
        return Err(std::io::Error::other("Only the room owner can use this control").into());
    }
    Ok(room)
}

async fn set_everyone_permission(
    http: &serenity::Http,
    room: &OwnedRoom,
    actor_id: serenity::UserId,
    permission: serenity::Permissions,
    set: bool,
) -> Result<(), Error> {
    let channel = room
        .channel_id
        .to_channel(http)
        .await?
        .guild()
        .ok_or_else(|| std::io::Error::other("That room is not a guild voice channel"))?;
    let everyone = room.guild_id.everyone_role();
    let existing = channel.permission_overwrites.into_iter().find(|overwrite| {
        matches!(overwrite.kind, serenity::PermissionOverwriteType::Role(role) if role == everyone)
    });
    let mut overwrite = existing.unwrap_or(serenity::PermissionOverwrite {
        allow: serenity::Permissions::empty(),
        deny: serenity::Permissions::empty(),
        kind: serenity::PermissionOverwriteType::Role(everyone),
    });
    if set {
        overwrite.deny.insert(permission);
        overwrite.allow.remove(permission);
    } else {
        overwrite.deny.remove(permission);
        overwrite.allow.remove(permission);
    }
    if overwrite.allow.is_empty() && overwrite.deny.is_empty() {
        room.channel_id
            .delete_permission(http, serenity::PermissionOverwriteType::Role(everyone))
            .await?;
    } else {
        room.channel_id.create_permission(http, overwrite).await?;
    }
    if set {
        room.channel_id
            .create_permission(
                http,
                serenity::PermissionOverwrite {
                    allow: serenity::Permissions::VIEW_CHANNEL | serenity::Permissions::CONNECT,
                    deny: serenity::Permissions::empty(),
                    kind: serenity::PermissionOverwriteType::Member(actor_id),
                },
            )
            .await?;
    }
    Ok(())
}

async fn everyone_overwrite(
    ctx: &Context<'_>,
    permission: serenity::Permissions,
    set: bool,
) -> Result<(), Error> {
    let room = owned_room(ctx).await?;
    set_everyone_permission(ctx.http(), &room, ctx.author().id, permission, set).await?;
    let operation = match (permission, set) {
        (serenity::Permissions::CONNECT, true) => "Locked your voice room.",
        (serenity::Permissions::CONNECT, false) => "Unlocked your voice room.",
        (serenity::Permissions::VIEW_CHANNEL, true) => "Hid your voice room.",
        _ => "Made your voice room visible.",
    };
    crate::commands::send_embed(*ctx, operation).await?;
    Ok(())
}

#[poise::command(prefix_command, rename = "lock")]
async fn vm_lock(ctx: Context<'_>) -> Result<(), Error> {
    everyone_overwrite(&ctx, serenity::Permissions::CONNECT, true).await
}
#[poise::command(prefix_command, rename = "unlock")]
async fn vm_unlock(ctx: Context<'_>) -> Result<(), Error> {
    everyone_overwrite(&ctx, serenity::Permissions::CONNECT, false).await
}
#[poise::command(prefix_command, rename = "hide")]
async fn vm_hide(ctx: Context<'_>) -> Result<(), Error> {
    everyone_overwrite(&ctx, serenity::Permissions::VIEW_CHANNEL, true).await
}
#[poise::command(prefix_command, rename = "reveal")]
async fn vm_reveal(ctx: Context<'_>) -> Result<(), Error> {
    everyone_overwrite(&ctx, serenity::Permissions::VIEW_CHANNEL, false).await
}

#[poise::command(prefix_command, rename = "claim")]
async fn vm_claim(ctx: Context<'_>) -> Result<(), Error> {
    let room = current_room(&ctx).await?;
    let owner_is_here: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM voice_presence WHERE guild_id = ? AND channel_id = ? AND user_id = ?",
    )
    .bind(room.guild_id.to_string())
    .bind(room.channel_id.to_string())
    .bind(room.owner_id.to_string())
    .fetch_one(&ctx.data().db)
    .await?;
    if owner_is_here > 0 {
        crate::commands::send_embed(ctx, "The current room owner is still in the channel.").await?;
        return Ok(());
    }
    sqlx::query("UPDATE voice_rooms SET owner_id = ? WHERE channel_id = ?")
        .bind(ctx.author().id.to_string())
        .bind(room.channel_id.to_string())
        .execute(&ctx.data().db)
        .await?;
    crate::commands::send_embed(ctx, "You are now the owner of this temporary room.").await?;
    Ok(())
}

#[poise::command(prefix_command, rename = "info")]
async fn vm_info(ctx: Context<'_>) -> Result<(), Error> {
    let room = current_room(&ctx).await?;
    let members: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM voice_presence WHERE guild_id = ? AND channel_id = ?",
    )
    .bind(room.guild_id.to_string())
    .bind(room.channel_id.to_string())
    .fetch_one(&ctx.data().db)
    .await?;
    crate::commands::send_embed(
        ctx,
        format!(
            "Room <#{}> · owner <@{}> · {members} tracked member(s)",
            room.channel_id, room.owner_id
        ),
    )
    .await?;
    Ok(())
}

#[poise::command(prefix_command, rename = "delete")]
async fn vm_delete(ctx: Context<'_>) -> Result<(), Error> {
    let room = owned_room(&ctx).await?;
    room.channel_id.delete(ctx.http()).await?;
    sqlx::query("DELETE FROM voice_rooms WHERE channel_id = ?")
        .bind(room.channel_id.to_string())
        .execute(&ctx.data().db)
        .await?;
    sqlx::query("DELETE FROM voice_presence WHERE guild_id = ? AND channel_id = ?")
        .bind(room.guild_id.to_string())
        .bind(room.channel_id.to_string())
        .execute(&ctx.data().db)
        .await?;
    crate::commands::send_embed(ctx, "Deleted your temporary room.").await?;
    Ok(())
}

#[poise::command(prefix_command, rename = "rename")]
async fn vm_rename(
    ctx: Context<'_>,
    #[rest]
    #[description = "New room name"]
    name: String,
) -> Result<(), Error> {
    let room = owned_room(&ctx).await?;
    let name = name.trim();
    if !(2..=100).contains(&name.chars().count()) {
        crate::commands::send_embed(ctx, "Room names must contain 2 to 100 characters.").await?;
        return Ok(());
    }
    room.channel_id
        .edit(ctx.http(), serenity::EditChannel::new().name(name))
        .await?;
    crate::commands::send_embed(ctx, format!("Renamed your room to **{name}**.")).await?;
    Ok(())
}

#[poise::command(prefix_command, rename = "limit")]
async fn vm_limit(
    ctx: Context<'_>,
    #[description = "Maximum members, from 0 to 99; 0 means no limit"] limit: u32,
) -> Result<(), Error> {
    if limit > 99 {
        crate::commands::send_embed(ctx, "Room limits must be from 0 to 99.").await?;
        return Ok(());
    }
    let room = owned_room(&ctx).await?;
    room.channel_id
        .edit(ctx.http(), serenity::EditChannel::new().user_limit(limit))
        .await?;
    crate::commands::send_embed(
        ctx,
        if limit == 0 {
            "Removed the user limit from your room.".to_owned()
        } else {
            format!("Set your room limit to {limit} members.")
        },
    )
    .await?;
    Ok(())
}

async fn member_access(ctx: Context<'_>, user: serenity::User, allow: bool) -> Result<(), Error> {
    let room = owned_room(&ctx).await?;
    if user.id == ctx.author().id {
        crate::commands::send_embed(ctx, "You cannot change access for yourself.").await?;
        return Ok(());
    }
    set_member_access(ctx.http(), &ctx.data().db, &room, user.id, allow).await?;
    crate::commands::send_embed(
        ctx,
        if allow {
            format!("Allowed **{}** into your room.", user.name)
        } else {
            format!("Rejected **{}** from your room.", user.name)
        },
    )
    .await?;
    Ok(())
}

async fn set_member_access(
    http: &serenity::Http,
    db: &sqlx::SqlitePool,
    room: &OwnedRoom,
    user_id: serenity::UserId,
    allow: bool,
) -> Result<(), Error> {
    let overwrite = serenity::PermissionOverwrite {
        allow: if allow {
            serenity::Permissions::VIEW_CHANNEL | serenity::Permissions::CONNECT
        } else {
            serenity::Permissions::empty()
        },
        deny: if allow {
            serenity::Permissions::empty()
        } else {
            serenity::Permissions::VIEW_CHANNEL | serenity::Permissions::CONNECT
        },
        kind: serenity::PermissionOverwriteType::Member(user_id),
    };
    room.channel_id.create_permission(http, overwrite).await?;
    if !allow {
        let present: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM voice_presence WHERE guild_id = ? AND channel_id = ? AND user_id = ?",
        )
        .bind(room.guild_id.to_string())
        .bind(room.channel_id.to_string())
        .bind(user_id.to_string())
        .fetch_one(db)
        .await?;
        if present > 0 {
            room.guild_id
                .edit_member(
                    http,
                    user_id,
                    serenity::EditMember::new().disconnect_member(),
                )
                .await?;
        }
    }
    Ok(())
}

async fn respond_control(
    ctx: &serenity::Context,
    component: &serenity::ComponentInteraction,
    description: impl Into<String>,
) -> Result<(), Error> {
    component
        .create_response(
            ctx,
            serenity::CreateInteractionResponse::Message(
                serenity::CreateInteractionResponseMessage::new()
                    .embed(crate::commands::themed_embed("Voice room", description))
                    .ephemeral(true),
            ),
        )
        .await?;
    Ok(())
}

/// Route the persistent controls posted in the server's locked `#ctrl` channel.
pub async fn handle_control_interaction(
    framework: poise::FrameworkContext<'_, crate::state::BotData, Error>,
    component: &serenity::ComponentInteraction,
) -> Result<(), Error> {
    let Some(guild_id) = component.guild_id else {
        return respond_control(
            framework.serenity_context,
            component,
            "Use this panel in a server.",
        )
        .await;
    };
    let configured = sqlx::query_as::<_, (Option<String>, Option<String>)>(
        "SELECT control_channel_id, control_message_id
         FROM voice_master_hubs WHERE guild_id = ?",
    )
    .bind(guild_id.to_string())
    .fetch_optional(&framework.user_data.db)
    .await?;
    let Some((Some(channel_id), Some(message_id))) = configured else {
        return respond_control(
            framework.serenity_context,
            component,
            "This VoiceMaster panel is no longer configured.",
        )
        .await;
    };
    if channel_id != component.channel_id.to_string()
        || message_id != component.message.id.to_string()
    {
        return respond_control(
            framework.serenity_context,
            component,
            "This is not the active VoiceMaster control panel.",
        )
        .await;
    }

    let Some(room) = room_for_user(&framework.user_data.db, guild_id, component.user.id).await?
    else {
        return respond_control(
            framework.serenity_context,
            component,
            "Join the VoiceMaster hub and enter the temporary room you own before using these controls.",
        )
        .await;
    };
    let action = component
        .data
        .custom_id
        .strip_prefix("tunes_vm:")
        .unwrap_or_default();
    if room.owner_id != component.user.id && !matches!(action, "claim" | "info") {
        return respond_control(
            framework.serenity_context,
            component,
            "Only the owner of their temporary room can use these controls.",
        )
        .await;
    }

    if action == "rename" {
        let modal = serenity::CreateModal::new(
            format!("tunes_vm:rename:{}", room.channel_id),
            "Rename your room",
        )
        .components(vec![CreateActionRow::InputText(
            serenity::CreateInputText::new(serenity::InputTextStyle::Short, "Room name", "name")
                .min_length(2)
                .max_length(100)
                .placeholder("Enter a new room name"),
        )]);
        component
            .create_response(
                framework.serenity_context,
                serenity::CreateInteractionResponse::Modal(modal),
            )
            .await?;
        return Ok(());
    }
    let target_id = if matches!(action, "kick" | "permit") {
        let Some(target_id) = (match &component.data.kind {
            serenity::ComponentInteractionDataKind::UserSelect { values } => {
                values.first().copied()
            }
            _ => None,
        }) else {
            return respond_control(
                framework.serenity_context,
                component,
                "Select one member from the menu.",
            )
            .await;
        };
        if target_id == component.user.id {
            return respond_control(
                framework.serenity_context,
                component,
                "Choose another member.",
            )
            .await;
        }
        Some(target_id)
    } else {
        None
    };

    component
        .create_response(
            framework.serenity_context,
            serenity::CreateInteractionResponse::Defer(
                serenity::CreateInteractionResponseMessage::new().ephemeral(true),
            ),
        )
        .await?;
    let outcome: Result<String, Error> = async {
        let description = match action {
            "lock" => {
                set_everyone_permission(
                    &framework.serenity_context.http,
                    &room,
                    component.user.id,
                    Permissions::CONNECT,
                    true,
                )
                .await?;
                "Locked your voice room.".to_owned()
            }
            "unlock" => {
                set_everyone_permission(
                    &framework.serenity_context.http,
                    &room,
                    component.user.id,
                    Permissions::CONNECT,
                    false,
                )
                .await?;
                "Unlocked your voice room.".to_owned()
            }
            "hide" => {
                set_everyone_permission(
                    &framework.serenity_context.http,
                    &room,
                    component.user.id,
                    Permissions::VIEW_CHANNEL,
                    true,
                )
                .await?;
                "Hid your voice room from other members.".to_owned()
            }
            "reveal" => {
                set_everyone_permission(
                    &framework.serenity_context.http,
                    &room,
                    component.user.id,
                    Permissions::VIEW_CHANNEL,
                    false,
                )
                .await?;
                "Made your voice room visible again.".to_owned()
            }
            "kick" => {
                let target_id = target_id.expect("target was checked before deferring");
                let target_room =
                    room_for_user(&framework.user_data.db, guild_id, target_id).await?;
                if target_room.as_ref().map(|target| target.channel_id) != Some(room.channel_id) {
                    return Ok("That member is not in your temporary room.".to_owned());
                }
                guild_id
                    .edit_member(
                        &framework.serenity_context.http,
                        target_id,
                        serenity::EditMember::new().disconnect_member(),
                    )
                    .await?;
                format!("Disconnected <@{target_id}> from your room.")
            }
            "permit" => {
                let target_id = target_id.expect("target was checked before deferring");
                set_member_access(
                    &framework.serenity_context.http,
                    &framework.user_data.db,
                    &room,
                    target_id,
                    true,
                )
                .await?;
                format!("Allowed <@{target_id}> to join your room.")
            }
            "claim" => {
                let owner_present: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM voice_presence WHERE guild_id = ? AND channel_id = ? AND user_id = ?",
                )
                .bind(guild_id.to_string())
                .bind(room.channel_id.to_string())
                .bind(room.owner_id.to_string())
                .fetch_one(&framework.user_data.db)
                .await?;
                if owner_present > 0 {
                    "The current owner is still in the room.".to_owned()
                } else {
                    sqlx::query("UPDATE voice_rooms SET owner_id = ? WHERE guild_id = ? AND channel_id = ?")
                        .bind(component.user.id.to_string())
                        .bind(guild_id.to_string())
                        .bind(room.channel_id.to_string())
                        .execute(&framework.user_data.db)
                        .await?;
                    "You are now the room owner.".to_owned()
                }
            }
            "increase" | "decrease" => {
                let channel = room.channel_id.to_channel(&framework.serenity_context.http).await?
                    .guild().ok_or_else(|| std::io::Error::other("Room is not a guild channel"))?;
                let current = channel.user_limit.unwrap_or(0);
                let limit = if action == "increase" {
                    current.saturating_add(1).min(99)
                } else {
                    current.saturating_sub(1)
                };
                room.channel_id.edit(&framework.serenity_context.http, serenity::EditChannel::new().user_limit(limit)).await?;
                if limit == 0 { "Removed the room limit.".to_owned() } else { format!("Room limit set to {limit}.") }
            }
            "delete" => {
                room.channel_id.delete(&framework.serenity_context.http).await?;
                clear_room_records(&framework.user_data.db, guild_id, room.channel_id).await;
                "Deleted your temporary room.".to_owned()
            }
            "info" => {
                let members: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM voice_presence WHERE guild_id = ? AND channel_id = ?",
                )
                .bind(guild_id.to_string())
                .bind(room.channel_id.to_string())
                .fetch_one(&framework.user_data.db)
                .await?;
                format!("**Room:** <#{}>\n**Owner:** <@{}>\n**Members:** {members}", room.channel_id, room.owner_id)
            }
            _ => "That control is not recognized.".to_owned(),
        };
        Ok(description)
    }
    .await;
    let description = match outcome {
        Ok(description) => description,
        Err(error) => {
            tracing::warn!(%error, guild_id = %guild_id, user_id = %component.user.id, "VoiceMaster control failed");
            "The action failed. Check that Tunes has permission to manage this room.".to_owned()
        }
    };
    component
        .edit_response(
            framework.serenity_context,
            serenity::EditInteractionResponse::new()
                .embed(crate::commands::themed_embed("Voice room", description))
                .allowed_mentions(crate::commands::no_mentions()),
        )
        .await?;
    Ok(())
}

pub async fn handle_rename_modal(
    framework: poise::FrameworkContext<'_, crate::state::BotData, Error>,
    modal: &serenity::ModalInteraction,
) -> Result<(), Error> {
    let response = |message: &str| {
        serenity::CreateInteractionResponse::Message(
            serenity::CreateInteractionResponseMessage::new()
                .embed(crate::commands::themed_embed("Voice room", message))
                .ephemeral(true),
        )
    };
    let Some(guild_id) = modal.guild_id else {
        modal
            .create_response(
                framework.serenity_context,
                response("Use this in a server."),
            )
            .await?;
        return Ok(());
    };
    let requested_room = modal
        .data
        .custom_id
        .strip_prefix("tunes_vm:rename:")
        .and_then(|id| id.parse::<u64>().ok());
    let room = room_for_user(&framework.user_data.db, guild_id, modal.user.id).await?;
    let Some(room) = room.filter(|room| {
        room.owner_id == modal.user.id && Some(room.channel_id.get()) == requested_room
    }) else {
        modal
            .create_response(
                framework.serenity_context,
                response("You must still own and be in that room."),
            )
            .await?;
        return Ok(());
    };
    let name = modal
        .data
        .components
        .iter()
        .flat_map(|row| row.components.iter())
        .find_map(|component| match component {
            serenity::ActionRowComponent::InputText(input) if input.custom_id == "name" => {
                input.value.as_deref()
            }
            _ => None,
        })
        .unwrap_or_default()
        .trim();
    if !(2..=100).contains(&name.chars().count()) {
        modal
            .create_response(
                framework.serenity_context,
                response("Room names must contain 2 to 100 characters."),
            )
            .await?;
        return Ok(());
    }
    modal.defer_ephemeral(framework.serenity_context).await?;
    let message = match room
        .channel_id
        .edit(
            &framework.serenity_context.http,
            serenity::EditChannel::new().name(name),
        )
        .await
    {
        Ok(_) => "Your room was renamed.",
        Err(error) => {
            tracing::warn!(%error, channel_id = %room.channel_id, "Could not rename voice room");
            "Could not rename your room. Check Tunes' channel permissions."
        }
    };
    modal
        .edit_response(
            framework.serenity_context,
            serenity::EditInteractionResponse::new()
                .embed(crate::commands::themed_embed("Voice room", message)),
        )
        .await?;
    Ok(())
}

#[poise::command(prefix_command, rename = "permit")]
async fn vm_permit(
    ctx: Context<'_>,
    #[description = "Member to allow into your temporary voice room"] user: serenity::User,
) -> Result<(), Error> {
    member_access(ctx, user, true).await
}
#[poise::command(prefix_command, rename = "reject")]
async fn vm_reject(
    ctx: Context<'_>,
    #[description = "Member to block from your temporary voice room"] user: serenity::User,
) -> Result<(), Error> {
    member_access(ctx, user, false).await
}

#[poise::command(prefix_command, rename = "bitrate")]
async fn vm_bitrate(
    ctx: Context<'_>,
    #[description = "Room bitrate in kbps (8-96)"] kbps: u32,
) -> Result<(), Error> {
    if !(8..=96).contains(&kbps) {
        crate::commands::send_embed(ctx, "Bitrate must be between 8 and 96 kbps.").await?;
        return Ok(());
    }
    let room = owned_room(&ctx).await?;
    room.channel_id
        .edit(
            ctx.http(),
            serenity::EditChannel::new().bitrate(kbps * 1000),
        )
        .await?;
    crate::commands::send_embed(ctx, format!("Set your room bitrate to {kbps} kbps.")).await?;
    Ok(())
}

#[poise::command(prefix_command, rename = "region")]
async fn vm_region(
    ctx: Context<'_>,
    #[description = "Voice region ID, or auto"] region: String,
) -> Result<(), Error> {
    let room = owned_room(&ctx).await?;
    let region = region.trim();
    let value = if region.eq_ignore_ascii_case("auto") {
        None
    } else {
        Some(region.to_owned())
    };
    room.channel_id
        .edit(ctx.http(), serenity::EditChannel::new().voice_region(value))
        .await?;
    crate::commands::send_embed(
        ctx,
        format!("Updated your room's voice region to `{region}`."),
    )
    .await?;
    Ok(())
}

#[poise::command(prefix_command, rename = "drag", required_permissions = "MOVE_MEMBERS")]
async fn vm_drag(
    ctx: Context<'_>,
    #[description = "Member to move into your temporary voice room"] user: serenity::User,
) -> Result<(), Error> {
    let room = owned_room(&ctx).await?;
    room.guild_id
        .edit_member(
            ctx.http(),
            user.id,
            serenity::EditMember::new().voice_channel(room.channel_id),
        )
        .await?;
    crate::commands::send_embed(ctx, format!("Moved **{}** into your room.", user.name)).await?;
    Ok(())
}

pub async fn initialize_guild_presence(
    db: &sqlx::SqlitePool,
    http: &serenity::Http,
    _bot_id: serenity::UserId,
    guild: &serenity::Guild,
) {
    let lock = voice_lock(guild.id);
    let guard = lock.lock().await;
    let guild_id = guild.id.to_string();
    let restore: Result<(), sqlx::Error> = async {
        let mut tx = db.begin().await?;
        sqlx::query("DELETE FROM voice_presence WHERE guild_id = ?")
            .bind(&guild_id)
            .execute(&mut *tx)
            .await?;
        for state in guild.voice_states.values() {
            if let Some(channel) = state.channel_id {
                sqlx::query(
                    "INSERT INTO voice_presence (guild_id, user_id, channel_id) VALUES (?, ?, ?)",
                )
                .bind(&guild_id)
                .bind(state.user_id.to_string())
                .bind(channel.to_string())
                .execute(&mut *tx)
                .await?;
            }
        }
        tx.commit().await
    }
    .await;
    if let Err(error) = restore {
        tracing::warn!(%error, guild_id, "Could not refresh voice presence at guild startup");
        return;
    }

    // A restart can leave empty temporary channels behind because no leave event
    // arrives while the process is offline. Reconcile those against live presence.
    let rooms =
        sqlx::query_scalar::<_, String>("SELECT channel_id FROM voice_rooms WHERE guild_id = ?")
            .bind(&guild_id)
            .fetch_all(db)
            .await;
    match rooms {
        Ok(rooms) => {
            for room in rooms {
                if let Ok(channel_id) = room.parse::<u64>() {
                    cleanup_empty_room(db, http, guild.id, serenity::ChannelId::new(channel_id))
                        .await;
                }
            }
        }
        Err(error) => {
            tracing::warn!(%error, guild_id, "Could not reconcile temporary voice rooms at startup")
        }
    }
    drop(guard);
    refresh_control_panel(db, http, guild.id).await;
}

async fn cleanup_empty_room(
    db: &sqlx::SqlitePool,
    http: &serenity::Http,
    guild_id: serenity::GuildId,
    channel_id: serenity::ChannelId,
) {
    let tracked: Result<i64, _> = sqlx::query_scalar(
        "SELECT COUNT(*) FROM voice_rooms WHERE guild_id = ? AND channel_id = ?",
    )
    .bind(guild_id.to_string())
    .bind(channel_id.to_string())
    .fetch_one(db)
    .await;
    let Ok(tracked) = tracked else {
        tracing::warn!(guild_id = %guild_id, channel_id = %channel_id, "Could not check whether a voice room is tracked");
        return;
    };
    if tracked == 0 {
        return;
    }

    let occupants: Result<i64, _> = sqlx::query_scalar(
        "SELECT COUNT(*) FROM voice_presence WHERE guild_id = ? AND channel_id = ?",
    )
    .bind(guild_id.to_string())
    .bind(channel_id.to_string())
    .fetch_one(db)
    .await;
    let Ok(occupants) = occupants else {
        tracing::warn!(guild_id = %guild_id, channel_id = %channel_id, "Could not check whether a temporary voice room is empty");
        return;
    };
    if occupants > 0 {
        return;
    }

    if let Err(error) = channel_id.delete(http).await {
        let error_message = error.to_string();
        let channel_was_already_removed = matches!(
            &error,
            serenity::Error::Http(
                serenity::HttpError::UnsuccessfulRequest(response)
            ) if response.error.code == 10003 || response.status_code.as_u16() == 404
        ) || error_message
            .to_ascii_lowercase()
            .contains("unknown channel");
        if channel_was_already_removed {
            clear_room_records(db, guild_id, channel_id).await;
            return;
        }
        tracing::warn!(%error, guild_id = %guild_id, channel_id = %channel_id, "Could not delete empty temporary voice room; it will be retried on the next voice update or reconnect");
        return;
    }
    clear_room_records(db, guild_id, channel_id).await;
    tracing::info!(guild_id = %guild_id, channel_id = %channel_id, "Removed empty temporary voice room");
}

async fn clear_room_records(
    db: &sqlx::SqlitePool,
    guild_id: serenity::GuildId,
    channel_id: serenity::ChannelId,
) {
    if let Err(error) = sqlx::query("DELETE FROM voice_rooms WHERE guild_id = ? AND channel_id = ?")
        .bind(guild_id.to_string())
        .bind(channel_id.to_string())
        .execute(db)
        .await
    {
        tracing::warn!(%error, guild_id = %guild_id, channel_id = %channel_id, "Deleted the empty voice channel but could not clear its saved room record");
    }
    if let Err(error) =
        sqlx::query("DELETE FROM voice_presence WHERE guild_id = ? AND channel_id = ?")
            .bind(guild_id.to_string())
            .bind(channel_id.to_string())
            .execute(db)
            .await
    {
        tracing::warn!(%error, guild_id = %guild_id, channel_id = %channel_id, "Deleted the empty voice channel but could not clear its saved presence records");
    }
}

pub async fn handle_voice_state(
    db: &sqlx::SqlitePool,
    http: &serenity::Http,
    bot_id: serenity::UserId,
    old: Option<&serenity::VoiceState>,
    new: &serenity::VoiceState,
) {
    let Some(guild_id) = new
        .guild_id
        .or_else(|| old.and_then(|state| state.guild_id))
    else {
        return;
    };
    let lock = voice_lock(guild_id);
    let _guard = lock.lock().await;
    let previous = match sqlx::query_scalar::<_, String>(
        "SELECT channel_id FROM voice_presence WHERE guild_id = ? AND user_id = ?",
    )
    .bind(guild_id.to_string())
    .bind(new.user_id.to_string())
    .fetch_optional(db)
    .await
    {
        Ok(channel) => channel
            .and_then(|id| id.parse::<u64>().ok())
            .map(serenity::ChannelId::new)
            .or_else(|| old.and_then(|state| state.channel_id)),
        Err(error) => {
            tracing::warn!(%error, %guild_id, "Could not read voice presence");
            return;
        }
    };
    let update = if let Some(channel) = new.channel_id {
        sqlx::query(
            "INSERT INTO voice_presence (guild_id, user_id, channel_id) VALUES (?, ?, ?)
             ON CONFLICT(guild_id, user_id) DO UPDATE SET channel_id = excluded.channel_id",
        )
        .bind(guild_id.to_string())
        .bind(new.user_id.to_string())
        .bind(channel.to_string())
        .execute(db)
        .await
    } else {
        sqlx::query("DELETE FROM voice_presence WHERE guild_id = ? AND user_id = ?")
            .bind(guild_id.to_string())
            .bind(new.user_id.to_string())
            .execute(db)
            .await
    };
    if let Err(error) = update {
        tracing::warn!(%error, %guild_id, "Could not update voice presence");
        return;
    }
    if previous == new.channel_id {
        return;
    }
    if let Some(old_channel) = previous {
        cleanup_empty_room(db, http, guild_id, old_channel).await;
    }
    if let Some(new_channel) = new.channel_id {
        if new.user_id == bot_id {
            return;
        }
        let hub = sqlx::query_scalar::<_, String>(
            "SELECT hub_channel_id FROM voice_master_hubs WHERE guild_id = ?",
        )
        .bind(guild_id.to_string())
        .fetch_optional(db)
        .await
        .ok()
        .flatten();
        if hub.as_deref() != Some(&new_channel.to_string()) {
            return;
        }
        let category = sqlx::query_scalar::<_, String>(
            "SELECT category_id FROM voice_master_hubs WHERE guild_id = ?",
        )
        .bind(guild_id.to_string())
        .fetch_optional(db)
        .await
        .ok()
        .flatten()
        .and_then(|id| id.parse::<u64>().ok());
        let Some(category_id) = category else {
            return;
        };
        let username = new
            .member
            .as_ref()
            .map(|member| member.user.name.clone())
            .unwrap_or_else(|| format!("member-{}", new.user_id.get()));
        let template = sqlx::query_scalar::<_, String>(
            "SELECT template FROM voice_names WHERE guild_id = ? AND user_id = ?",
        )
        .bind(guild_id.to_string())
        .bind(new.user_id.to_string())
        .fetch_optional(db)
        .await
        .ok()
        .flatten()
        .unwrap_or_else(|| "{user}'s room".to_owned());
        let room_name = template
            .replace("{user}", &username.replace('@', ""))
            .chars()
            .take(100)
            .collect::<String>();
        let created = guild_id
            .create_channel(
                http,
                serenity::CreateChannel::new(room_name)
                    .kind(serenity::ChannelType::Voice)
                    .category(serenity::ChannelId::new(category_id)),
            )
            .await;
        let Ok(channel) = created else {
            tracing::warn!(guild_id = %guild_id, user_id = %new.user_id, "Could not create temporary voice room");
            return;
        };
        let created_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        let saved = sqlx::query(
            "INSERT INTO voice_rooms (guild_id, channel_id, owner_id, created_at) VALUES (?, ?, ?, ?)",
        )
        .bind(guild_id.to_string())
        .bind(channel.id.to_string())
        .bind(new.user_id.to_string())
        .bind(created_at)
        .execute(db)
        .await;
        if saved.is_err()
            || guild_id
                .edit_member(
                    http,
                    new.user_id,
                    serenity::EditMember::new().voice_channel(channel.id),
                )
                .await
                .is_err()
        {
            let _ = channel.delete(http).await;
            let _ = sqlx::query("DELETE FROM voice_rooms WHERE channel_id = ?")
                .bind(channel.id.to_string())
                .execute(db)
                .await;
        } else if let Err(error) = sqlx::query(
            "INSERT INTO voice_presence (guild_id, user_id, channel_id) VALUES (?, ?, ?)
             ON CONFLICT(guild_id, user_id) DO UPDATE SET channel_id = excluded.channel_id",
        )
        .bind(guild_id.to_string())
        .bind(new.user_id.to_string())
        .bind(channel.id.to_string())
        .execute(db)
        .await
        {
            tracing::warn!(%error, channel_id = %channel.id, "Could not record moved voice member");
        }
    }
}
