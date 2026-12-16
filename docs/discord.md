# Connect a development guild

The service implements [Discord HTTP interactions](https://docs.discord.com/developers/interactions/overview). It has no gateway connection. Start with a separate test application and guild.

1. Create an application in the [Discord Developer Portal](https://discord.com/developers/applications). Install it in your test guild with application commands enabled.
2. Set DISCORD_PUBLIC_KEY to the application's hex public key. Run `cargo run --locked --bin freecord`. The default bind address is 127.0.0.1:3000. FREECORD_BIND overrides it. FREECORD_DB defaults to freecord.sqlite. Use persistent local storage.
3. Route a public HTTPS URL to POST /interactions, preserving the raw body and signature headers. Set that URL as the application's Interactions Endpoint URL. Ensure the host clock is accurate. The server verifies the signature and accepts timestamps within five minutes.
4. In a separate PowerShell session set DISCORD_BOT_TOKEN through your secret manager. Run `./scripts/register.ps1 -ApplicationId YOUR_APP_ID -GuildId YOUR_GUILD_ID` once. It registers the guild command only. The Rust service does not need the bot token. Never commit a token or a database.
5. Open /freecord with two accounts and follow the [playtest](../README.md). Check that each player sees only their draft. A second click on an old order should report a stale panel.

The scheduler checks deadlines every 15 seconds and when a channel is opened. A late restart resolves one expired turn and grants a fresh planning window. Run a single instance. Long rendering jobs should eventually use deferred responses outside the database transaction. This build sends text immediately.
