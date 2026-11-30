---
pageClass: bot-page
---

# Discord bot

By the end of this page you have a working `/roulette` command. It uses one
Python file or one Node.js file, stores balances in a JSON file, and calls the
`roulette-gif` binary for each spin.

## 1. Create the application

1. Open the [Discord Developer Portal](https://discord.com/developers/applications).
2. Click **New Application**, name it, and create it.
3. Open **Bot** and click **Reset Token**. Copy the token somewhere safe.
4. Leave all privileged intents off. Slash commands do not need them.

## 2. Invite the bot

Replace `YOUR_CLIENT_ID` with the application ID from **General Information**:

```text
https://discord.com/oauth2/authorize?client_id=YOUR_CLIENT_ID&scope=bot%20applications.commands&permissions=51200
```

The URL includes both the `bot` and `applications.commands` scopes. That is
required: without `applications.commands`, the bot cannot register slash
commands. It also grants Send Messages, Embed Links and Attach Files. Pick your
server and authorize it.

## 3. Install dependencies

Make a new folder and open a terminal in it.

::: code-group

```bash [Python]
python -m pip install discord.py==2.7.1 python-dotenv==1.2.4
```

```bash [Node.js]
npm init -y
npm pkg set type=module
npm install discord.js@14.28.1 dotenv@18.0.10
```

:::

## 4. Paste the bot code

Create `bot.py` (Python) or `bot.js` (Node.js) in that folder and paste the
file for your language. Node needs the `"type": "module"` line that step 3 adds
to `package.json`.

::: code-group

<<< @/examples/python/bot.py [Python — bot.py]
<<< @/examples/nodejs/bot.js [Node.js — bot.js]

:::

## 5. Add your token and run

Create a file named `.env` in the same folder:

```dotenv
DISCORD_TOKEN=your-token-here
GUILD_ID=your-server-id
ROULETTE_BIN=./roulette-gif
BALANCE_FILE=balances.json
SWAP_TO_STILL=0
```

`GUILD_ID` is optional. Set it while testing so commands appear immediately. If
it is empty, global commands can take up to an hour to show up.

Put the `roulette-gif` binary in the same folder, or set `ROULETTE_BIN` to its
full path. On Windows the file is `roulette-gif.exe`.

::: code-group

```bash [Python]
python bot.py
```

```bash [Node.js]
node bot.js
```

:::

## 6. Try it

In your server, type:

```text
/roulette bet:100 type:Red
```

`type` is required. For a single number, add `number`:

```text
/roulette bet:100 type:Specific Number number:17
```

Without `number`, the bot replies privately with a reminder. You should see the
**🎰 Spinning…** embed, then the result after the animation. The bot also has
`/balance` and `/daily`.

## Payouts

| Bet | Returns |
|---|---|
| Red / black | 2x |
| Odd / even | 2x |
| 1-12 / 13-24 / 25-36 | 3x |
| Green (0) | 36x |
| Specific number 0-36 | 36x |

Chips are virtual. Returns include your stake. A 1,000 bet on 25-36 that lands
on 34 returns 3,000, for a net of +2,000. The result embed shows the pocket,
your bet, the payout and the net. Zero loses red, black, odd, even and the
dozens.

## Optional: show the PNG still after the spin

Set `SWAP_TO_STILL=1` in `.env`. After the animation, the bot replaces the GIF
with the sharp PNG still. This is the short part that does it:

::: code-group

```python [Python]
if SWAP_STILL:
    embed.set_image(url="attachment://roulette.png")
    await interaction.edit_original_response(
        embed=embed,
        attachments=[discord.File(png, "roulette.png")],
    )
```

```js [Node.js]
if (SWAP_STILL) {
  embed.setImage('attachment://roulette.png')
  await interaction.editReply({
    embeds: [embed],
    files: [new AttachmentBuilder(png, { name: 'roulette.png' })],
    attachments: [],
  })
}
```

:::

## Common problems

**The bot is offline.** The token is wrong or missing. Reset it in the Developer
Portal and paste it again with no quotes or spaces.

**Slash commands do not show up.** Check that the invite URL included the
`applications.commands` scope. Set `GUILD_ID` to your test server and restart.
Global commands can take up to an hour. Press **Ctrl+R** in Discord to refresh the
command list.

**Missing Access (error 50001).** The bot was invited without
`applications.commands`. Re-invite it with the URL from step 2.

**The bot cannot send the GIF.** Give it Send Messages, Embed Links and Attach
Files in that channel.

**`ENOENT` or “not found”.** `ROULETTE_BIN` is wrong. Use the full path to the
binary, or put it next to the bot file.

**The GIF does not move.** Discord is pausing animation. Check Reduced Motion
and “Automatically play GIFs” in Discord settings. The PNG still is the fallback.
