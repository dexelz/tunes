use super::{Context, Error};
use sqlx::Row;

#[poise::command(
    prefix_command,
    aliases("aliases"),
    subcommands("alias_add", "alias_remove", "alias_list"),
    subcommand_required,
    category = "Configuration"
)]
pub async fn alias(_ctx: Context<'_>) -> Result<(), Error> {
    Ok(())
}

#[poise::command(prefix_command, rename = "add", required_permissions = "MANAGE_GUILD")]
async fn alias_add(
    ctx: Context<'_>,
    #[description = "Shortcut name, like h or l"] name: String,
    #[rest]
    #[description = "Target command, like help or role add"]
    target: String,
) -> Result<(), Error> {
    let Some(guild_id) = ctx.guild_id() else {
        crate::commands::send_embed(ctx, "Command aliases can only be configured in a server.")
            .await?;
        return Ok(());
    };
    let name = name.trim().to_ascii_lowercase();
    if name.is_empty()
        || name.len() > 24
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"_-".contains(&byte))
    {
        crate::commands::send_embed(ctx, "Alias names must be 1 to 24 characters and use lowercase letters, numbers, `_`, or `-`.")
            .await?;
        return Ok(());
    }
    let target = target.trim();
    if target.is_empty() || target.len() > 200 || target.starts_with(',') {
        crate::commands::send_embed(
            ctx,
            "Give me a command target without the comma, such as `help` or `role add`.",
        )
        .await?;
        return Ok(());
    }
    if name == "alias"
        || name == "aliases"
        || command_name_exists(&ctx.framework().options().commands, &name)
    {
        crate::commands::send_embed(ctx, "That name is already used by a built-in command.")
            .await?;
        return Ok(());
    }
    let tokens = target.split_whitespace().collect::<Vec<_>>();
    if tokens.iter().any(|token| token.starts_with(','))
        || !valid_target(&ctx.framework().options().commands, &tokens)
    {
        crate::commands::send_embed(ctx, "I couldn't find that prefix command path. Use a command or command group, such as `help`, `lock`, `role add`, or `voicemaster` (then run `,vm setup`).")
            .await?;
        return Ok(());
    }
    if tokens.first().is_some_and(|token| {
        token.eq_ignore_ascii_case("alias") || token.eq_ignore_ascii_case("aliases")
    }) {
        crate::commands::send_embed(
            ctx,
            "Aliases can target built-in commands, not other aliases.",
        )
        .await?;
        return Ok(());
    }
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM command_aliases WHERE guild_id = ?")
        .bind(guild_id.to_string())
        .fetch_one(&ctx.data().db)
        .await?;
    let existing: Option<String> =
        sqlx::query_scalar("SELECT alias FROM command_aliases WHERE guild_id = ? AND alias = ?")
            .bind(guild_id.to_string())
            .bind(&name)
            .fetch_optional(&ctx.data().db)
            .await?;
    if existing.is_none() && count >= 50 {
        crate::commands::send_embed(
            ctx,
            "This server has reached the 50 alias limit. Remove an alias before adding another.",
        )
        .await?;
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO command_aliases (guild_id, alias, target, created_by)
         VALUES (?, ?, ?, ?)
         ON CONFLICT(guild_id, alias) DO UPDATE SET
           target = excluded.target, created_by = excluded.created_by,
           created_at = CURRENT_TIMESTAMP",
    )
    .bind(guild_id.to_string())
    .bind(&name)
    .bind(target)
    .bind(ctx.author().id.to_string())
    .execute(&ctx.data().db)
    .await?;
    crate::commands::send_embed(ctx, format!("Saved `,{name}` → `,{target}`.")).await?;
    Ok(())
}

#[poise::command(
    prefix_command,
    rename = "remove",
    required_permissions = "MANAGE_GUILD"
)]
async fn alias_remove(
    ctx: Context<'_>,
    #[description = "Alias name to remove"] name: String,
) -> Result<(), Error> {
    let Some(guild_id) = ctx.guild_id() else {
        crate::commands::send_embed(ctx, "Use this command in a server.").await?;
        return Ok(());
    };
    let removed = sqlx::query("DELETE FROM command_aliases WHERE guild_id = ? AND alias = ?")
        .bind(guild_id.to_string())
        .bind(name.trim().to_ascii_lowercase())
        .execute(&ctx.data().db)
        .await?
        .rows_affected();
    if removed == 0 {
        crate::commands::send_embed(ctx, "That alias was not found.").await?;
    } else {
        crate::commands::send_embed(ctx, format!("Removed alias `,{}`.", name.trim())).await?;
    }
    Ok(())
}

#[poise::command(prefix_command, rename = "list")]
async fn alias_list(ctx: Context<'_>) -> Result<(), Error> {
    let Some(guild_id) = ctx.guild_id() else {
        crate::commands::send_embed(ctx, "Use this command in a server.").await?;
        return Ok(());
    };
    let rows = sqlx::query(
        "SELECT alias, target FROM command_aliases WHERE guild_id = ? ORDER BY alias LIMIT 50",
    )
    .bind(guild_id.to_string())
    .fetch_all(&ctx.data().db)
    .await?;
    if rows.is_empty() {
        crate::commands::send_embed(
            ctx,
            "This server has no custom aliases. Add one with `,alias add h help`.",
        )
        .await?;
        return Ok(());
    }
    let mut lines = vec!["**Server command aliases**".to_owned()];
    for row in rows {
        let name: String = row.try_get("alias")?;
        let target: String = row.try_get("target")?;
        lines.push(format!("`,{name}` → `,{target}`"));
    }
    crate::commands::send_embed(ctx, lines.join("\n")).await?;
    Ok(())
}

fn command_name_exists(
    commands: &[poise::Command<crate::state::BotData, Error>],
    name: &str,
) -> bool {
    commands.iter().any(|command| {
        command.name.eq_ignore_ascii_case(name)
            || command
                .aliases
                .iter()
                .any(|alias| alias.eq_ignore_ascii_case(name))
            || command_name_exists(&command.subcommands, name)
    })
}

fn valid_target(
    commands: &[poise::Command<crate::state::BotData, Error>],
    tokens: &[&str],
) -> bool {
    if tokens.is_empty() {
        return false;
    }
    let mut siblings = commands;
    let mut selected = None;
    for (index, token) in tokens.iter().enumerate() {
        let Some(command) = siblings.iter().find(|command| {
            command.name.eq_ignore_ascii_case(token)
                || command
                    .aliases
                    .iter()
                    .any(|alias| alias.eq_ignore_ascii_case(token))
        }) else {
            return false;
        };
        selected = Some(command);
        if index + 1 < tokens.len() {
            if command.subcommands.is_empty() {
                return false;
            }
            siblings = &command.subcommands;
        }
    }
    let Some(command) = selected else {
        return false;
    };
    // A group root is a valid alias target: `,vm setup` expands to
    // `,voicemaster setup` and is resolved by Poise during dispatch.
    command.prefix_action.is_some()
}

pub(crate) fn handle_error<'a>(
    error: poise::FrameworkError<'a, crate::state::BotData, Error>,
) -> poise::BoxFuture<'a, ()> {
    Box::pin(async move {
        if let poise::FrameworkError::UnknownCommand {
            msg,
            content_start,
            framework,
            trigger,
            ..
        } = &error
        {
            let framework = *framework;
            let content_start = *content_start as usize;
            let trigger = *trigger;
            let command_text = msg
                .content
                .get(content_start..)
                .unwrap_or_default()
                .trim_start();
            let mut pieces = command_text.splitn(2, char::is_whitespace);
            let alias_name = pieces.next().unwrap_or_default().to_ascii_lowercase();
            let args = pieces.next().unwrap_or_default().trim_start();
            if let Some(guild_id) = msg.guild_id {
                let target = sqlx::query_scalar::<_, String>(
                    "SELECT target FROM command_aliases WHERE guild_id = ? AND alias = ?",
                )
                .bind(guild_id.to_string())
                .bind(&alias_name)
                .fetch_optional(&framework.user_data.db)
                .await;
                match target {
                    Ok(Some(target)) => {
                        let mut rewritten = (*msg).clone();
                        let comma_prefix = msg.content.get(..content_start).unwrap_or(",");
                        rewritten.content = if args.is_empty() {
                            format!("{comma_prefix}{target}")
                        } else {
                            format!("{comma_prefix}{target} {args}")
                        };
                        let invocation_data = tokio::sync::Mutex::new(
                            Box::new(()) as Box<dyn std::any::Any + Send + Sync>
                        );
                        let mut command_tree = Vec::new();
                        if let Err(dispatch_error) = poise::dispatch::dispatch_message(
                            framework,
                            &rewritten,
                            trigger,
                            &invocation_data,
                            &mut command_tree,
                        )
                        .await
                        {
                            handle_error(dispatch_error).await;
                        }
                        return;
                    }
                    Ok(None) => {}
                    Err(error) => {
                        tracing::warn!(%error, guild_id = %guild_id, alias = %alias_name, "Could not load command alias");
                    }
                }
            }
        }

        match error {
            poise::FrameworkError::ArgumentParse {
                ctx, input, error, ..
            } => {
                let path = ctx
                    .command_tree()
                    .iter()
                    .map(|command| command.name.as_ref())
                    .collect::<Vec<_>>()
                    .join(" ");
                let issue = match input {
                    Some(input) => format!("Cannot parse `{input}`: {error}"),
                    None => error.to_string(),
                };
                let embed = super::general::command_help_embed(&path, ctx.command(), Some(&issue));
                if let Err(send_error) = ctx
                    .send(
                        poise::CreateReply::default()
                            .embed(embed)
                            .allowed_mentions(crate::commands::no_mentions())
                            .ephemeral(true),
                    )
                    .await
                {
                    tracing::error!(%send_error, "Could not report command usage error");
                }
            }
            poise::FrameworkError::SubcommandRequired { ctx, .. } => {
                let path = ctx
                    .command_tree()
                    .iter()
                    .map(|command| command.name.as_ref())
                    .collect::<Vec<_>>()
                    .join(" ");
                let embed = super::general::command_help_embed(
                    &path,
                    ctx.command(),
                    Some("Choose one of the subcommands shown below."),
                );
                if let Err(send_error) = ctx
                    .send(
                        poise::CreateReply::default()
                            .embed(embed)
                            .allowed_mentions(crate::commands::no_mentions())
                            .ephemeral(true),
                    )
                    .await
                {
                    tracing::error!(%send_error, "Could not report required subcommand");
                }
            }
            poise::FrameworkError::Command { ctx, error, .. } => {
                tracing::error!(%error, command = %ctx.command().name, "Command execution failed");
                send_command_error(
                    ctx,
                    "Command failed",
                    "I couldn't complete that command. Try again, and ask a server admin if it keeps happening.",
                )
                .await;
            }
            poise::FrameworkError::CommandPanic { ctx, .. } => {
                send_command_error(
                    ctx,
                    "Unexpected error",
                    "Something went wrong while running this command. Please try again later.",
                )
                .await;
            }
            poise::FrameworkError::CooldownHit {
                ctx,
                remaining_cooldown,
                ..
            } => {
                send_command_error(
                    ctx,
                    "Slow down",
                    format!(
                        "Try that command again in {} second(s).",
                        remaining_cooldown.as_secs().max(1)
                    ),
                )
                .await;
            }
            poise::FrameworkError::MissingBotPermissions {
                ctx,
                missing_permissions,
                ..
            } => {
                send_command_error(
                    ctx,
                    "Tunes needs more permissions",
                    format!("Grant Tunes: `{missing_permissions}` and try again."),
                )
                .await;
            }
            poise::FrameworkError::MissingUserPermissions {
                ctx,
                missing_permissions,
                ..
            } => {
                let detail = missing_permissions
                    .map(|permissions| format!("You need `{permissions}` to run this command."))
                    .unwrap_or_else(|| {
                        "I couldn't verify your permissions, so I stopped safely.".to_owned()
                    });
                send_command_error(ctx, "Permission required", detail).await;
            }
            poise::FrameworkError::PermissionFetchFailed { ctx, .. } => {
                send_command_error(
                    ctx,
                    "Could not check permissions",
                    "Discord did not provide the permissions needed to run this command. Try again later.",
                )
                .await;
            }
            poise::FrameworkError::NotAnOwner { ctx, .. } => {
                send_command_error(
                    ctx,
                    "Owner only",
                    "Only a Tunes owner can use this command.",
                )
                .await;
            }
            poise::FrameworkError::GuildOnly { ctx, .. } => {
                send_command_error(ctx, "Server only", "Use this command in a Discord server.")
                    .await;
            }
            poise::FrameworkError::DmOnly { ctx, .. } => {
                send_command_error(
                    ctx,
                    "Direct message only",
                    "Use this command in a direct message.",
                )
                .await;
            }
            poise::FrameworkError::NsfwOnly { ctx, .. } => {
                send_command_error(
                    ctx,
                    "Age-restricted channel required",
                    "Use this command in an age-restricted channel.",
                )
                .await;
            }
            poise::FrameworkError::CommandCheckFailed { ctx, error, .. } => {
                if let Some(error) = error {
                    tracing::warn!(%error, command = %ctx.command().name, "Command check failed");
                }
                send_command_error(
                    ctx,
                    "Command unavailable",
                    "A required check did not pass, so Tunes stopped this command.",
                )
                .await;
            }
            poise::FrameworkError::CommandStructureMismatch {
                ctx, description, ..
            } => {
                tracing::error!(%description, command = %ctx.command().name, "Slash command structure mismatch");
                send_command_error(
                    ctx.into(),
                    "Command needs refreshing",
                    "Discord sent an outdated command definition. Try again later or use the prefix command.",
                )
                .await;
            }
            poise::FrameworkError::Setup { error, .. } => {
                tracing::error!(%error, "Tunes setup failed");
            }
            poise::FrameworkError::EventHandler { error, event, .. } => {
                tracing::error!(%error, event = %event.snake_case_name(), "Event handler failed");
            }
            poise::FrameworkError::DynamicPrefix { error, msg, .. } => {
                tracing::error!(%error, message = %msg.content, "Dynamic prefix failed");
            }
            poise::FrameworkError::UnknownCommand {
                msg, content_start, ..
            } => {
                let content = msg
                    .content
                    .get(content_start as usize..)
                    .unwrap_or_default();
                tracing::debug!(command = %content.trim(), "Unrecognized prefix command");
            }
            poise::FrameworkError::UnknownInteraction { interaction, .. } => {
                tracing::warn!(command = %interaction.data.name, "Unknown slash command interaction");
            }
            poise::FrameworkError::NonCommandMessage { error, .. } => {
                tracing::warn!(%error, "Non-command message handler failed");
            }
            poise::FrameworkError::__NonExhaustive(never) => match never {},
        }
    })
}

async fn send_command_error(
    ctx: Context<'_>,
    title: impl Into<String>,
    description: impl Into<String>,
) {
    let reply = poise::CreateReply::default()
        .embed(crate::commands::themed_embed(title, description))
        .allowed_mentions(crate::commands::no_mentions())
        .ephemeral(true);
    if let Err(send_error) = ctx.send(reply).await {
        tracing::error!(%send_error, "Could not report command error");
    }
}
