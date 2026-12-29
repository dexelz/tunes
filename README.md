# Tunes

Tunes is a Rust Discord bot with prefix-first community, moderation, voice, music, and server tools.

## Stack choice

Tunes uses Tokio for async execution, Serenity for Discord's Gateway and REST API, Poise for commands, and Songbird for voice connections, audio playback, and DAVE encryption. Serenity's optional in-memory cache is disabled to reduce retained state. Comma-prefix commands are enabled by default; set `ENABLE_PREFIX_COMMANDS=false` to turn them off. Prefix mode requires Discord's privileged Message Content Intent in the Developer Portal.

See [the library evaluation](docs/library-evaluation.md) for the comparison of the libraries you listed and the trade-offs behind this choice. See [feature parity](docs/feature-parity.md) for the Rust implementation map based on Bleed's documentation.

For a production Ubuntu VPS setup, including the systemd service, Discord intents, persistent SQLite data, and music dependencies, see [the hosting guide](docs/hosting.md).

## Run locally

1. Install a current stable Rust toolchain.
2. Create an application and bot in the [Discord Developer Portal](https://discord.com/developers/applications), then invite it with the `bot` and `applications.commands` scopes. Give the bot only the server permissions needed for the features you enable.
3. Copy `.env.example` to `.env` and set `DISCORD_TOKEN`. Keep the token secret and out of version control. By default, Tunes creates a local `tunes.db` SQLite file; set `DATABASE_URL` to change it.
4. Optionally set `DISCORD_GUILD_ID` to register commands in one development server. Without it, Tunes registers commands globally; Discord can take time to propagate global command updates.
5. Run `cargo run --release`.

Prefix commands such as `,daily` and `,ban` are enabled by default. Enable **Message Content Intent** for the bot in the Discord Developer Portal. Use `,help play` for an embed with syntax and examples, and `,help` for the categorized command embed. `,prefix !` adds `!` as a server prefix while comma continues to work; `,prefix reset` removes the custom prefix.

For `,play`, install `yt-dlp` on the bot host and make it available on `PATH`; Tunes uses it to resolve YouTube URLs and search terms. Music needs the bot's Connect and Speak permissions. A person running `,voicemaster setup` needs Manage Server; Tunes needs Manage Channels and Move Members. The command now checks those bot permissions before creating the VoiceMaster category and hub. The `,logs` commands need Manage Server, and `,logs setup` also needs the bot's Manage Channels permission.

Welcome posts, join DMs, autorole, and member search are optional. Set `ENABLE_MEMBER_FEATURES=true` in `.env` and enable **Server Members Intent** in the Developer Portal. The `,antiinvite` filter does not need that intent. Snipe data stays in memory, is capped at five messages per channel and 1,000 channels, and clears when Tunes restarts.

The moderation commands check the matching permission for the caller; `/ban`, `/kick`, `/timeout`, and `/untimeout` also check the bot permission. After a successful prefix moderation action, Tunes removes the command message and posts its embed result. This cleanup needs the bot's Manage Messages permission; without it the moderation action still succeeds and Tunes logs that it could not remove the command. The same cleanup applies to successful role/channel moderation changes, pin/unpin, purge, giveaway start/end/reroll, poll creation, and auto-delete rule changes. `,autodelete @user` sets a persistent rule for the current channel; use `,autodelete off @user` to remove that user's rule or `,autodelete off` to clear the channel. Both you and Tunes need Manage Messages. Discord enforces role hierarchy and other server-side restrictions.

Giveaway and poll posts are edited in place when they end, so the final result stays on the original post. Poll close times are stored in SQLite and survive Tunes restarts. Embed titles use a small set of task-matched Unicode emoji; user avatars, server icons, and poll/giveaway reactions remain specific to their content or action.

## Current scope

Implemented prefix command groups: general info, avatar/banner lookup, AFK status; moderation actions, cases, and per-channel auto-delete rules; message cleanup; nickname/role/channel management; moderation and server event logs; prefix and server automation settings; persistent economy; random/fun commands; polls and reminders; leveling; reaction-entry giveaways; VoiceMaster temporary rooms with owner controls; music playback with queue controls; and server-specific command aliases. Archive-inspired utilities include invite and member lookup, role/server info, first message, pinned messages, snipe/edit-snipe, search links, and simple embed creation. Use `,alias add h help` to make `,h` run `,help`, or `,alias add l lock` to make `,l` run `,lock`. Aliases persist in SQLite and require Manage Server to add or remove. AFK status, reminders, giveaways, XP, balances, cooldowns, moderation cases, auto-delete rules, and settings persist in SQLite. The active music queue and recent snipe buffer are in memory and clear when the process restarts. See `,help` for current syntax.

The command set is still a subset of Greed and Bleed, whose public catalogs contain hundreds of commands. Remaining areas include advanced music (playlists, audio presets, auto-mix), Last.fm account lookups, antinuke, richer economy (bank, games, market, businesses, shop, loans), embed templates, advanced filters, tickets, reaction roles, and platform integrations. Tunes implements behavior as original Rust code in modules; it does not copy their source code or branding.

SQLite stores server log settings, moderation cases, economy state, VoiceMaster configuration, and music display metadata. Voice rooms are tracked from gateway voice-state events and are removed after they become empty. Songbird manages per-server playback; the currently supported source resolver is `yt-dlp`.
