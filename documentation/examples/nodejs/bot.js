import 'dotenv/config'
import { randomInt } from 'node:crypto'
import { execFile } from 'node:child_process'
import { promisify } from 'node:util'
import { existsSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import {
  AttachmentBuilder,
  Client,
  EmbedBuilder,
  Events,
  GatewayIntentBits,
  MessageFlags,
  SlashCommandBuilder,
} from 'discord.js'

const execFileAsync = promisify(execFile)
const TOKEN = process.env.DISCORD_TOKEN ?? ''
const BINARY = process.env.ROULETTE_BIN ?? './roulette-gif'
const STORE = process.env.BALANCE_FILE ?? 'balances.json'
const GUILD_ID = process.env.GUILD_ID ?? ''
const SWAP_STILL = process.env.SWAP_TO_STILL === '1'

const START_BALANCE = 10_000
const DAILY_AMOUNT = 1_000
const MIN_BET = 10
const MAX_BET = 100_000
const RED = new Set([1, 3, 5, 7, 9, 12, 14, 16, 18, 19, 21, 23, 25, 27, 30, 32, 34, 36])
const BET_TYPES = {
  red: ['Red', 2],
  black: ['Black', 2],
  green: ['Green (0)', 36],
  odd: ['Odd', 2],
  even: ['Even', 2],
  d1: ['1-12', 3],
  d2: ['13-24', 3],
  d3: ['25-36', 3],
  number: ['Specific Number', 36],
}
const EMOJI = { red: '🔴', black: '⚫', green: '🟢' }

const client = new Client({ intents: [GatewayIntentBits.Guilds] })

function load() {
  return existsSync(STORE) ? JSON.parse(readFileSync(STORE, 'utf8')) : { users: {} }
}

function save(data) {
  const tmp = `${STORE}.tmp`
  writeFileSync(tmp, JSON.stringify(data, null, 2))
  renameSync(tmp, STORE)
}

function account(data, userId) {
  data.users ??= {}
  data.users[userId] ??= { balance: START_BALANCE, last_daily: 0 }
  return data.users[userId]
}

function color(number) {
  if (number === 0) return 'green'
  return RED.has(number) ? 'red' : 'black'
}

function wins(kind, n, pick) {
  if (kind === 'number') return n === pick
  if (kind === 'green') return n === 0
  if (n === 0) return false
  return {
    red: color(n) === 'red',
    black: color(n) === 'black',
    odd: n % 2 === 1,
    even: n % 2 === 0,
    d1: n >= 1 && n <= 12,
    d2: n >= 13 && n <= 24,
    d3: n >= 25 && n <= 36,
  }[kind]
}

const payout = (kind, n, pick, stake) => (wins(kind, n, pick) ? stake * BET_TYPES[kind][1] : 0)
const betLabel = (kind, pick) => (kind === 'number' ? `Number ${pick}` : BET_TYPES[kind][0])
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))

async function spin(landed) {
  const folder = mkdtempSync(join(tmpdir(), 'roulette-'))
  const gif = join(folder, 'spin.gif')
  const png = join(folder, 'spin.png')
  try {
    const { stdout } = await execFileAsync(
      BINARY,
      [String(landed), '--out', gif, '--still-out', png, '--no-cache'],
      { timeout: 120_000, maxBuffer: 16 * 1024 * 1024, windowsHide: true },
    )
    const result = JSON.parse(stdout.trim().split('\n').pop())
    if (result.number !== landed) throw new Error('The animation landed on the wrong number.')
    return { result, gif, png, folder }
  } catch (error) {
    rmSync(folder, { recursive: true, force: true })
    throw new Error((error.stderr || error.stdout || error.message || 'spin failed').trim().slice(-300))
  }
}

function resultEmbed(user, landed, label, stake, won, balance) {
  const net = won - stake
  const c = color(landed)
  return new EmbedBuilder()
    .setTitle(won ? '🎉 You won!' : '💸 No luck this time')
    .setDescription(
      `# ${EMOJI[c]} ${landed} ${c[0].toUpperCase() + c.slice(1)}\nYou bet **${stake.toLocaleString()}** on **${label}**.`,
    )
    .setColor(won ? 0x19b45a : 0xe5243b)
    .addFields(
      { name: '🪙 Bet', value: stake.toLocaleString(), inline: true },
      { name: '🏆 Payout', value: won.toLocaleString(), inline: true },
      { name: net >= 0 ? '📈 Net' : '📉 Net', value: `${net >= 0 ? '+' : '-'}${Math.abs(net).toLocaleString()}`, inline: true },
      { name: '💰 Balance', value: balance.toLocaleString() },
    )
    .setFooter({ text: user.displayName, iconURL: user.displayAvatarURL() })
    .setTimestamp()
}

const commands = [
  new SlashCommandBuilder()
    .setName('balance')
    .setDescription('Show your chip balance')
    .addUserOption((o) => o.setName('user').setDescription('Someone else (optional)')),
  new SlashCommandBuilder().setName('daily').setDescription('Collect 1,000 chips'),
  new SlashCommandBuilder()
    .setName('roulette')
    .setDescription('Spin the wheel')
    .addIntegerOption((o) => o.setName('bet').setDescription('Chips to bet').setRequired(true).setMinValue(MIN_BET).setMaxValue(MAX_BET))
    .addStringOption((o) => o.setName('type').setDescription('Bet type').setRequired(true)
      .addChoices(...Object.entries(BET_TYPES).map(([value, [name]]) => ({ name, value }))))
    .addIntegerOption((o) => o.setName('number').setDescription('Only for Specific Number (0-36)').setMinValue(0).setMaxValue(36)),
].map((c) => c.toJSON())

client.once(Events.ClientReady, async () => {
  await (GUILD_ID
    ? client.application.commands.set(commands, GUILD_ID)
    : client.application.commands.set(commands))
  console.log(`Logged in as ${client.user.tag}. Try /roulette.`)
})

async function handle(interaction) {
  if (!interaction.isChatInputCommand()) return

  if (interaction.commandName === 'balance') {
    const target = interaction.options.getUser('user') ?? interaction.user
    const data = load()
    const acct = account(data, target.id)
    save(data)
    await interaction.reply({ content: `**${target.displayName}** has **${acct.balance.toLocaleString()}** chips.`, flags: MessageFlags.Ephemeral })
    return
  }

  if (interaction.commandName === 'daily') {
    const now = Math.floor(Date.now() / 1000)
    const data = load()
    const acct = account(data, interaction.user.id)
    const wait = acct.last_daily + 86_400 - now
    if (wait > 0) {
      await interaction.reply({ content: `Already collected. Try again <t:${now + wait}:R>.`, flags: MessageFlags.Ephemeral })
      return
    }
    acct.last_daily = now
    acct.balance += DAILY_AMOUNT
    save(data)
    await interaction.reply({ content: `You collected **${DAILY_AMOUNT.toLocaleString()}** chips. Balance: **${acct.balance.toLocaleString()}**.` })
    return
  }

  if (interaction.commandName !== 'roulette') return

  const bet = interaction.options.getInteger('bet', true)
  const kind = interaction.options.getString('type', true)
  const pick = interaction.options.getInteger('number')
  if (kind === 'number' && pick === null) {
    await interaction.reply({ content: 'Pick a number 0–36 in the `number` option.', flags: MessageFlags.Ephemeral })
    return
  }

  const data = load()
  const acct = account(data, interaction.user.id)
  if (acct.balance < bet) {
    await interaction.reply({ content: 'You do not have enough chips.', flags: MessageFlags.Ephemeral })
    return
  }
  acct.balance -= bet
  save(data)
  await interaction.deferReply()

  const label = betLabel(kind, pick)
  const landed = randomInt(0, 37)
  let spinResult
  try {
    spinResult = await spin(landed)
  } catch (error) {
    const refund = load()
    account(refund, interaction.user.id).balance += bet
    save(refund)
    await interaction.editReply({ content: `Spin failed: ${error.message}` })
    return
  }

  const { result, gif, png, folder } = spinResult
  try {
    const spinner = new EmbedBuilder()
      .setTitle('🎰 Spinning…')
      .setDescription(`🪙 **${bet.toLocaleString()}** on **${label}**`)
      .setColor(0xf5c542)
      .setImage('attachment://roulette.gif')
    try {
      await interaction.editReply({ embeds: [spinner], files: [new AttachmentBuilder(gif, { name: 'roulette.gif' })] })
    } catch (error) {
      console.error('Could not post spin', landed, error.message)
    }

    await sleep(result.duration_ms + 500)
    const won = payout(kind, landed, pick, bet)
    const settled = load()
    const settledAcct = account(settled, interaction.user.id)
    settledAcct.balance += won
    save(settled)

    const embed = resultEmbed(interaction.user, landed, label, bet, won, settledAcct.balance)
    try {
      if (SWAP_STILL) {
        embed.setImage('attachment://roulette.png')
        await interaction.editReply({
          embeds: [embed],
          files: [new AttachmentBuilder(png, { name: 'roulette.png' })],
          attachments: [],
        })
      } else {
        await interaction.editReply({ embeds: [embed] })
      }
    } catch (error) {
      console.error('Could not edit spin', landed, error.message)
    }
  } finally {
    rmSync(folder, { recursive: true, force: true })
  }
}

client.on('interactionCreate', (interaction) => {
  handle(interaction).catch((error) => console.error('Interaction failed:', error))
})
client.on('error', console.error)

if (!TOKEN) {
  console.error('Set DISCORD_TOKEN in .env')
  process.exit(1)
}
client.login(TOKEN)
