use super::{Context, Error};
use poise::serenity_prelude as serenity;
use rand::seq::SliceRandom;
use rand::Rng;
use std::hash::{Hash, Hasher};

async fn eight_ball_impl(ctx: Context<'_>, question: String) -> Result<(), Error> {
    const ANSWERS: &[&str] = &[
        "It is certain.",
        "Without a doubt.",
        "Yes, definitely.",
        "You may rely on it.",
        "Signs point to yes.",
        "Ask again later.",
        "Cannot predict that right now.",
        "The outlook is uncertain.",
        "Don't count on it.",
        "Very doubtful.",
    ];
    let answer = ANSWERS
        .choose(&mut rand::thread_rng())
        .copied()
        .unwrap_or("Ask again later.");
    crate::commands::send_embed(ctx, format!("**{question}**\n{answer}")).await?;
    Ok(())
}

async fn choice_impl(ctx: Context<'_>, options: String) -> Result<(), Error> {
    let choices: Vec<&str> = options
        .split(',')
        .map(str::trim)
        .filter(|choice| !choice.is_empty())
        .collect();
    if choices.len() < 2 {
        crate::commands::send_embed(ctx, "Give me at least two choices separated by commas.")
            .await?;
        return Ok(());
    }
    let selected = choices
        .choose(&mut rand::thread_rng())
        .copied()
        .unwrap_or(choices[0]);
    crate::commands::send_embed(ctx, format!("I choose: **{selected}**")).await?;
    Ok(())
}

async fn color_impl(ctx: Context<'_>) -> Result<(), Error> {
    let rgb = {
        let mut rng = rand::thread_rng();
        (
            rng.gen_range(0..=255_u8),
            rng.gen_range(0..=255_u8),
            rng.gen_range(0..=255_u8),
        )
    };
    let hex = format!("#{:02X}{:02X}{:02X}", rgb.0, rgb.1, rgb.2);
    crate::commands::send_embed(
        ctx,
        format!(
            "Random color: **{hex}** · RGB({}, {}, {})",
            rgb.0, rgb.1, rgb.2
        ),
    )
    .await?;
    Ok(())
}

async fn wyr_impl(ctx: Context<'_>) -> Result<(), Error> {
    const QUESTIONS: &[(&str, &str)] = &[
        ("Explore the ocean", "Explore outer space"),
        (
            "Always arrive 10 minutes early",
            "Always arrive 10 minutes late",
        ),
        ("Give up music for a year", "Give up movies for a year"),
        ("Travel to the past", "Travel to the future"),
        ("Have more time", "Have more money"),
    ];
    let (left, right) = QUESTIONS
        .choose(&mut rand::thread_rng())
        .copied()
        .unwrap_or(QUESTIONS[0]);
    crate::commands::send_embed(
        ctx,
        format!("Would you rather…\n**A.** {left}\n**B.** {right}"),
    )
    .await?;
    Ok(())
}

async fn ship_impl(
    ctx: Context<'_>,
    first: Option<serenity::User>,
    second: Option<serenity::User>,
) -> Result<(), Error> {
    let first = first.unwrap_or_else(|| ctx.author().clone());
    let second = second.unwrap_or_else(|| ctx.author().clone());
    let (low, high) = if first.id.get() <= second.id.get() {
        (first.id.get(), second.id.get())
    } else {
        (second.id.get(), first.id.get())
    };
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (low, high).hash(&mut hasher);
    let score = hasher.finish() % 101;
    crate::commands::send_embed(
        ctx,
        format!(
            "**{}** + **{}**: **{score}%** compatibility",
            first.name, second.name
        ),
    )
    .await?;
    Ok(())
}

/// Random choice and fun tools.
#[poise::command(
    slash_command,
    subcommands("eight_ball_slash", "choice_slash", "color_slash", "wyr_slash"),
    subcommand_required,
    category = "Fun"
)]
pub async fn random(_ctx: Context<'_>) -> Result<(), Error> {
    Ok(())
}

#[poise::command(slash_command, rename = "8ball", category = "Fun")]
async fn eight_ball_slash(
    ctx: Context<'_>,
    #[description = "Question for the magic 8-ball"] question: String,
) -> Result<(), Error> {
    eight_ball_impl(ctx, question).await
}

#[poise::command(slash_command, rename = "choice", category = "Fun")]
async fn choice_slash(
    ctx: Context<'_>,
    #[description = "Choices separated by commas"] options: String,
) -> Result<(), Error> {
    choice_impl(ctx, options).await
}

#[poise::command(slash_command, rename = "color", category = "Fun")]
async fn color_slash(ctx: Context<'_>) -> Result<(), Error> {
    color_impl(ctx).await
}

#[poise::command(slash_command, rename = "wyr", category = "Fun")]
async fn wyr_slash(ctx: Context<'_>) -> Result<(), Error> {
    wyr_impl(ctx).await
}

#[poise::command(prefix_command, rename = "8ball", category = "Fun")]
pub async fn eight_ball(
    ctx: Context<'_>,
    #[rest]
    #[description = "Question for the magic 8-ball"]
    question: String,
) -> Result<(), Error> {
    eight_ball_impl(ctx, question).await
}

#[poise::command(prefix_command, category = "Fun")]
pub async fn choice(
    ctx: Context<'_>,
    #[rest]
    #[description = "Choices separated by commas"]
    options: String,
) -> Result<(), Error> {
    choice_impl(ctx, options).await
}

#[poise::command(prefix_command, category = "Fun")]
pub async fn color(ctx: Context<'_>) -> Result<(), Error> {
    color_impl(ctx).await
}

#[poise::command(prefix_command, category = "Fun")]
pub async fn wyr(ctx: Context<'_>) -> Result<(), Error> {
    wyr_impl(ctx).await
}

#[poise::command(slash_command, prefix_command, category = "Fun")]
pub async fn ship(
    ctx: Context<'_>,
    #[description = "First person"] first: Option<serenity::User>,
    #[description = "Second person"] second: Option<serenity::User>,
) -> Result<(), Error> {
    ship_impl(ctx, first, second).await
}
