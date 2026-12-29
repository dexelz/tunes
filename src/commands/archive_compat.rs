use super::{Context, Error};
use poise::serenity_prelude as serenity;
use rand::Rng;

fn embed(title: impl Into<String>, description: impl Into<String>) -> serenity::CreateEmbed {
    crate::commands::themed_embed(title, description)
}

async fn send_embed(ctx: Context<'_>, message: serenity::CreateEmbed) -> Result<(), Error> {
    ctx.send(
        poise::CreateReply::default()
            .embed(message)
            .allowed_mentions(crate::commands::no_mentions())
            .ephemeral(true),
    )
    .await?;
    Ok(())
}

fn guild_id(ctx: &Context<'_>) -> Result<serenity::GuildId, Error> {
    ctx.guild_id()
        .ok_or_else(|| Box::new(std::io::Error::other("Use this command in a server")) as Error)
}

fn encode_query(query: &str) -> String {
    let mut encoded = String::with_capacity(query.len());
    for byte in query.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

fn parse_message_id(input: &str) -> Option<serenity::MessageId> {
    input
        .trim()
        .trim_end_matches('/')
        .rsplit('/')
        .next()?
        .split('?')
        .next()?
        .parse::<u64>()
        .ok()
        .map(serenity::MessageId::new)
}

/// Explain common Tunes setup and command basics.
#[poise::command(prefix_command, category = "Information")]
pub async fn faq(ctx: Context<'_>) -> Result<(), Error> {
    let message = embed(
        "Tunes FAQ",
        "Use comma prefixes such as `,help`, `,play` and `,ban`.\n\
         Run `,help <command>` to see syntax, arguments, aliases and examples.\n\
         Music: join a voice channel and run `,play <URL or search>`.\n\
         Server logs: a manager can run `,logs setup`.\n\
         Temporary voice rooms: a manager can run `,voicemaster setup`.\n\
         Aliases: a manager can run `,alias add h help` to make `,h` call `,help`.",
    );
    send_embed(ctx, message).await
}

/// Generate a server-install link for Tunes.
#[poise::command(prefix_command, aliases("inv"), category = "Information")]
pub async fn invite(ctx: Context<'_>) -> Result<(), Error> {
    let bot_id = ctx.framework().bot_id();
    let url = format!(
        "https://discord.com/oauth2/authorize?client_id={bot_id}&scope=bot%20applications.commands&permissions=0"
    );
    let message = embed(
        "Invite Tunes",
        format!(
            "[Add Tunes to a server]({url})\nChoose the permissions it needs during installation."
        ),
    );
    send_embed(ctx, message).await
}

/// Look up basic information about a Discord invite.
#[poise::command(prefix_command, category = "Information")]
pub async fn inviteinfo(
    ctx: Context<'_>,
    #[description = "Discord invite code or URL"] invite: String,
) -> Result<(), Error> {
    let code = invite
        .trim()
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .split('?')
        .next()
        .unwrap_or_default();
    if code.is_empty() || code.len() > 64 {
        send_embed(
            ctx,
            embed(
                "Invite lookup",
                "Give me a valid Discord invite code or URL.",
            ),
        )
        .await?;
        return Ok(());
    }

    let invite = ctx.http().get_invite(code, true, false, None).await?;
    let server = invite
        .guild
        .as_ref()
        .map(|guild| format!("{} (`{}`)", guild.name, guild.id))
        .unwrap_or_else(|| "Unknown server".to_owned());
    let members = invite
        .approximate_member_count
        .map(|count| count.to_string())
        .unwrap_or_else(|| "Unavailable".to_owned());
    let message = embed(
        "Invite information",
        format!("**Server:** {server}\n**Channel:** #{}\n**Approximate members:** {members}\n**Invite:** https://discord.gg/{}", invite.channel.name, invite.code),
    );
    send_embed(ctx, message).await
}

/// Show the approximate member count for this server.
#[poise::command(prefix_command, aliases("mc"), category = "Information")]
pub async fn membercount(ctx: Context<'_>) -> Result<(), Error> {
    let guild_id = guild_id(&ctx)?;
    let guild = ctx.http().get_guild_with_counts(guild_id).await?;
    let count = guild
        .approximate_member_count
        .map(|count| count.to_string())
        .unwrap_or_else(|| "Unavailable".to_owned());
    let online = guild
        .approximate_presence_count
        .map(|count| count.to_string())
        .unwrap_or_else(|| "Unavailable".to_owned());
    send_embed(
        ctx,
        embed(
            format!("{} members", guild.name),
            format!("**Approximate members:** {count}\n**Active sessions:** {online}"),
        ),
    )
    .await
}

/// Search this server's member directory by name.
#[poise::command(prefix_command, aliases("find", "inrole"), category = "Information")]
pub async fn members(
    ctx: Context<'_>,
    #[rest]
    #[description = "Name or username to search for"]
    query: String,
) -> Result<(), Error> {
    if !ctx.data().member_features {
        send_embed(
            ctx,
            embed(
                "Member search is disabled",
                "Set `ENABLE_MEMBER_FEATURES=true` in `.env`, enable **Server Members Intent** in the Discord Developer Portal, and restart Tunes.",
            ),
        )
        .await?;
        return Ok(());
    }
    let query = query.trim();
    if query.is_empty() || query.chars().count() > 100 {
        send_embed(
            ctx,
            embed("Member search", "Give me a name or username to search for."),
        )
        .await?;
        return Ok(());
    }
    let results = guild_id(&ctx)?
        .search_members(ctx.http(), query, Some(10))
        .await?;
    if results.is_empty() {
        send_embed(
            ctx,
            embed("Member search", "No matching members were found."),
        )
        .await?;
        return Ok(());
    }
    let lines = results
        .iter()
        .map(|member| {
            let display_name = member.nick.as_deref().unwrap_or(&member.user.name);
            format!("<@{}> · **{}**", member.user.id, display_name)
        })
        .collect::<Vec<_>>()
        .join("\n");
    send_embed(ctx, embed(format!("Member search: {query}"), lines)).await
}

/// Show a role's name, color, position and permissions.
#[poise::command(prefix_command, aliases("rinfo"), category = "Information")]
pub async fn roleinfo(
    ctx: Context<'_>,
    #[rest]
    #[description = "Role mention, ID, or exact name"]
    role: String,
) -> Result<(), Error> {
    let guild = ctx.http().get_guild(guild_id(&ctx)?).await?;
    let query = role.trim();
    let role_id = query
        .trim_start_matches("<@&")
        .trim_end_matches('>')
        .parse::<u64>()
        .ok()
        .map(serenity::RoleId::new);
    let found = role_id.and_then(|id| guild.roles.get(&id)).or_else(|| {
        guild
            .roles
            .values()
            .find(|candidate| candidate.name.eq_ignore_ascii_case(query))
    });
    let Some(role) = found else {
        send_embed(
            ctx,
            embed(
                "Role not found",
                "Use a role mention, role ID, or exact role name.",
            ),
        )
        .await?;
        return Ok(());
    };
    let message = embed(
        format!("Role: {}", role.name),
        format!(
            "**ID:** `{}`\n**Position:** {}\n**Color:** `#{:06X}`\n**Mentionable:** {}\n**Managed by an integration:** {}\n**Permissions bitfield:** `{}`",
            role.id,
            role.position,
            role.colour.0,
            role.mentionable,
            role.managed,
            role.permissions.bits()
        ),
    );
    send_embed(ctx, message).await
}

/// Show the server icon.
#[poise::command(
    prefix_command,
    aliases("guildicon", "gicon", "servericon"),
    category = "Information"
)]
pub async fn icon(ctx: Context<'_>) -> Result<(), Error> {
    let guild = ctx.http().get_guild(guild_id(&ctx)?).await?;
    let mut message = embed(format!("{} icon", guild.name), "Current server icon.");
    if let Some(url) = guild.icon_url() {
        message = message.image(url);
    } else {
        message = message.description("This server has no custom icon.");
    }
    send_embed(ctx, message).await
}

/// Show the server banner.
#[poise::command(
    prefix_command,
    aliases("guildbanner", "gbanner"),
    category = "Information"
)]
pub async fn serverbanner(ctx: Context<'_>) -> Result<(), Error> {
    let guild = ctx.http().get_guild(guild_id(&ctx)?).await?;
    let mut message = embed(format!("{} banner", guild.name), "Current server banner.");
    if let Some(url) = guild.banner_url() {
        message = message.image(url);
    } else {
        message = message.description("This server has no banner.");
    }
    send_embed(ctx, message).await
}

/// Show how long Tunes has been running.
#[poise::command(prefix_command, category = "Information")]
pub async fn uptime(ctx: Context<'_>) -> Result<(), Error> {
    let elapsed = ctx.data().started_at.elapsed();
    let days = elapsed.as_secs() / 86_400;
    let hours = (elapsed.as_secs() % 86_400) / 3_600;
    let minutes = (elapsed.as_secs() % 3_600) / 60;
    let seconds = elapsed.as_secs() % 60;
    let message = embed(
        "Tunes uptime",
        format!("{days}d {hours}h {minutes}m {seconds}s"),
    );
    send_embed(ctx, message).await
}

/// View or change this server's message-command prefix.
#[poise::command(
    prefix_command,
    category = "Configuration",
    required_permissions = "MANAGE_GUILD"
)]
pub async fn prefix(
    ctx: Context<'_>,
    #[description = "New prefix, or reset to restore comma"] prefix: Option<String>,
) -> Result<(), Error> {
    let guild_id = guild_id(&ctx)?;
    if let Some(prefix) = prefix {
        let prefix = prefix.trim();
        if prefix.eq_ignore_ascii_case("reset") || prefix.eq_ignore_ascii_case("default") {
            sqlx::query("DELETE FROM guild_prefixes WHERE guild_id = ?")
                .bind(guild_id.to_string())
                .execute(&ctx.data().db)
                .await?;
            send_embed(ctx, embed("Prefix reset", "The default prefix is `,`.")).await?;
            return Ok(());
        }
        if prefix.is_empty()
            || prefix.chars().count() > 5
            || prefix.chars().any(char::is_whitespace)
            || prefix.starts_with("<@")
        {
            send_embed(
                ctx,
                embed(
                    "Invalid prefix",
                    "Choose 1 to 5 non-space characters, or use `,prefix reset`.",
                ),
            )
            .await?;
            return Ok(());
        }
        sqlx::query(
            "INSERT INTO guild_prefixes (guild_id, prefix) VALUES (?, ?)
             ON CONFLICT(guild_id) DO UPDATE SET prefix = excluded.prefix, updated_at = CURRENT_TIMESTAMP",
        )
        .bind(guild_id.to_string())
        .bind(prefix)
        .execute(&ctx.data().db)
        .await?;
        send_embed(
            ctx,
            embed(
                "Prefix updated",
                format!("This server now accepts `{prefix}` commands. The comma prefix still works too."),
            ),
        )
        .await?;
    } else {
        let prefix =
            sqlx::query_scalar::<_, String>("SELECT prefix FROM guild_prefixes WHERE guild_id = ?")
                .bind(guild_id.to_string())
                .fetch_optional(&ctx.data().db)
                .await?
                .unwrap_or_else(|| ",".to_owned());
        send_embed(
            ctx,
            embed(
                "Server prefix",
                format!("Current prefix: `{prefix}`\nSet it with `,prefix !` or restore comma with `,prefix reset`."),
            ),
        )
        .await?;
    }
    Ok(())
}

/// Pick a random number in the requested range.
#[poise::command(prefix_command, aliases("rn"), category = "Fun")]
pub async fn randomnumber(
    ctx: Context<'_>,
    #[description = "Minimum value; defaults to 1"] min: Option<i64>,
    #[description = "Maximum value; defaults to 100"] max: Option<i64>,
) -> Result<(), Error> {
    let min = min.unwrap_or(1);
    let max = max.unwrap_or(100);
    if min > max {
        send_embed(
            ctx,
            embed(
                "Random number",
                "The minimum must be less than or equal to the maximum.",
            ),
        )
        .await?;
        return Ok(());
    }
    let value = rand::thread_rng().gen_range(min..=max);
    send_embed(
        ctx,
        embed(
            "Random number",
            format!("Picked **{value}** from `{min}` to `{max}`."),
        ),
    )
    .await
}

/// Search the web for a phrase.
#[poise::command(prefix_command, aliases("g"), category = "Utility")]
pub async fn google(
    ctx: Context<'_>,
    #[rest]
    #[description = "Words to search for"]
    query: String,
) -> Result<(), Error> {
    let url = format!("https://www.google.com/search?q={}", encode_query(&query));
    send_embed(
        ctx,
        embed(
            "Google search",
            format!("[Search for {}]({url})", query.trim()),
        ),
    )
    .await
}

/// Search a service for a title or phrase.
#[poise::command(prefix_command, aliases("sp"), category = "Utility")]
pub async fn spotify(
    ctx: Context<'_>,
    #[rest]
    #[description = "Track, artist, or album to search for"]
    query: String,
) -> Result<(), Error> {
    let url = format!("https://open.spotify.com/search/{}", encode_query(&query));
    send_embed(
        ctx,
        embed(
            "Spotify search",
            format!("[Search Spotify for {}]({url})", query.trim()),
        ),
    )
    .await
}

/// Search for a phrase on X.
#[poise::command(prefix_command, aliases("twitter", "twit"), category = "Utility")]
pub async fn xsearch(
    ctx: Context<'_>,
    #[rest]
    #[description = "Words to search for"]
    query: String,
) -> Result<(), Error> {
    let url = format!("https://x.com/search?q={}", encode_query(&query));
    send_embed(
        ctx,
        embed(
            "X search",
            format!("[Search X for {}]({url})", query.trim()),
        ),
    )
    .await
}

/// Open an App Store search.
#[poise::command(prefix_command, category = "Utility")]
pub async fn appstore(
    ctx: Context<'_>,
    #[rest]
    #[description = "App name to search for"]
    query: String,
) -> Result<(), Error> {
    let url = format!(
        "https://apps.apple.com/us/search?term={}",
        encode_query(&query)
    );
    send_embed(
        ctx,
        embed(
            "App Store search",
            format!("[Search for {}]({url})", query.trim()),
        ),
    )
    .await
}

/// Search Urban Dictionary for a phrase.
#[poise::command(prefix_command, category = "Utility")]
pub async fn urban(
    ctx: Context<'_>,
    #[rest]
    #[description = "Word or phrase to look up"]
    query: String,
) -> Result<(), Error> {
    let url = format!(
        "https://www.urbandictionary.com/define.php?term={}",
        encode_query(&query)
    );
    send_embed(
        ctx,
        embed(
            "Urban Dictionary",
            format!("[Look up {}]({url})", query.trim()),
        ),
    )
    .await
}

/// Search for image results.
#[poise::command(prefix_command, aliases("im", "img"), category = "Utility")]
pub async fn image(
    ctx: Context<'_>,
    #[rest]
    #[description = "Words to search for"]
    query: String,
) -> Result<(), Error> {
    let url = format!(
        "https://www.google.com/search?tbm=isch&q={}",
        encode_query(&query)
    );
    send_embed(
        ctx,
        embed(
            "Image search",
            format!("[Search images for {}]({url})", query.trim()),
        ),
    )
    .await
}

/// Show the latest deleted message remembered in this channel.
#[poise::command(prefix_command, aliases("s"), category = "Fun")]
pub async fn snipe(ctx: Context<'_>) -> Result<(), Error> {
    let Some(message) = crate::snipes::latest_deleted(ctx.channel_id()) else {
        send_embed(
            ctx,
            embed(
                "Snipe",
                "I haven't seen a recent deleted message in this channel.",
            ),
        )
        .await?;
        return Ok(());
    };
    let content = if message.content.trim().is_empty() {
        "*(No text content was saved.)*".to_owned()
    } else {
        message.content
    };
    let response = embed(
        "Last deleted message",
        format!(
            "**{}** <@{}> · <t:{}:R>\n{}",
            message.author_name, message.author_id, message.timestamp, content
        ),
    );
    send_embed(ctx, response).await
}

/// Show the previous content of the latest edited message in this channel.
#[poise::command(prefix_command, aliases("es", "esnipe"), category = "Fun")]
pub async fn editsnipe(ctx: Context<'_>) -> Result<(), Error> {
    let Some((message, edited)) = crate::snipes::latest_edited(ctx.channel_id()) else {
        send_embed(
            ctx,
            embed(
                "Edit snipe",
                "I haven't seen a recent edited message in this channel.",
            ),
        )
        .await?;
        return Ok(());
    };
    let before = if message.content.trim().is_empty() {
        "*(No previous text content was saved.)*"
    } else {
        message.content.as_str()
    };
    let after = if edited.trim().is_empty() {
        "*(No text content.)*"
    } else {
        edited.as_str()
    };
    let response = embed(
        "Latest message edit",
        format!(
            "**{}** <@{}> · <t:{}:R>\n**Before:**\n{}\n**After:**\n{}",
            message.author_name, message.author_id, message.timestamp, before, after
        ),
    );
    send_embed(ctx, response).await
}

/// Show the full-size image for a custom Discord emoji.
#[poise::command(
    prefix_command,
    aliases("e", "enlarge", "enlargen"),
    category = "Utility"
)]
pub async fn jumbo(
    ctx: Context<'_>,
    #[description = "Custom emoji such as <:name:id>"] emoji: String,
) -> Result<(), Error> {
    let id = emoji
        .trim()
        .trim_end_matches('>')
        .rsplit(':')
        .next()
        .and_then(|value| value.parse::<u64>().ok());
    let Some(id) = id else {
        send_embed(
            ctx,
            embed(
                "Jumbo emoji",
                "Give me a custom server emoji, such as `<:name:id>`.",
            ),
        )
        .await?;
        return Ok(());
    };
    let extension = if emoji.trim_start().starts_with("<a:") {
        "gif"
    } else {
        "png"
    };
    let url =
        format!("https://cdn.discordapp.com/emojis/{id}.{extension}?size=512&quality=lossless");
    let message = embed("Jumbo emoji", format!("[Open image]({url})")).image(url);
    send_embed(ctx, message).await
}

/// Create a simple title and description embed in this channel.
#[poise::command(prefix_command, aliases("ce", "embed"), category = "Utility")]
pub async fn createembed(
    ctx: Context<'_>,
    #[rest]
    #[description = "Title and description separated by |"]
    content: String,
) -> Result<(), Error> {
    let (title, description) = content
        .split_once('|')
        .map(|(title, body)| (title.trim(), body.trim()))
        .unwrap_or(("", content.trim()));
    if title.chars().count() > 256 || description.is_empty() || description.chars().count() > 4000 {
        send_embed(
            ctx,
            embed(
                "Embed builder",
                "Use `,createembed Title | Description`. Titles are limited to 256 characters and descriptions to 4,000.",
            ),
        )
        .await?;
        return Ok(());
    }
    let mut message = serenity::CreateEmbed::new()
        .description(description)
        .color((0, 0, 0))
        .footer(serenity::CreateEmbedFooter::new("Tunes"));
    if !title.is_empty() {
        message = message.title(title);
    }
    ctx.channel_id()
        .send_message(
            ctx.http(),
            serenity::CreateMessage::new()
                .embed(message)
                .allowed_mentions(crate::commands::no_mentions()),
        )
        .await?;
    crate::commands::delete_invocation(ctx).await;
    Ok(())
}

/// Pin a message from this channel using its ID or Discord link.
#[poise::command(
    prefix_command,
    category = "Moderation",
    required_permissions = "MANAGE_MESSAGES",
    required_bot_permissions = "MANAGE_MESSAGES"
)]
pub async fn pin(
    ctx: Context<'_>,
    #[description = "Message ID or message link"] message: String,
) -> Result<(), Error> {
    let Some(message_id) = parse_message_id(&message) else {
        send_embed(
            ctx,
            embed(
                "Pin message",
                "Give me a message ID or Discord message link.",
            ),
        )
        .await?;
        return Ok(());
    };
    ctx.channel_id().pin(ctx.http(), message_id).await?;
    crate::commands::delete_invocation(ctx).await;
    send_embed(
        ctx,
        embed("Message pinned", format!("Pinned message `{message_id}`.")),
    )
    .await
}

/// Unpin a message from this channel using its ID or Discord link.
#[poise::command(
    prefix_command,
    category = "Moderation",
    required_permissions = "MANAGE_MESSAGES",
    required_bot_permissions = "MANAGE_MESSAGES"
)]
pub async fn unpin(
    ctx: Context<'_>,
    #[description = "Message ID or message link"] message: String,
) -> Result<(), Error> {
    let Some(message_id) = parse_message_id(&message) else {
        send_embed(
            ctx,
            embed(
                "Unpin message",
                "Give me a message ID or Discord message link.",
            ),
        )
        .await?;
        return Ok(());
    };
    ctx.channel_id().unpin(ctx.http(), message_id).await?;
    crate::commands::delete_invocation(ctx).await;
    send_embed(
        ctx,
        embed(
            "Message unpinned",
            format!("Unpinned message `{message_id}`."),
        ),
    )
    .await
}

/// Find the oldest message in the current text channel.
#[poise::command(
    prefix_command,
    aliases("firstmsg"),
    category = "Utility",
    required_bot_permissions = "READ_MESSAGE_HISTORY"
)]
pub async fn firstmessage(ctx: Context<'_>) -> Result<(), Error> {
    let messages = ctx
        .channel_id()
        .messages(
            ctx.http(),
            serenity::GetMessages::new()
                .after(serenity::MessageId::new(0))
                .limit(1),
        )
        .await?;
    let Some(message) = messages.first() else {
        send_embed(
            ctx,
            embed("First message", "This channel has no accessible messages."),
        )
        .await?;
        return Ok(());
    };
    let Some(guild_id) = ctx.guild_id() else {
        send_embed(
            ctx,
            embed(
                "First message",
                "Use this command in a server text channel.",
            ),
        )
        .await?;
        return Ok(());
    };
    let message_url = format!(
        "https://discord.com/channels/{guild_id}/{}/{}",
        message.channel_id, message.id
    );
    let content = if message.content.trim().is_empty() {
        "*(No text content.)*".to_owned()
    } else {
        message.content.chars().take(1500).collect()
    };
    let mut response = embed(
        "First message in this channel",
        format!(
            "**{}** · <t:{}:F>\n{}\n[Jump to message]({message_url})",
            message.author.name,
            message.timestamp.unix_timestamp(),
            content
        ),
    );
    if let Some(attachment) = message.attachments.first() {
        response = response.image(attachment.url.clone());
    }
    send_embed(ctx, response).await
}
