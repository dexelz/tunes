# Hosting Tunes on Ubuntu

## Pick a host

Your limit is **€10 for the year** (about **€0.83/month**). V.PS lists a Nano KVM VPS in Frankfurt or Amsterdam for **€9.95/year**: 1 CPU core, 1 GB RAM, 15 GB SSD, 1 TB transfer, and IPv4/IPv6. Check the final checkout total with Italian VAT before ordering; even a small tax addition would put it over budget. V.PS says Nano instances do not include provider backups, so keep an off-server copy of the SQLite backup. This is the closest paid option I found, but it is a tight resource budget. The OVHcloud VPS-1 I mentioned earlier is about **€55.80/year** at its current listed price, so it is over your budget. ([V.PS Frankfurt plans](https://v.ps/locations/frankfurt/), [backup FAQ](https://v.ps/faq/))

## Free VPS recommendation

The strongest $0 VPS option for Tunes is Oracle Cloud Infrastructure's Always Free Ampere A1 instance. Current free-account limits total **2 OCPUs and 12 GB of RAM**, equivalent to 1,500 OCPU-hours and 9,000 GB-hours each month. An initial bot VM can use **1 OCPU and 6 GB RAM**; the code and SQLite database also run on ARM64. Always Free resources do not expire, but you must keep the account and VM within the free labels and quotas. ([Oracle Free Tier](https://www.oracle.com/cloud/free/), [Always Free resource limits](https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier_topic-Always_Free_Resources.htm))

Oracle requires a valid credit or debit card for identity verification and may place a temporary authorization hold. Oracle says the card is not charged unless the account is upgraded; do not upgrade or provision anything that is not marked **Always Free Eligible**. Oracle does not provide an SLA or support tickets for accounts using only Always Free resources. ([Oracle Free Tier FAQ](https://www.oracle.com/cloud/free/faq/), [Oracle Free Tier terms](https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier.htm))

This is not guaranteed 24/7 hosting: Oracle can reclaim an Always Free VM if, across a seven-day period, CPU's 95th-percentile utilization is below 20%, network utilization is below 20%, and (for Ampere) memory utilization is below 20%. A quiet bot may meet those thresholds, so keep an off-VM database backup and expect that the instance could stop being available. Oracle also says accounts inactive for 30 days or more may be suspended or terminated. ([Oracle idle instance rules](https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier_topic-Always_Free_Resources.htm), [Oracle Free Tier FAQ](https://www.oracle.com/cloud/free/faq/))

Google Cloud's Always Free `e2-micro` is a weaker fit: the free VM is restricted to three US regions and includes only **1 GB/month** of outbound transfer, which music playback can use quickly. ([Google Cloud Free Tier](https://docs.cloud.google.com/free/docs/free-cloud-features))

If the Oracle card verification or reclaim risk is a deal-breaker, the dependable no-cost fallback is running Tunes on a computer you already own and keeping it awake. It will go offline whenever that computer or your internet connection is down.

## Create the Discord bot

1. In the [Discord Developer Portal](https://discord.com/developers/applications), create or select Tunes, add a Bot, and copy its token. Treat the token like a password; never put it in GitHub or paste it into chat.
2. In **Bot → Privileged Gateway Intents**, enable **Message Content Intent**. Tunes uses comma prefix commands by default. To use welcome, autorole, join-DM, or member-search features, also enable **Server Members Intent** and set `ENABLE_MEMBER_FEATURES=true` in the service environment.
3. Use **OAuth2 → URL Generator** with the `bot` and `applications.commands` scopes. Grant only what the commands you want need. Common permissions are View Channels, Send Messages, Read Message History, Embed Links, Add Reactions, Manage Messages, Ban Members, Kick Members, Moderate Members, Manage Roles, Manage Channels, Connect, Speak, and Move Members. Do not grant Administrator. Keep Tunes' role above the roles it must manage.
4. Invite it to your Discord server. The server-side setup commands such as `,logs setup`, `,voicemaster setup`, and `,alias add` also require the human running them to have Manage Server.

## Provision the VM

For V.PS, order the Frankfurt or Amsterdam **Nano** plan, install Ubuntu LTS, and add your SSH public key. For the free alternative, create an Oracle Cloud account, choose the home region nearest you with capacity, then launch a VM.Standard.A1.Flex instance marked **Always Free Eligible**. Start with 1 OCPU and 6 GB RAM, choose an Ubuntu 24.04 ARM64 image, and add your SSH public key. Stay within the Always Free limits shown in the console; don't create paid resources or upgrade the account. For either host, allow inbound SSH from your IP only. Tunes needs outbound HTTPS/WebSocket and UDP for Discord voice, not an open public service port.

Connect using the SSH username shown by your provider, for example:

```sh
ssh ubuntu@YOUR_SERVER_IP
```

Update the operating system, install build and music tools, then install Rust:

```sh
sudo apt update && sudo apt upgrade -y
sudo apt install -y build-essential cmake pkg-config git curl ca-certificates \
  python3-full python3-venv ffmpeg sqlite3
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
. "$HOME/.cargo/env"
rustup toolchain install stable
rustup default stable
```

Install yt-dlp in an isolated Python environment. The EJS package and Deno runtime are recommended by yt-dlp for current YouTube support:

```sh
sudo python3 -m venv /opt/yt-dlp
sudo /opt/yt-dlp/bin/python -m pip install --upgrade pip "yt-dlp[default]" yt-dlp-ejs
sudo ln -sfn /opt/yt-dlp/bin/yt-dlp /usr/local/bin/yt-dlp
curl -fsSL https://deno.land/install.sh -o /tmp/deno-install.sh
sudo DENO_INSTALL=/usr/local sh /tmp/deno-install.sh
rm /tmp/deno-install.sh
yt-dlp --version
deno --version
```

Tunes uses Songbird's in-process audio pipeline, so it does not need an ffmpeg process for playback. Installing ffmpeg still helps yt-dlp with media formats that need it.

## Build and install Tunes

Put the Tunes source in a **private** GitHub repository and clone it onto the VPS. This workspace has no Git remote configured yet, so first create/push that private repository or transfer the source with SFTP. Never copy `.env` or the bot token into the repository.

```sh
git clone YOUR_PRIVATE_REPOSITORY_URL ~/tunes
cd ~/tunes
cargo build --release --locked -j 1
sudo useradd --system --user-group --create-home \
  --home-dir /var/lib/tunes --shell /usr/sbin/nologin tunes
sudo install -d -o root -g root -m 0755 /opt/tunes
sudo install -m 0755 target/release/tunes /opt/tunes/tunes
sudo install -d -o root -g tunes -m 0750 /etc/tunes
sudo nano /etc/tunes/tunes.env
```

Put these values in `/etc/tunes/tunes.env`:

```dotenv
DISCORD_TOKEN=PASTE_THE_BOT_TOKEN_HERE
DATABASE_URL=sqlite:///var/lib/tunes/tunes.db
ENABLE_PREFIX_COMMANDS=true
ENABLE_MEMBER_FEATURES=false
RUST_LOG=info
```

Leave `DISCORD_GUILD_ID` out for global application-command registration. For development, set it to your server's numeric ID to update commands there quickly. Protect the token file, install the service unit, and start Tunes:

```sh
sudo chown root:tunes /etc/tunes/tunes.env
sudo chmod 0640 /etc/tunes/tunes.env
sudo cp deploy/tunes.service /etc/systemd/system/tunes.service
sudo install -m 0755 deploy/tunes-backup.sh /usr/local/sbin/tunes-backup
sudo cp deploy/tunes-backup.service /etc/systemd/system/tunes-backup.service
sudo cp deploy/tunes-backup.timer /etc/systemd/system/tunes-backup.timer
sudo systemctl daemon-reload
sudo systemctl enable --now tunes
sudo systemctl enable --now tunes-backup.timer
sudo systemctl status tunes
```

Use the journal to inspect startup and errors:

```sh
sudo journalctl -u tunes -f
```

## Keep it running and protect its data

The systemd unit starts Tunes after reboot, restarts it after a crash, stores its SQLite database in `/var/lib/tunes`, and runs as an unprivileged `tunes` account. The included timer makes a consistent SQLite backup each day and keeps the latest seven days under `/var/lib/tunes/backups`. V.PS Nano does not include provider backups, so copy a database backup off the VPS periodically. The bot's music queue is currently in memory, so a process restart clears queued tracks; the other SQLite-backed settings and server data survive.

To update the bot later:

```sh
cd ~/tunes
git pull
cargo build --release --locked -j 1
sudo install -m 0755 target/release/tunes /opt/tunes/tunes
sudo systemctl restart tunes
```

Keep yt-dlp current because streaming sites can change their extraction behavior:

```sh
sudo /opt/yt-dlp/bin/python -m pip install --upgrade "yt-dlp[default]" yt-dlp-ejs
```

After startup, test `,help`, then join a voice channel and run `,play <URL>` or `,play <search terms>`. The bot must have Connect and Speak in that channel. If playback cannot resolve a track, check `yt-dlp --version`, `deno --version`, and `sudo journalctl -u tunes -n 100`.

### YouTube sign-in errors

YouTube can require sign-in for requests from a hosting provider. Updating yt-dlp alone may not resolve that restriction. For text searches, Tunes tries SoundCloud when YouTube requests sign-in. You can also use `,play sc:artist song` to search SoundCloud directly. Results may differ from YouTube.

For direct YouTube links, the host owner can optionally set `YTDLP_COOKIES_FILE` to the path of a private Netscape-format cookie file on the host. Keep it outside the deployment source and never paste cookies into Discord or logs. Account cookies grant access to the account and using them with yt-dlp can risk account restrictions. See the [yt-dlp guidance](https://github.com/yt-dlp/yt-dlp/wiki/Extractors#exporting-youtube-cookies) before using this option. Restart Tunes after changing the environment variable.
