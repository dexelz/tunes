use super::{Context, Error};
use poise::serenity_prelude as serenity;

fn require_guild(ctx: &Context<'_>) -> Result<serenity::GuildId, Error> {
    ctx.guild_id()
        .ok_or_else(|| Box::new(std::io::Error::other("Use this command in a server")) as Error)
}

#[poise::command(
    prefix_command,
    subcommands("nickname_set", "nickname_remove"),
    subcommand_required,
    category = "Moderation"
)]
pub async fn nickname(_ctx: Context<'_>) -> Result<(), Error> {
    Ok(())
}

#[poise::command(
    prefix_command,
    rename = "set",
    category = "Moderation",
    required_permissions = "MANAGE_NICKNAMES",
    required_bot_permissions = "MANAGE_NICKNAMES"
)]
async fn nickname_set(
    ctx: Context<'_>,
    #[description = "Member to rename"] user: serenity::User,
    #[rest]
    #[description = "New nickname, up to 32 characters"]
    nickname: String,
) -> Result<(), Error> {
    let nickname = nickname.trim();
    if nickname.is_empty() || nickname.chars().count() > 32 {
        crate::commands::send_embed(ctx, "Nickname must contain 1 to 32 characters.").await?;
        return Ok(());
    }
    require_guild(&ctx)?
        .edit_member(
            ctx.http(),
            user.id,
            serenity::builder::EditMember::new().nickname(nickname),
        )
        .await?;
    crate::commands::send_clean_result(ctx, format!("Changed **{}**'s nickname.", user.name))
        .await?;
    Ok(())
}

#[poise::command(
    prefix_command,
    rename = "remove",
    category = "Moderation",
    required_permissions = "MANAGE_NICKNAMES",
    required_bot_permissions = "MANAGE_NICKNAMES"
)]
async fn nickname_remove(
    ctx: Context<'_>,
    #[description = "Member whose nickname to clear"] user: serenity::User,
) -> Result<(), Error> {
    require_guild(&ctx)?
        .edit_member(
            ctx.http(),
            user.id,
            serenity::builder::EditMember::new().nickname(""),
        )
        .await?;
    crate::commands::send_clean_result(ctx, format!("Cleared **{}**'s nickname.", user.name))
        .await?;
    Ok(())
}

#[poise::command(
    prefix_command,
    subcommands(
        "role_add",
        "role_remove",
        "role_toggle",
        "role_create",
        "role_delete",
        "role_rename",
        "role_color"
    ),
    subcommand_required,
    category = "Moderation"
)]
pub async fn role(_ctx: Context<'_>) -> Result<(), Error> {
    Ok(())
}

async fn edit_member_role(
    ctx: Context<'_>,
    user: serenity::User,
    role_id: serenity::RoleId,
    action: &str,
) -> Result<(), Error> {
    let guild_id = require_guild(&ctx)?;
    let member = guild_id.member(ctx.http(), user.id).await?;
    match action {
        "add" if !member.roles.contains(&role_id) => {
            member.add_role(ctx.http(), role_id).await?;
            crate::commands::send_clean_result(
                ctx,
                format!("Added <@&{role_id}> to **{}**.", user.name),
            )
            .await?;
        }
        "remove" if member.roles.contains(&role_id) => {
            member.remove_role(ctx.http(), role_id).await?;
            crate::commands::send_clean_result(
                ctx,
                format!("Removed <@&{role_id}> from **{}**.", user.name),
            )
            .await?;
        }
        "toggle" if member.roles.contains(&role_id) => {
            member.remove_role(ctx.http(), role_id).await?;
            crate::commands::send_clean_result(
                ctx,
                format!("Removed <@&{role_id}> from **{}**.", user.name),
            )
            .await?;
        }
        "toggle" => {
            member.add_role(ctx.http(), role_id).await?;
            crate::commands::send_clean_result(
                ctx,
                format!("Added <@&{role_id}> to **{}**.", user.name),
            )
            .await?;
        }
        _ => {
            crate::commands::send_embed(
                ctx,
                format!("**{}** already has <@&{role_id}>.", user.name),
            )
            .await?;
        }
    }
    Ok(())
}

macro_rules! role_command {
    ($function:ident, $name:literal, $operation:literal) => {
        #[poise::command(
                                                    prefix_command,
                                                    rename = $name,
                                                    category = "Moderation",
                                                    required_permissions = "MANAGE_ROLES",
                                                    required_bot_permissions = "MANAGE_ROLES"
                                                )]
        async fn $function(
            ctx: Context<'_>,
            #[description = "Member whose roles to change"] user: serenity::User,
            #[description = "Role to change"] role: serenity::RoleId,
        ) -> Result<(), Error> {
            edit_member_role(ctx, user, role, $operation).await
        }
    };
}

role_command!(role_add, "add", "add");
role_command!(role_remove, "remove", "remove");
role_command!(role_toggle, "toggle", "toggle");

#[poise::command(
    prefix_command,
    rename = "create",
    category = "Moderation",
    required_permissions = "MANAGE_ROLES",
    required_bot_permissions = "MANAGE_ROLES"
)]
async fn role_create(
    ctx: Context<'_>,
    #[rest]
    #[description = "Name for the new role"]
    name: String,
) -> Result<(), Error> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 100 {
        crate::commands::send_embed(ctx, "Role names must contain 1 to 100 characters.").await?;
        return Ok(());
    }
    let role = require_guild(&ctx)?
        .create_role(ctx.http(), serenity::builder::EditRole::new().name(name))
        .await?;
    crate::commands::send_clean_result(
        ctx,
        format!("Created role **{}** (`{}`).", role.name, role.id),
    )
    .await?;
    Ok(())
}

#[poise::command(
    prefix_command,
    rename = "delete",
    category = "Moderation",
    required_permissions = "MANAGE_ROLES",
    required_bot_permissions = "MANAGE_ROLES"
)]
async fn role_delete(
    ctx: Context<'_>,
    #[description = "Role to delete"] role: serenity::RoleId,
) -> Result<(), Error> {
    require_guild(&ctx)?.delete_role(ctx.http(), role).await?;
    crate::commands::send_clean_result(ctx, format!("Deleted role `{role}`.")).await?;
    Ok(())
}

#[poise::command(
    prefix_command,
    rename = "rename",
    category = "Moderation",
    required_permissions = "MANAGE_ROLES",
    required_bot_permissions = "MANAGE_ROLES"
)]
async fn role_rename(
    ctx: Context<'_>,
    #[description = "Role to rename"] role: serenity::RoleId,
    #[rest]
    #[description = "New role name"]
    name: String,
) -> Result<(), Error> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 100 {
        crate::commands::send_embed(ctx, "Role names must contain 1 to 100 characters.").await?;
        return Ok(());
    }
    require_guild(&ctx)?
        .edit_role(
            ctx.http(),
            role,
            serenity::builder::EditRole::new().name(name),
        )
        .await?;
    crate::commands::send_clean_result(ctx, format!("Renamed role `{role}` to **{name}**."))
        .await?;
    Ok(())
}

#[poise::command(
    prefix_command,
    rename = "color",
    category = "Moderation",
    required_permissions = "MANAGE_ROLES",
    required_bot_permissions = "MANAGE_ROLES"
)]
async fn role_color(
    ctx: Context<'_>,
    #[description = "Role to recolor"] role: serenity::RoleId,
    #[description = "Hex color such as #5865F2"] hex: String,
) -> Result<(), Error> {
    let hex = hex.trim().trim_start_matches('#');
    if hex.len() != 6 {
        crate::commands::send_embed(ctx, "Enter a six-digit hex color, such as `#5865F2`.").await?;
        return Ok(());
    }
    let rgb = match u32::from_str_radix(hex, 16) {
        Ok(rgb) => rgb,
        Err(_) => {
            crate::commands::send_embed(ctx, "Enter a valid six-digit hex color.").await?;
            return Ok(());
        }
    };
    let color = serenity::Colour::from_rgb(
        ((rgb >> 16) & 0xFF) as u8,
        ((rgb >> 8) & 0xFF) as u8,
        (rgb & 0xFF) as u8,
    );
    require_guild(&ctx)?
        .edit_role(
            ctx.http(),
            role,
            serenity::builder::EditRole::new().colour(color),
        )
        .await?;
    crate::commands::send_clean_result(ctx, format!("Updated role `{role}` to `#{hex}`.")).await?;
    Ok(())
}

#[poise::command(
    prefix_command,
    aliases("slow"),
    category = "Moderation",
    required_permissions = "MANAGE_CHANNELS",
    required_bot_permissions = "MANAGE_CHANNELS"
)]
pub async fn slowmode(
    ctx: Context<'_>,
    #[description = "Slowmode delay in seconds (0-21600)"] seconds: u64,
) -> Result<(), Error> {
    if seconds > 21_600 {
        crate::commands::send_embed(ctx, "Slowmode must be between 0 and 21600 seconds.").await?;
        return Ok(());
    }
    ctx.channel_id()
        .edit(
            ctx.http(),
            serenity::builder::EditChannel::new().rate_limit_per_user(seconds as u16),
        )
        .await?;
    if seconds == 0 {
        crate::commands::send_clean_result(ctx, "Slowmode is off in this channel.").await?;
    } else {
        crate::commands::send_clean_result(ctx, format!("Slowmode set to **{seconds}** seconds."))
            .await?;
    }
    Ok(())
}

async fn set_everyone_channel_permission(
    ctx: Context<'_>,
    permission: serenity::Permissions,
    enabled: bool,
) -> Result<(), Error> {
    let guild_id = require_guild(&ctx)?;
    let channel_id = ctx.channel_id();
    let channel = channel_id
        .to_channel(ctx.http())
        .await?
        .guild()
        .ok_or_else(|| {
            std::io::Error::other("This channel does not support permission overwrites")
        })?;
    let everyone = guild_id.everyone_role();
    let existing = channel.permission_overwrites.into_iter().find(|overwrite| {
        matches!(overwrite.kind, serenity::PermissionOverwriteType::Role(role) if role == everyone)
    });
    if !enabled && existing.is_none() {
        crate::commands::send_embed(ctx, "That permission is not restricted for everyone here.")
            .await?;
        return Ok(());
    }
    let mut overwrite = existing.unwrap_or(serenity::PermissionOverwrite {
        allow: serenity::Permissions::empty(),
        deny: serenity::Permissions::empty(),
        kind: serenity::PermissionOverwriteType::Role(everyone),
    });
    if enabled {
        overwrite.deny.insert(permission);
        overwrite.allow.remove(permission);
    } else {
        overwrite.deny.remove(permission);
    }

    if overwrite.allow.is_empty() && overwrite.deny.is_empty() {
        channel_id
            .delete_permission(
                ctx.http(),
                serenity::PermissionOverwriteType::Role(everyone),
            )
            .await?;
    } else {
        channel_id.create_permission(ctx.http(), overwrite).await?;
    }

    let status = match (permission, enabled) {
        (serenity::Permissions::VIEW_CHANNEL, true) => "Hidden this channel from @everyone.",
        (serenity::Permissions::VIEW_CHANNEL, false) => "Restored @everyone's channel visibility.",
        (_, true) => "Locked this channel for @everyone.",
        (_, false) => "Unlocked this channel for @everyone.",
    };
    // A lock may also remove the bot's ability to send a confirmation here.
    if let Err(error) = crate::commands::send_embed(ctx, status).await {
        tracing::debug!(%error, "Could not confirm the channel permission change in this channel");
        return Ok(());
    }
    crate::commands::delete_invocation(ctx).await;
    Ok(())
}

macro_rules! everyone_channel_command {
    (
        $function:ident,
        $permission:expr,
        $enabled:expr,
        $description:literal
        $(, $($alias:literal),+)?
    ) => {
        #[poise::command(
            prefix_command,
            $(aliases($($alias),+),)?
            category = "Moderation",
            required_permissions = "MANAGE_CHANNELS",
            required_bot_permissions = "MANAGE_CHANNELS"
        )]
        pub async fn $function(ctx: Context<'_>) -> Result<(), Error> {
            let _ = $description;
            set_everyone_channel_permission(ctx, $permission, $enabled).await
        }
    };
}

everyone_channel_command!(
    lock,
    serenity::Permissions::SEND_MESSAGES | serenity::Permissions::ADD_REACTIONS,
    true,
    "Prevent @everyone from sending messages and reactions in this channel",
    "l"
);
everyone_channel_command!(
    unlock,
    serenity::Permissions::SEND_MESSAGES | serenity::Permissions::ADD_REACTIONS,
    false,
    "Allow @everyone to send messages and reactions in this channel",
    "ul",
    "unlockdown"
);
everyone_channel_command!(
    hide,
    serenity::Permissions::VIEW_CHANNEL,
    true,
    "Hide this channel from @everyone"
);
everyone_channel_command!(
    unhide,
    serenity::Permissions::VIEW_CHANNEL,
    false,
    "Show this channel to @everyone"
);

/// Change a member's nickname without using the nickname command group.
#[poise::command(
    prefix_command,
    aliases("nick"),
    category = "Moderation",
    required_permissions = "MANAGE_NICKNAMES",
    required_bot_permissions = "MANAGE_NICKNAMES"
)]
pub async fn rename(
    ctx: Context<'_>,
    #[description = "Member to rename"] user: serenity::User,
    #[rest]
    #[description = "New nickname, up to 32 characters"]
    nickname: String,
) -> Result<(), Error> {
    let nickname = nickname.trim();
    if nickname.is_empty() || nickname.chars().count() > 32 {
        crate::commands::send_embed(ctx, "Nickname must contain 1 to 32 characters.").await?;
        return Ok(());
    }
    require_guild(&ctx)?
        .edit_member(
            ctx.http(),
            user.id,
            serenity::builder::EditMember::new().nickname(nickname),
        )
        .await?;
    crate::commands::send_clean_result(ctx, format!("Changed **{}**'s nickname.", user.name))
        .await?;
    Ok(())
}

/// Create a role directly from the prefix command surface.
#[poise::command(
    prefix_command,
    aliases("rc"),
    category = "Moderation",
    required_permissions = "MANAGE_ROLES",
    required_bot_permissions = "MANAGE_ROLES"
)]
pub async fn rolecreate(
    ctx: Context<'_>,
    #[rest]
    #[description = "Name for the new role"]
    name: String,
) -> Result<(), Error> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 100 {
        crate::commands::send_embed(ctx, "Role names must contain 1 to 100 characters.").await?;
        return Ok(());
    }
    let role = require_guild(&ctx)?
        .create_role(ctx.http(), serenity::builder::EditRole::new().name(name))
        .await?;
    crate::commands::send_clean_result(
        ctx,
        format!("Created role **{}** (`{}`).", role.name, role.id),
    )
    .await?;
    Ok(())
}

/// Remove a role from a member directly from the prefix command surface.
#[poise::command(
    prefix_command,
    aliases("rr"),
    category = "Moderation",
    required_permissions = "MANAGE_ROLES",
    required_bot_permissions = "MANAGE_ROLES"
)]
pub async fn roleremove(
    ctx: Context<'_>,
    #[description = "Member whose role to remove"] user: serenity::User,
    #[description = "Role to remove"] role: serenity::RoleId,
) -> Result<(), Error> {
    edit_member_role(ctx, user, role, "remove").await
}
