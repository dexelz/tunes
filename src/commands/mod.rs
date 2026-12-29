pub(crate) mod aliases;
mod archive_compat;
mod automations;
mod community;
mod economy;
pub(crate) mod general;
mod giveaways;
mod leveling;
pub(crate) mod logging;
mod moderation;
mod music;
mod purge;
mod random;
mod reminders;
mod server_tools;
mod settings;
pub(crate) mod voice;

pub type Error = Box<dyn std::error::Error + Send + Sync>;
pub type Context<'a> = poise::Context<'a, crate::state::BotData, Error>;

pub fn category_emoji(category: &str) -> &'static str {
    match category.to_ascii_lowercase().as_str() {
        "general" => "📘",
        "information" | "utility" => "ℹ️",
        "moderation" => "🛡️",
        "configuration" => "⚙️",
        "voice" => "🔊",
        "music" => "🎵",
        "fun" => "🎲",
        "economy" => "🪙",
        "community" => "💬",
        "leveling" => "⭐",
        _ => "📌",
    }
}

fn title_emoji(title: &str) -> &'static str {
    let title = title.to_ascii_lowercase();
    if [
        "invalid",
        "failed",
        "error",
        "not found",
        "unavailable",
        "required",
    ]
    .iter()
    .any(|word| title.contains(word))
    {
        "⚠️"
    } else if title.contains("giveaway") {
        "🎉"
    } else if title.contains("poll") {
        "📊"
    } else if title.contains("music") || title.contains("track") || title.contains("queue") {
        "🎵"
    } else if title.contains("voice") || title.contains("room") {
        "🔊"
    } else if title.contains("reminder") {
        "⏰"
    } else if title.contains("level") || title.contains("rank") || title.contains("xp") {
        "⭐"
    } else if title.contains("welcome") || title.contains("join") {
        "👋"
    } else if title.contains("server") || title.contains("guild") {
        "🏠"
    } else if ["warn", "ban", "kick", "timeout", "moderation", "case"]
        .iter()
        .any(|word| title.contains(word))
    {
        "🛡️"
    } else if [
        "role",
        "channel",
        "prefix",
        "settings",
        "alias",
        "automation",
    ]
    .iter()
    .any(|word| title.contains(word))
    {
        "⚙️"
    } else if title.contains("afk") {
        "💤"
    } else if ["user", "member", "avatar"]
        .iter()
        .any(|word| title.contains(word))
    {
        "👤"
    } else if title.contains("banner") || title.contains("image") {
        "🖼️"
    } else if title.contains("log") {
        "🧾"
    } else if title.contains("help") || title.contains("about") || title.contains("command") {
        "📘"
    } else {
        "✅"
    }
}

fn command_display_name(name: &str) -> String {
    match name.to_ascii_lowercase().as_str() {
        "voicemaster" => "VoiceMaster".to_owned(),
        "userinfo" => "User Info".to_owned(),
        "serverinfo" => "Server Info".to_owned(),
        "nowplaying" => "Now Playing".to_owned(),
        "clearwarnings" => "Clear Warnings".to_owned(),
        "autodelete" => "Auto Delete".to_owned(),
        "antiinvite" => "Anti Invite".to_owned(),
        "hackban" => "Ban by ID".to_owned(),
        "editsnipe" => "Edit Snipe".to_owned(),
        "joindm" => "Join DM".to_owned(),
        "8ball" | "eight_ball" => "8 Ball".to_owned(),
        "afk" | "faq" | "xp" => name.to_ascii_uppercase(),
        _ => name
            .split(['_', '-'])
            .map(|part| {
                let mut chars = part.chars();
                chars
                    .next()
                    .map(|first| first.to_uppercase().collect::<String>() + chars.as_str())
                    .unwrap_or_default()
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

fn command_title(ctx: Context<'_>) -> String {
    let category = ctx.command().category.as_deref().unwrap_or("Utility");
    let path = ctx
        .command_tree()
        .iter()
        .map(|command| command_display_name(command.name.as_ref()))
        .collect::<Vec<_>>()
        .join(" · ");
    format!("{} {path}", category_emoji(category))
}

pub fn themed_embed(
    title: impl Into<String>,
    description: impl Into<String>,
) -> poise::serenity_prelude::CreateEmbed {
    let title = title.into();
    poise::serenity_prelude::CreateEmbed::new()
        .title(format!("{} {title}", title_emoji(&title)))
        .description(description)
        .color((0, 0, 0))
        .footer(poise::serenity_prelude::CreateEmbedFooter::new("Tunes"))
}

pub fn no_mentions() -> poise::serenity_prelude::CreateAllowedMentions {
    poise::serenity_prelude::CreateAllowedMentions::new()
        .everyone(false)
        .all_roles(false)
        .all_users(false)
}

pub async fn send_embed<'a>(
    ctx: Context<'a>,
    message: impl Into<String>,
) -> Result<poise::ReplyHandle<'a>, poise::serenity_prelude::Error> {
    let embed = poise::serenity_prelude::CreateEmbed::new()
        .title(command_title(ctx))
        .description(message)
        .color((0, 0, 0))
        .footer(poise::serenity_prelude::CreateEmbedFooter::new("Tunes"));
    ctx.send(
        poise::CreateReply::default()
            .embed(embed)
            .allowed_mentions(no_mentions()),
    )
    .await
}

/// Delete a prefix invocation after its action succeeds. Slash interactions have no
/// user message to remove. A missing Manage Messages permission is logged but does
/// not undo an action that has already completed.
pub async fn delete_invocation(ctx: Context<'_>) {
    if let poise::Context::Prefix(prefix_ctx) = ctx {
        if let Err(error) = prefix_ctx.msg.delete(ctx.serenity_context()).await {
            tracing::debug!(
                %error,
                command = %ctx.command().name,
                "Could not delete the successful prefix command message"
            );
        }
    }
}

/// Clean up a successful prefix command, then post its embed result.
pub async fn send_clean_result<'a>(
    ctx: Context<'a>,
    message: impl Into<String>,
) -> Result<poise::ReplyHandle<'a>, poise::serenity_prelude::Error> {
    delete_invocation(ctx).await;
    send_embed(ctx, message).await
}

pub async fn send_titled_embed<'a>(
    ctx: Context<'a>,
    title: impl Into<String>,
    description: impl Into<String>,
) -> Result<poise::ReplyHandle<'a>, poise::serenity_prelude::Error> {
    ctx.send(
        poise::CreateReply::default()
            .embed(themed_embed(title, description))
            .allowed_mentions(no_mentions()),
    )
    .await
}

pub fn dynamic_prefix<'a>(
    ctx: poise::PartialContext<'a, crate::state::BotData, Error>,
) -> poise::BoxFuture<'a, Result<Option<std::borrow::Cow<'static, str>>, Error>> {
    Box::pin(async move {
        let prefix = if let Some(guild_id) = ctx.guild_id {
            sqlx::query_scalar::<_, String>("SELECT prefix FROM guild_prefixes WHERE guild_id = ?")
                .bind(guild_id.to_string())
                .fetch_optional(&ctx.framework.user_data.db)
                .await?
        } else {
            None
        };
        Ok(Some(std::borrow::Cow::Owned(
            prefix.unwrap_or_else(|| ",".to_owned()),
        )))
    })
}

pub fn all() -> Vec<poise::Command<crate::state::BotData, Error>> {
    vec![
        general::help(),
        general::about(),
        general::ping(),
        general::serverinfo(),
        general::userinfo(),
        general::avatar(),
        general::banner(),
        general::afk(),
        archive_compat::faq(),
        archive_compat::invite(),
        archive_compat::inviteinfo(),
        archive_compat::membercount(),
        archive_compat::members(),
        archive_compat::roleinfo(),
        archive_compat::icon(),
        archive_compat::serverbanner(),
        archive_compat::uptime(),
        archive_compat::prefix(),
        automations::antiinvite(),
        automations::autodelete(),
        automations::autorole(),
        automations::welcome(),
        automations::joindm(),
        archive_compat::randomnumber(),
        archive_compat::google(),
        archive_compat::spotify(),
        archive_compat::xsearch(),
        archive_compat::appstore(),
        archive_compat::urban(),
        archive_compat::image(),
        archive_compat::snipe(),
        archive_compat::editsnipe(),
        archive_compat::jumbo(),
        archive_compat::createembed(),
        archive_compat::pin(),
        archive_compat::unpin(),
        archive_compat::firstmessage(),
        aliases::alias(),
        logging::logs(),
        community::poll(),
        giveaways::giveaway(),
        leveling::level(),
        voice::voicemaster(),
        music::join(),
        music::leave(),
        music::play(),
        music::queue(),
        music::skip(),
        music::pause(),
        music::resume(),
        music::stop(),
        music::volume(),
        music::nowplaying(),
        music::seek(),
        music::repeat(),
        reminders::reminder(),
        economy::balance(),
        economy::daily(),
        economy::work(),
        economy::beg(),
        economy::profession(),
        economy::transfer(),
        economy::leaderboard(),
        economy::eco(),
        random::eight_ball(),
        random::choice(),
        random::color(),
        random::wyr(),
        random::ship(),
        random::random(),
        settings::settings(),
        moderation::ban(),
        moderation::hackban(),
        moderation::kick(),
        moderation::unban(),
        moderation::warn(),
        moderation::warnings(),
        moderation::cases(),
        moderation::clearwarnings(),
        moderation::unwarn(),
        moderation::softban(),
        moderation::timeout(),
        moderation::untimeout(),
        purge::purge_root(),
        purge::clear_messages(),
        purge::botclear(),
        purge::purgeuser(),
        server_tools::nickname(),
        server_tools::rename(),
        server_tools::role(),
        server_tools::rolecreate(),
        server_tools::roleremove(),
        server_tools::slowmode(),
        server_tools::lock(),
        server_tools::unlock(),
        server_tools::hide(),
        server_tools::unhide(),
    ]
}

pub fn handle_error<'a>(
    error: poise::FrameworkError<'a, crate::state::BotData, Error>,
) -> poise::BoxFuture<'a, ()> {
    aliases::handle_error(error)
}

pub async fn run_reminder_scheduler(
    db: sqlx::SqlitePool,
    http: std::sync::Arc<poise::serenity_prelude::Http>,
) {
    reminders::run_scheduler(db, http).await;
}

pub async fn run_giveaway_scheduler(
    db: sqlx::SqlitePool,
    http: std::sync::Arc<poise::serenity_prelude::Http>,
) {
    giveaways::run_scheduler(db, http).await;
}

pub async fn run_poll_scheduler(
    db: sqlx::SqlitePool,
    http: std::sync::Arc<poise::serenity_prelude::Http>,
) {
    community::run_scheduler(db, http).await;
}
