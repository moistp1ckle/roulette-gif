"""Minimal Discord roulette bot. Virtual currency only."""

from __future__ import annotations

import asyncio
import json
import os
import secrets
import shutil
import subprocess
import tempfile
import time
from pathlib import Path

import discord
from discord import app_commands
from dotenv import load_dotenv

load_dotenv()
TOKEN = os.getenv("DISCORD_TOKEN", "")
BINARY = os.getenv("ROULETTE_BIN", "./roulette-gif")
STORE = Path(os.getenv("BALANCE_FILE", "balances.json"))
GUILD_ID = os.getenv("GUILD_ID", "")
SWAP_STILL = os.getenv("SWAP_TO_STILL", "0") == "1"

START_BALANCE = 10_000
DAILY_AMOUNT = 1_000
RED = {1, 3, 5, 7, 9, 12, 14, 16, 18, 19, 21, 23, 25, 27, 30, 32, 34, 36}

BET_TYPES = {
    "red": ("Red", 2),
    "black": ("Black", 2),
    "green": ("Green (0)", 36),
    "odd": ("Odd", 2),
    "even": ("Even", 2),
    "d1": ("1-12", 3),
    "d2": ("13-24", 3),
    "d3": ("25-36", 3),
    "number": ("Specific Number", 36),
}
EMOJI = {"red": "🔴", "black": "⚫", "green": "🟢"}

client = discord.Client(intents=discord.Intents.default())
tree = app_commands.CommandTree(client)
lock = asyncio.Lock()


def load() -> dict:
    if not STORE.exists():
        return {"users": {}}
    return json.loads(STORE.read_text("utf-8"))


def save(data: dict) -> None:
    tmp = STORE.with_suffix(".tmp")
    tmp.write_text(json.dumps(data, indent=2), "utf-8")
    tmp.replace(STORE)


def account(data: dict, user_id: int) -> dict:
    users = data.setdefault("users", {})
    return users.setdefault(str(user_id), {"balance": START_BALANCE, "last_daily": 0})


def color(number: int) -> str:
    return "green" if number == 0 else ("red" if number in RED else "black")


def wins(kind: str, number: int, pick: int | None) -> bool:
    if kind == "number":
        return number == pick
    if kind == "green":
        return number == 0
    if number == 0:
        return False
    return {
        "red": color(number) == "red",
        "black": color(number) == "black",
        "odd": number % 2 == 1,
        "even": number % 2 == 0,
        "d1": 1 <= number <= 12,
        "d2": 13 <= number <= 24,
        "d3": 25 <= number <= 36,
    }[kind]


def payout(kind: str, number: int, pick: int | None, stake: int) -> int:
    return stake * BET_TYPES[kind][1] if wins(kind, number, pick) else 0


def bet_label(kind: str, pick: int | None) -> str:
    return f"Number {pick}" if kind == "number" else BET_TYPES[kind][0]


def result_embed(
    user: discord.abc.User,
    landed: int,
    label: str,
    stake: int,
    won: int,
    balance: int,
) -> discord.Embed:
    net, c = won - stake, color(landed)
    e = discord.Embed(
        title="🎉 You won!" if won else "💸 No luck this time",
        description=f"# {EMOJI[c]} {landed} {c.title()}\nYou bet **{stake:,}** on **{label}**.",
        color=0x19B45A if won else 0xE5243B,
        timestamp=discord.utils.utcnow(),
    )
    e.add_field(name="🪙 Bet", value=f"{stake:,}")
    e.add_field(name="🏆 Payout", value=f"{won:,}")
    e.add_field(name="📈 Net" if net >= 0 else "📉 Net", value=f"{net:+,}")
    e.add_field(name="💰 Balance", value=f"{balance:,}", inline=False)
    e.set_footer(text=user.display_name, icon_url=user.display_avatar.url)
    return e


async def spin(landed: int) -> tuple[dict, Path, Path]:
    folder = Path(tempfile.mkdtemp(prefix="roulette-"))
    gif, png = folder / "spin.gif", folder / "spin.png"
    proc = await asyncio.create_subprocess_exec(
        BINARY,
        str(landed),
        "--out",
        str(gif),
        "--still-out",
        str(png),
        "--no-cache",
        stdout=asyncio.subprocess.PIPE,
        stderr=asyncio.subprocess.PIPE,
    )
    stdout, stderr = await asyncio.wait_for(proc.communicate(), timeout=120)
    if proc.returncode != 0:
        shutil.rmtree(folder, ignore_errors=True)
        raise RuntimeError((stderr.decode() or stdout.decode()).strip()[-300:])
    result = json.loads(stdout.decode().strip().splitlines()[-1])
    if result.get("number") != landed:
        shutil.rmtree(folder, ignore_errors=True)
        raise RuntimeError("The animation landed on the wrong number.")
    return result, gif, png


@tree.command(name="balance", description="Show your chip balance")
@app_commands.describe(user="Someone else (optional)")
async def balance(interaction: discord.Interaction, user: discord.User | None = None):
    target = user or interaction.user
    data = load()
    acct = account(data, target.id)
    save(data)
    await interaction.response.send_message(
        f"**{target.display_name}** has **{acct['balance']:,}** chips.", ephemeral=True
    )


@tree.command(name="daily", description="Collect 1,000 chips")
async def daily(interaction: discord.Interaction):
    now = int(time.time())
    async with lock:
        data = load()
        acct = account(data, interaction.user.id)
        wait = acct["last_daily"] + 86_400 - now
        if wait > 0:
            await interaction.response.send_message(
                f"Already collected. Try again <t:{now + wait}:R>.", ephemeral=True
            )
            return
        acct["last_daily"] = now
        acct["balance"] += DAILY_AMOUNT
        save(data)
        balance_now = acct["balance"]
    await interaction.response.send_message(
        f"You collected **{DAILY_AMOUNT:,}** chips. Balance: **{balance_now:,}**."
    )


@tree.command(name="roulette", description="Spin the wheel")
@app_commands.describe(
    bet="Chips to bet",
    kind="Bet type",
    number="Only for Specific Number (0-36)",
)
@app_commands.rename(kind="type")
@app_commands.choices(kind=[app_commands.Choice(name=v[0], value=k) for k, v in BET_TYPES.items()])
async def roulette(
    interaction: discord.Interaction,
    bet: app_commands.Range[int, 10, 100_000],
    kind: app_commands.Choice[str],
    number: app_commands.Range[int, 0, 36] | None = None,
):
    if kind.value == "number" and number is None:
        await interaction.response.send_message(
            "Pick a number 0–36 in the `number` option.", ephemeral=True
        )
        return

    data = load()
    acct = account(data, interaction.user.id)
    if acct["balance"] < bet:
        await interaction.response.send_message(
            "You do not have enough chips.", ephemeral=True
        )
        return

    await interaction.response.defer()
    async with lock:
        data = load()
        acct = account(data, interaction.user.id)
        acct["balance"] -= bet
        save(data)

    pick = number if kind.value == "number" else None
    label = bet_label(kind.value, pick)
    landed = secrets.randbelow(37)
    try:
        result, gif, png = await spin(landed)
    except Exception as exc:
        async with lock:
            data = load()
            account(data, interaction.user.id)["balance"] += bet
            save(data)
        await interaction.followup.send(f"Spin failed: {exc}", ephemeral=True)
        return

    spinner = discord.Embed(
        title="🎰 Spinning…",
        description=f"🪙 **{bet:,}** on **{label}**",
        color=0xF5C542,
    )
    spinner.set_image(url="attachment://roulette.gif")
    try:
        await interaction.edit_original_response(
            embed=spinner, attachments=[discord.File(gif, "roulette.gif")]
        )
    except Exception as exc:
        print(f"Could not post spin {landed}: {exc}")

    try:
        await asyncio.sleep(result["duration_ms"] / 1000 + 0.5)
        won = payout(kind.value, landed, pick, bet)
        async with lock:
            data = load()
            acct = account(data, interaction.user.id)
            acct["balance"] += won
            save(data)
            balance_now = acct["balance"]
        embed = result_embed(interaction.user, landed, label, bet, won, balance_now)
        try:
            if SWAP_STILL:
                embed.set_image(url="attachment://roulette.png")
                await interaction.edit_original_response(
                    embed=embed, attachments=[discord.File(png, "roulette.png")]
                )
            else:
                await interaction.edit_original_response(embed=embed)
        except Exception as exc:
            print(f"Could not edit spin {landed}: {exc}")
    finally:
        shutil.rmtree(gif.parent, ignore_errors=True)


@client.event
async def on_ready():
    if GUILD_ID:
        guild = discord.Object(id=int(GUILD_ID))
        tree.copy_global_to(guild=guild)
        await tree.sync(guild=guild)
    else:
        await tree.sync()
    print(f"Logged in as {client.user}. Try /roulette.")


if __name__ == "__main__":
    if not TOKEN:
        raise SystemExit("Set DISCORD_TOKEN in .env")
    client.run(TOKEN)
