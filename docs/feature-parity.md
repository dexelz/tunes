# Tunes feature parity plan

This is the Rust implementation map derived from the public [Bleed documentation](https://github.com/ju/docs). Slash command names below follow the documented command structure where it is visible. The GitHub docs repository redirects `/commands` to a separate live command explorer, so this is not a full inventory of every Bleed command.

Greed's prefix command index was also reviewed at [greed.best/commands](https://greed.best/commands?type=prefix), along with its [feature overview](https://greed.sh/docs/introduction/). The command explorer is client-rendered, so its full inventory is not exposed in the text view available here. Tunes is implementing the documented feature families and command behavior in its own Rust code; it does not copy Greed's source or branding. Greed documents a planned end to its prefix command support on March 5, 2027. Tunes enables comma-prefix commands by default and leaves slash commands available as well.

The [public command mirror on Top.gg](https://top.gg/bot/1149535834756874250/commands) exposes Greed's current grouped command catalog. It lists more than 400 commands across the categories below; this matrix tracks implementation at the family level instead of pretending that the commands without handlers are complete. The [Bleed source archive](https://github.com/IhebTate/bleed-bot) is labeled old/outdated and has no license metadata, so its names and feature ideas are used as a checklist while Tunes' Rust handlers are written independently.

| Greed category | Tunes coverage |
| --- | --- |
| Fun | Partial: `8ball`, `choice`, `color`, `wyr`, `ship`. |
| Moderation | Partial: ban, kick, softban, unban, warn/unwarn, warning history, cases, timeout, purge filters, per-channel auto-delete rules, nickname/role controls, channel locks and slowmode. |
| Utility | Partial: help with command-specific embed pages, ping, about, user/server information, avatar/banner, polls, reminders, moderation logs, server event logs, invite/member lookup, search links, first-message lookup, pin/unpin, and simple user-created embeds. |
| Music | Partial: `play` URL/search, join/leave, queue, now-playing, skip, pause/resume, stop, volume, seek, repeat. Uses Songbird and `yt-dlp`; no playlists, audio presets, or auto-mix. |
| Social | Not implemented: Last.fm, Spotify, Roblox, GitHub and other account lookups. |
| Game | Not implemented: economy games, guild games, and external game lookups. |
| Economy | Partial: balance, daily, work, beg, profession, transfer, leaderboard. |
| Leveling | Partial: passive XP, cooldown, level messages, rank, set/reset XP, leaderboard; no reward roles or rank cards. |
| Community | Partial: reaction-entry giveaways with duration, winner counts, scheduler, end/reroll/list; polls. No role/account-age requirements or giveaway menu. |
| Voice | Partial: VoiceMaster setup, join-to-create temporary rooms, room naming and owner controls. No extra hubs or voice-role automation. |
| Meme and image | Not implemented: image effects, meme templates, OCR, and AI image tools. |
| Anime | Not implemented: anime search and media lookups. |

The catalog contains configuration and automated event features as well as command replies. These need actual event handlers, persistent settings, Discord permissions, and where applicable external API configuration; they are not covered by registering command names alone.

## Current prefix command surface

| Group | Prefix commands implemented |
| --- | --- |
| General and information | `,help [command]`, `,ping`, `,about`, `,faq`, `,invite`, `,inviteinfo <invite>`, `,userinfo [user]`, `,serverinfo`, `,membercount`, `,members <query>` (alias `,find`), `,roleinfo <role>`, `,uptime`, `,icon` (alias `,guildicon`), `,serverbanner` (alias `,guildbanner`), `,avatar [user]` (alias `,pfp`), `,banner [user]` (alias `,userbanner`), `,afk [reason|off]` (alias `,away`) |
| Moderation | `,ban`, `,hackban`, `,kick`, `,softban`, `,unban`, `,warn`, `,warnings` (alias `,warns`), `,unwarn`, `,cases` (aliases `,history`, `,casehistory`), `,clearwarnings` (alias `,clearwarn`), `,timeout`/`,mute`, `,untimeout`/`,unmute`, `,autodelete [@user|off [@user]]`, `,rename`, `,pin`, `,unpin`, `,botclear`, `,purgeuser` |
| Purge | `,purge messages|bots|humans|links|images|embeds|contains|startswith|endswith|webhooks|voice`; root aliases `,clear` and `,clean`. Each purge is capped at 100 recent messages and skips messages older than 14 days. |
| Server tools | `,nickname set|remove` (root alias `,nick`); `,role add|remove|toggle|create|delete|rename|color`; `,rolecreate`, `,roleremove`; `,slowmode` (alias `,slow`); `,lock`, `,unlock`, `,hide`, `,unhide` |
| Configuration | `,prefix [new-prefix|reset]`, `,antiinvite on|off`, `,autodelete [@user|off [@user]]`, `,autorole <role|off>`, `,welcome [#channel message|off]`, `,joindm [message|off]`, `,settings modlog [channel]`; server aliases: `,alias add <name> <command>`, `,alias remove <name>`, `,alias list`. `,autodelete @user` adds a persistent rule in the current channel; `,autodelete off @user` removes that user's rule, and `,autodelete off` clears all rules there. Auto-delete requires Manage Messages for both the caller and Tunes. Welcome, autorole, join-DM, and member search also require `ENABLE_MEMBER_FEATURES=true` plus Discord's Server Members Intent. |
| Logs | `,logs setup`, `,logs channel [#channel]`, `,logs status`, `,logs disable` (root alias `,log`). Setup creates a `tunes-logs` channel and enables event and moderation logs. |
| Economy | `,balance [user]`, `,daily`, `,work`, `,beg`, `,profession [name|none]`, `,transfer <user> <amount>`, `,leaderboard` |
| Fun and utility | `,8ball <question>`, `,choice <comma-separated options>`, `,color`, `,wyr`, `,ship [user] [user]`, `,randomnumber [min] [max]`, `,snipe`, `,editsnipe`, `,google <query>`, `,spotify <query>`, `,twitter <query>`, `,appstore <query>`, `,urban <query>`, `,image <query>`, `,jumbo <emoji>`, `,createembed <title | description>`, `,firstmessage`, `,poll <seconds> <question>`, `,reminder set <duration> <text>`, `,reminder list`, `,reminder remove <id>` |
| Leveling | `,level rank [user]`, `,level leaderboard`, `,level reset <user>`, `,level setxp <user> <xp>` |
| Community | `,giveaway start <duration> <winners> <prize>`, `,giveaway list`, `,giveaway end <id>`, `,giveaway reroll <id>` (root alias `,giveaways`); giveaway management requires Manage Server. |
| VoiceMaster | `,voicemaster setup|reset|hubs|myname`; room owner controls: `lock`, `unlock`, `hide`, `reveal`, `claim`, `info`, `delete`, `rename`, `limit`, `permit`, `reject`, `bitrate`, `region`, `drag`. Root prefix: `,voicemaster`. |
| Music | `,join`/`,connect`, `,play`/`,p`, `,queue`, `,nowplaying`/`,np`, `,skip`/`,next`, `,pause`, `,resume`, `,stop`, `,volume`, `,seek`, `,repeat`, `,leave`/`,disconnect`. `,play` uses yt-dlp for URLs/search; the in-memory queue clears on restart. |

## Implemented in Tunes

| Slash command | Behavior |
| --- | --- |
| `/help` | Lists Tunes commands currently available. |
| `/ping`, `/about` | Basic bot status and identity. |
| `/userinfo`, `/serverinfo` | User and server information. |
| `/ban`, `/kick`, `/unban` | Moderation actions with Discord permission checks and audit reasons. |
| `/warn`, `/warnings`, `/clearwarnings`, `/cases` | Persistent moderation records and case lookup. |
| `/timeout`, `/untimeout` | Discord member timeouts, limited to Discord's 28-day maximum. |
| `/settings modlog [channel]` | Configure or view the channel for moderation case logs. |
| `/eco balance [user]`, `/eco daily`, `/eco work`, `/eco transfer user amount`, `/eco leaderboard` | Persistent server-scoped coins, daily and work cooldowns, atomic transfers, and a top ten leaderboard. Optional prefix forms: `,balance`, `,daily`, `,work`, `,transfer`, and `,leaderboard`. |
| `/eco beg`, `/eco profession` | Cooldown-based begging and a saved profession that boosts work rewards. Prefix forms: `,beg`, `,profession [name]`. |
| `/random 8ball`, `/random choice`, `/random color`, `/random wyr`, `/ship` | Random answers, choice picker, color generator, would-you-rather prompt, and stable compatibility score. Prefix forms include `,8ball`, `,choice`, `,color`, `,wyr`, and `,ship`. |

SQLite persists guild log configuration, moderation cases, and economy balances/cooldowns across restarts. Case IDs are stored per database; guild data is scoped by Discord server ID.

## Greed feature map

The public Greed introduction lists moderation, music, economy, Last.fm, antinuke, and custom embeds. Its command migration changelog groups economy commands as `/eco daily`, `/eco balance`, and related commands. Tunes currently implements the basic economy and fun utility slices above. These documented Greed families remain planned or partial:

- Economy expansion: bank, games, market, businesses, shop, loans, gifts, and economy settings.
- Music: playlists, audio presets, auto-mix, DJ roles, and playback recovery.
- Last.fm: link accounts, `fm`, `recent`, `topartists`, and who-knows lookups.
- Moderation and protection: configurable strikes/warns, antinuke actions, thresholds, allowlists, and richer audit-log configuration.
- Custom embeds and server features: welcome/leave embeds, variables, leveling rewards, VoiceMaster extra hubs, tickets, and configuration pages.

Prefix mode is enabled by default and requires the privileged Message Content Intent. Enable that intent in the Discord Developer Portal; set `ENABLE_PREFIX_COMMANDS=false` to disable prefix parsing. Greed's own changelog says its prefix commands are scheduled to stop on March 5, 2027; this does not impose a shutdown date on Tunes.

## Documented areas to implement next

### Security and moderation

- `/config setup` and `/mute setup` for the log/jail structure and mute-role setup.
- Jail and mute-role actions, including text, image, and reaction mutes.
- `/settings config` and `/settings jail config` for moderation channels, roles, ban purge, snipe controls, jail cells, and templates.
- `/filter config`, `/filter set`, `/filter word menu`, `/filter names config`; documented filters include caps, music files, emoji, links, spoilers, invites, mass mentions, spam, and scam images.
- `/antinuke config` and `/antinuke admin add|remove`, with per-action thresholds and punishments.
- `/antiraid config`, join thresholds, account-age/avatar checks, honeypots, whitelist, and raid mode.
- Fake-permission configuration, with allowlists scoped to specific commands.

### Music

- `/queue remove`, `/queue move`, `/preset active`, audio presets, and auto-mix. Prefix `,play`, queue, and player controls are implemented.
- `/settings dj` and `/settings autoplay`.
- The active playback queue is in memory and clears on restart. The player uses Songbird's DAVE-capable voice path and requires `yt-dlp` on the host for URLs and search.

### Server configuration and community

- `/voicemaster menu`, extra hubs, plus the implemented prefix join-to-create channel and owner controls.
- Ticket panels, forms, claiming, transcripts, lifecycle settings, and permissions under `/tickets`.
- Reaction, button, and dropdown roles; autoresponders; timers; sticky messages; welcome/goodbye; starboard; suggestions; bump reminders; command aliases and access controls.
- Giveaways: `/giveaways start`, `/giveaways menu`, `/giveaways end`, and `/giveaways reroll` with role/level/account-age requirements.
- Counters, games, leaderboards, and confessions.

### Integrations and utilities

- Spotify and Last.fm account linking and listening commands.
- Social feed notifications for the platforms documented by Bleed.
- Webhooks, scripting variables/components/embeds, and voice features.

## Source guides

- [Introduction and slash-command migration](https://github.com/ju/docs/blob/main/overview/introduction.mdx)
- [Moderation setup](https://github.com/ju/docs/blob/main/security/moderation.mdx)
- [Filters](https://github.com/ju/docs/blob/main/security/filters.mdx)
- [Antinuke](https://github.com/ju/docs/blob/main/security/antinuke.mdx)
- [Antiraid](https://github.com/ju/docs/blob/main/security/antiraid.mdx)
- [Music](https://github.com/ju/docs/blob/main/miscellaneous/music.mdx)
- [Tickets](https://github.com/ju/docs/blob/main/configuration/tickets/commands.mdx)
- [VoiceMaster](https://github.com/ju/docs/blob/main/configuration/voicemaster.mdx)
- [Giveaways](https://github.com/ju/docs/blob/main/miscellaneous/giveaway.mdx)
- [Reaction roles](https://github.com/ju/docs/blob/main/configuration/roles/reaction.mdx)
- [Greed introduction and documented command families](https://greed.sh/docs/introduction/)
- [Greed prefix command explorer](https://greed.best/commands?type=prefix)
- [Greed slash command transition and economy mapping](https://greed.best/changelog/slash-commands-and-discovery)
- [Greed prefix support timeline](https://greed.best/changelog/studio-and-slash-commands)
