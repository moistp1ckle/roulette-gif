<p align="center">
  <img src="documentation/public/media/demo.gif" width="400" height="400" alt="roulette-gif logo">
</p>

<h1 align="center">roulette-gif</h1>

<p align="center">
  Give it a roulette number. Get a transparent spinning wheel GIF that lands there,
  plus a PNG still and one JSON line.
</p>

## Install

Download the latest binary from
[GitHub Releases](https://github.com/moistp1ckle/roulette-gif/releases/latest)
for Windows, macOS or Linux, or build it:

```bash
cargo build --release
```

## Use

```bash
roulette-gif 17 --out spin.gif --still-out spin.png
```

```json
{"ok":true,"path":"C:\\Temp\\spin.gif","still_path":"C:\\Temp\\spin.png",
 "number":17,"color":"black","duration_ms":5500,"settle_ms":4000,
 "size_bytes":2299521,"format":"gif"}
```

The first number is the winning pocket. `spin.gif` is the animation;
`spin.png` is the final frame. Use `--format webp` for true colour.

## Discord bot

There is a complete Python and Node.js bot in the
[docs](https://moistp1ckle.github.io/roulette-gif/discord-bot). It has
`/balance`, `/daily` and `/roulette bet:100 type:Red`, and takes about 10 minutes
to set up.

## Preview:
<br>

<div align="center">
<table align="center">
  <tr>
    <td align="center">
      <video src="https://github.com/user-attachments/assets/ab60ae36-52c2-4d00-b477-4708323022cb" width="320" controls muted></video>
    </td>
  </tr>
</table>
</div>

## Documentation

**[Open the docs](https://moistp1ckle.github.io/roulette-gif/)** ·
[CLI reference](https://moistp1ckle.github.io/roulette-gif/cli)

## License

MIT. See [LICENSE](LICENSE). The bot examples use virtual currency only.
