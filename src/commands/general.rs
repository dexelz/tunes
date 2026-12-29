use super::{Context, Error};
use poise::serenity_prelude as serenity;
use std::collections::BTreeMap;

pub(crate) type TunesCommand = poise::Command<crate::state::BotData, Error>;
const EMBED_BLACK: (u8, u8, u8) = (0, 0, 0);

/// Show Tunes commands currently available.
#[poise::command(slash_command, prefix_command, aliases("h"), category = "General")]
pub async fn help(
    ctx: Context<'_>,
    #[rest]
    #[description = "Command or subcommand to look up"]
    command: Option<String>,
) -> Result<(), Error> {
    let commands = &ctx.framework().options().commands;
    if let Some(query) = command.filter(|query| !query.trim().is_empty()) {
        let query = query.trim().trim_start_matches(',').trim();
        let tokens = query.split_whitespace().collect::<Vec<_>>();
        if let Some((path, target)) = find_command(commands, &tokens) {
            let path = path.join(" ");
            let embed = command_help_embed(&path, target, None);
            ctx.send(
                poise::CreateReply::default()
                    .embed(embed)
                    .allowed_mentions(crate::commands::no_mentions())
                    .ephemeral(true),
            )
            .await?;
        } else {
            let embed = serenity::CreateEmbed::new()
                .title("Command not found")
                .description(format!(
                    "I couldn't find `{query}`. Use `,help` to browse commands or `,help <command>` for usage."
                ))
                .color(EMBED_BLACK);
            ctx.send(
                poise::CreateReply::default()
                    .embed(embed)
                    .allowed_mentions(crate::commands::no_mentions())
                    .ephemeral(true),
            )
            .await?;
        }
        return Ok(());
    }

    let categories = help_categories(commands);
    let bot = ctx.http().get_user(ctx.framework().bot_id()).await.ok();
    let avatar = bot.as_ref().and_then(serenity::User::avatar_url);
    let banner = bot.as_ref().and_then(serenity::User::banner_url);
    let embed = help_home_embed(
        commands,
        categories.len(),
        avatar.as_deref(),
        banner.as_deref(),
    );
    let menu = help_menu(commands, ctx.author().id, None);
    ctx.send(
        poise::CreateReply::default()
            .embed(embed)
            .components(vec![menu])
            .allowed_mentions(crate::commands::no_mentions())
            .ephemeral(true),
    )
    .await?;
    Ok(())
}

fn help_categories(commands: &[TunesCommand]) -> BTreeMap<String, Vec<String>> {
    let mut categories = BTreeMap::new();
    for command in commands {
        if command.prefix_action.is_none() || command.hide_in_help {
            continue;
        }
        let category = command.category.as_deref().unwrap_or("Other").to_owned();
        let mut path = vec![command.name.to_string()];
        collect_help_entries(command, &mut path, categories.entry(category).or_default());
    }
    categories
}

fn collect_help_entries(command: &TunesCommand, path: &mut Vec<String>, entries: &mut Vec<String>) {
    if command.prefix_action.is_some() && !command.hide_in_help {
        entries.push(format!("`,{}`", path.join(" ")));
    }
    for subcommand in &command.subcommands {
        if subcommand.hide_in_help {
            continue;
        }
        path.push(subcommand.name.to_string());
        collect_help_entries(subcommand, path, entries);
        path.pop();
    }
}

fn count_prefix_commands(commands: &[TunesCommand]) -> usize {
    commands
        .iter()
        .filter(|command| command.prefix_action.is_some() && !command.hide_in_help)
        .map(|command| 1 + count_prefix_commands(&command.subcommands))
        .sum()
}

pub(crate) fn help_module_count(commands: &[TunesCommand]) -> usize {
    help_categories(commands).len()
}

pub(crate) fn help_home_embed(
    commands: &[TunesCommand],
    module_count: usize,
    avatar: Option<&str>,
    banner: Option<&str>,
) -> serenity::CreateEmbed {
    let mut embed = serenity::CreateEmbed::new()
        .title("📚 Tunes help")
        .description("Music, moderation, and server tools in one place.")
        .field("🏷️ Prefix", "`,`", true)
        .field(
            "📚 Commands",
            count_prefix_commands(commands).to_string(),
            true,
        )
        .field("🗂️ Modules", module_count.to_string(), true)
        .color(EMBED_BLACK)
        .footer(serenity::CreateEmbedFooter::new(
            "Choose a category below • Use ,help <command> for usage",
        ));
    if let Some(avatar) = avatar {
        embed = embed.thumbnail(avatar);
    }
    if let Some(banner) = banner {
        embed = embed.image(banner);
    }
    embed
}

pub(crate) fn help_category_embed(
    commands: &[TunesCommand],
    category: &str,
    avatar: Option<&str>,
    banner: Option<&str>,
) -> serenity::CreateEmbed {
    let categories = help_categories(commands);
    let Some(entries) = categories.get(category) else {
        return serenity::CreateEmbed::new()
            .title("⚠️ Category not found")
            .description("Choose one of the categories from the menu below.")
            .color(EMBED_BLACK);
    };

    let category_title = format!("{} {category}", crate::commands::category_emoji(category));
    let mut embed = serenity::CreateEmbed::new()
        .title("📚 Tunes help")
        .description("Music, moderation, and server tools in one place.")
        .color(EMBED_BLACK)
        .footer(serenity::CreateEmbedFooter::new(format!(
            "Use ,help <command> for usage • {} prefix commands",
            entries.len(),
        )));
    if let Some(avatar) = avatar {
        embed = embed.thumbnail(avatar);
    }
    if let Some(banner) = banner {
        embed = embed.image(banner);
    }

    let mut chunk = String::new();
    let mut field_number = 1;
    for entry in entries {
        let added_length = entry.len() + usize::from(!chunk.is_empty());
        if chunk.len() + added_length > 1000 {
            embed = embed.field(
                if field_number == 1 {
                    category_title.clone()
                } else {
                    format!("{category_title} · {field_number}")
                },
                std::mem::take(&mut chunk),
                false,
            );
            field_number += 1;
        }
        if !chunk.is_empty() {
            chunk.push(' ');
        }
        chunk.push_str(entry);
    }
    if !chunk.is_empty() {
        embed = embed.field(
            if field_number == 1 {
                category_title
            } else {
                format!("{category_title} · {field_number}")
            },
            chunk,
            false,
        );
    }
    embed
}

pub(crate) fn help_menu(
    commands: &[TunesCommand],
    owner: serenity::UserId,
    selected: Option<&str>,
) -> serenity::CreateActionRow {
    let categories = help_categories(commands);
    let mut options = vec![serenity::CreateSelectMenuOption::new("Home", "home")
        .description("Back to the Tunes help overview")
        .default_selection(selected.is_none())];
    for (category, entries) in categories.iter().take(24) {
        options.push(
            serenity::CreateSelectMenuOption::new(category, category)
                .description(format!("Browse {} commands", entries.len()))
                .default_selection(selected == Some(category.as_str())),
        );
    }
    let menu = serenity::CreateSelectMenu::new(
        format!("tunes_help:{}", owner.get()),
        serenity::CreateSelectMenuKind::String { options },
    )
    .placeholder(selected.unwrap_or("Home"))
    .min_values(1)
    .max_values(1);
    serenity::CreateActionRow::SelectMenu(menu)
}

fn find_command<'a>(
    commands: &'a [TunesCommand],
    tokens: &[&str],
) -> Option<(Vec<String>, &'a TunesCommand)> {
    let (token, rest) = tokens.split_first()?;
    let command = commands.iter().find(|command| {
        command.prefix_action.is_some()
            && (command.name.eq_ignore_ascii_case(token)
                || command
                    .aliases
                    .iter()
                    .any(|alias| alias.eq_ignore_ascii_case(token)))
    })?;
    let mut path = vec![command.name.to_string()];
    if rest.is_empty() {
        return Some((path, command));
    }
    let (subcommand_path, subcommand) = find_command(&command.subcommands, rest)?;
    path.extend(subcommand_path);
    Some((path, subcommand))
}

pub(super) fn command_help_embed(
    path: &str,
    command: &TunesCommand,
    issue: Option<&str>,
) -> serenity::CreateEmbed {
    let mut usage = format!(",{path}");
    if !command.subcommands.is_empty() {
        let child_names = command
            .subcommands
            .iter()
            .filter(|subcommand| subcommand.prefix_action.is_some() && !subcommand.hide_in_help)
            .map(|subcommand| subcommand.name.as_ref())
            .collect::<Vec<_>>();
        if !child_names.is_empty() {
            let brackets = if command.subcommand_required {
                '<'
            } else {
                '['
            };
            let closing = if command.subcommand_required {
                '>'
            } else {
                ']'
            };
            usage.push_str(&format!(" {brackets}{}{closing}", child_names.join("|")));
        }
    }
    for parameter in &command.parameters {
        let name = parameter.name.as_ref().replace('_', " ");
        if parameter.required {
            usage.push_str(&format!(" <{name}>"));
        } else {
            usage.push_str(&format!(" [{name}]"));
        }
    }

    let description = command
        .description
        .as_deref()
        .unwrap_or("Use the syntax and argument notes below to run this command.");
    let mut embed = serenity::CreateEmbed::new()
        .title(format!(
            "{} Command help: ,{path}",
            crate::commands::category_emoji(command.category.as_deref().unwrap_or("Utility"))
        ))
        .description(description)
        .color(EMBED_BLACK)
        .field("Usage", format!("`{usage}`"), false);

    if let Some(issue) = issue {
        embed = embed.field("What went wrong", issue, false);
    }
    if !command.parameters.is_empty() {
        let arguments = command
            .parameters
            .iter()
            .map(|parameter| {
                let requirement = if parameter.required {
                    "Required"
                } else {
                    "Optional"
                };
                match parameter.description.as_deref() {
                    Some(description) => {
                        format!("`{}` · {requirement} — {description}", parameter.name)
                    }
                    None => format!("`{}` · {requirement}", parameter.name),
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        embed = embed.field("Arguments", arguments, false);
    }
    if let Some(details) = command.help_text.as_deref() {
        embed = embed.field("How to use it", details, false);
    }
    if !command.aliases.is_empty() {
        embed = embed.field(
            "Aliases",
            command
                .aliases
                .iter()
                .map(|alias| format!("`,{alias}`"))
                .collect::<Vec<_>>()
                .join(", "),
            false,
        );
    }
    if !command.subcommands.is_empty() {
        let subcommands = command
            .subcommands
            .iter()
            .filter(|subcommand| subcommand.prefix_action.is_some() && !subcommand.hide_in_help)
            .map(|subcommand| {
                let description = subcommand
                    .description
                    .as_deref()
                    .map(|description| format!(" — {description}"))
                    .unwrap_or_default();
                format!("`,{path} {}`{description}", subcommand.name)
            })
            .collect::<Vec<_>>()
            .join("\n");
        if !subcommands.is_empty() {
            embed = embed.field("Subcommands", subcommands, false);
        }
    }
    embed.footer(serenity::CreateEmbedFooter::new(
        "Use the comma prefix. Example: ,help play",
    ))
}

#[poise::command(
    slash_command,
    prefix_command,
    aliases("latency"),
    category = "General"
)]
pub async fn ping(ctx: Context<'_>) -> Result<(), Error> {
    let embed = serenity::CreateEmbed::new()
        .title("🏓 Pong!")
        .description("Tunes is online.")
        .color(EMBED_BLACK);
    ctx.send(
        poise::CreateReply::default()
            .embed(embed)
            .allowed_mentions(crate::commands::no_mentions())
            .ephemeral(true),
    )
    .await?;
    Ok(())
}

#[poise::command(
    slash_command,
    prefix_command,
    aliases("bleed", "botinfo"),
    category = "General"
)]
pub async fn about(ctx: Context<'_>) -> Result<(), Error> {
    let embed = serenity::CreateEmbed::new()
        .title("🎵 About Tunes")
        .description("A Rust Discord bot for music, moderation, and community tools.")
        .color(EMBED_BLACK);
    ctx.send(
        poise::CreateReply::default()
            .embed(embed)
            .allowed_mentions(crate::commands::no_mentions())
            .ephemeral(true),
    )
    .await?;
    Ok(())
}

#[poise::command(
    slash_command,
    prefix_command,
    aliases("ui", "whois", "info"),
    category = "Utility"
)]
pub async fn userinfo(
    ctx: Context<'_>,
    #[description = "Member to inspect; defaults to you"] user: Option<serenity::User>,
) -> Result<(), Error> {
    let user = user.unwrap_or_else(|| ctx.author().clone());
    let created = user.created_at().unix_timestamp();
    let mut embed = serenity::CreateEmbed::new()
        .title(format!("👤 {}", user.name))
        .description(format!(
            "**ID:** `{}`\n**Account created:** <t:{created}:F>",
            user.id
        ))
        .color(EMBED_BLACK);
    if let Some(avatar) = user.avatar_url() {
        embed = embed.thumbnail(avatar);
    }
    ctx.send(
        poise::CreateReply::default()
            .embed(embed)
            .allowed_mentions(crate::commands::no_mentions())
            .ephemeral(true),
    )
    .await?;
    Ok(())
}

#[poise::command(prefix_command, aliases("pfp", "av"), category = "Utility")]
pub async fn avatar(
    ctx: Context<'_>,
    #[description = "Member whose avatar to show"] user: Option<serenity::User>,
) -> Result<(), Error> {
    let user = user.unwrap_or_else(|| ctx.author().clone());
    match user.avatar_url() {
        Some(url) => {
            let embed = serenity::CreateEmbed::new()
                .title(format!("🖼️ {}'s avatar", user.name))
                .description(format!("[Open image]({url})"))
                .image(url)
                .color(EMBED_BLACK);
            ctx.send(
                poise::CreateReply::default()
                    .embed(embed)
                    .allowed_mentions(crate::commands::no_mentions())
                    .ephemeral(true),
            )
            .await?
        }
        None => {
            crate::commands::send_embed(ctx, format!("**{}** has no custom avatar.", user.name))
                .await?
        }
    };
    Ok(())
}

#[poise::command(prefix_command, aliases("userbanner", "ub"), category = "Utility")]
pub async fn banner(
    ctx: Context<'_>,
    #[description = "Member whose banner to show"] user: Option<serenity::User>,
) -> Result<(), Error> {
    let user = user.unwrap_or_else(|| ctx.author().clone());
    let full_user = ctx.http().get_user(user.id).await?;
    match full_user.banner_url() {
        Some(url) => {
            let embed = serenity::CreateEmbed::new()
                .title(format!("🖼️ {}'s profile banner", full_user.name))
                .description(format!("[Open image]({url})"))
                .image(url)
                .color(EMBED_BLACK);
            ctx.send(
                poise::CreateReply::default()
                    .embed(embed)
                    .allowed_mentions(crate::commands::no_mentions())
                    .ephemeral(true),
            )
            .await?
        }
        None => {
            crate::commands::send_embed(
                ctx,
                format!("**{}** has no profile banner.", full_user.name),
            )
            .await?
        }
    };
    Ok(())
}

#[poise::command(prefix_command, aliases("away"), category = "Utility")]
pub async fn afk(
    ctx: Context<'_>,
    #[rest]
    #[description = "Reason for being away, or 'off' to clear"]
    reason: Option<String>,
) -> Result<(), Error> {
    crate::events::set_afk(ctx, reason).await
}

#[poise::command(slash_command, prefix_command, aliases("si"), category = "Utility")]
pub async fn serverinfo(ctx: Context<'_>) -> Result<(), Error> {
    let Some(guild_id) = ctx.guild_id() else {
        crate::commands::send_embed(ctx, "Use this command in a server.").await?;
        return Ok(());
    };

    let (guild, channels) = tokio::try_join!(
        ctx.http().get_guild_with_counts(guild_id),
        ctx.http().get_channels(guild_id),
    )?;
    let text_channels = channels
        .iter()
        .filter(|channel| {
            matches!(
                channel.kind,
                serenity::ChannelType::Text
                    | serenity::ChannelType::News
                    | serenity::ChannelType::Forum
            )
        })
        .count();
    let voice_channels = channels
        .iter()
        .filter(|channel| channel.kind == serenity::ChannelType::Voice)
        .count();
    let stage_channels = channels
        .iter()
        .filter(|channel| channel.kind == serenity::ChannelType::Stage)
        .count();
    let categories = channels
        .iter()
        .filter(|channel| channel.kind == serenity::ChannelType::Category)
        .count();
    let created = guild_id.created_at().unix_timestamp();
    let members = guild
        .approximate_member_count
        .map(|count| count.to_string())
        .unwrap_or_else(|| "Unavailable".to_owned());
    let boost_count = guild.premium_subscription_count.unwrap_or(0);
    let boost_tier = format!("{:?}", guild.premium_tier).replace("Tier", "Tier ");
    let mut embed = serenity::CreateEmbed::new()
        .title(format!("🏠 {}", guild.name))
        .description(
            guild
                .description
                .clone()
                .unwrap_or_else(|| "Server overview".to_owned()),
        )
        .field("Owner", format!("<@{}>", guild.owner_id), true)
        .field(
            "Created",
            format!("<t:{created}:F>\n<t:{created}:R>"),
            true,
        )
        .field("Members", members, true)
        .field(
            "Channels",
            format!(
                "Text: **{text_channels}**\nVoice: **{voice_channels}**\nStage: **{stage_channels}**\nCategories: **{categories}**"
            ),
            true,
        )
        .field(
            "Community",
            format!(
                "Roles: **{}**\nEmojis: **{}**\nStickers: **{}**",
                guild.roles.len().saturating_sub(1),
                guild.emojis.len(),
                guild.stickers.len()
            ),
            true,
        )
        .field(
            "Boosts",
            format!(
                "Tier **{}** · **{}** boost{}",
                boost_tier,
                boost_count,
                if boost_count == 1 { "" } else { "s" }
            ),
            true,
        )
        .color(EMBED_BLACK);
    if let Some(icon) = guild.icon_url() {
        embed = embed.thumbnail(icon);
    }
    if let Some(banner) = guild.banner_url() {
        embed = embed.image(banner);
    }
    embed = embed.footer(serenity::CreateEmbedFooter::new(format!(
        "Server ID: {}",
        guild.id
    )));
    ctx.send(
        poise::CreateReply::default()
            .embed(embed)
            .allowed_mentions(crate::commands::no_mentions())
            .ephemeral(true),
    )
    .await?;
    Ok(())
}
