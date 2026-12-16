# Register only the FreeCord command in a development guild.
param(
    [Parameter(Mandatory)][ValidatePattern('^[0-9]+$')][string]$ApplicationId,
    [Parameter(Mandatory)][ValidatePattern('^[0-9]+$')][string]$GuildId
)
$ErrorActionPreference = 'Stop'
if (-not $env:DISCORD_BOT_TOKEN) { throw 'Set DISCORD_BOT_TOKEN in this shell.' }
$uri = "https://discord.com/api/v10/applications/$ApplicationId/guilds/$GuildId/commands"
$body = @{ name = 'freecord'; type = 1; description = 'Open your private First Tide lobby or turn panel' } | ConvertTo-Json
Invoke-RestMethod -Method Post -Uri $uri -ContentType 'application/json' -Body $body -Headers @{ Authorization = "Bot $env:DISCORD_BOT_TOKEN" }
