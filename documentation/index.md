# roulette-gif

Give it a roulette number. It creates a transparent 400×400 spinning wheel GIF
that lands on that number, plus a PNG of the final frame. It was built for
Discord bots, but it is just a command-line program.

<img class="rg-demo" src="/media/demo.gif" width="320" height="320" alt="Roulette wheel spinning and landing on 17 black">

```bash
roulette-gif 17 --out spin.gif --still-out spin.png
# spin.gif is the animation. spin.png is the final frame.
# The JSON on stdout contains both paths, duration_ms and settle_ms.
```

<PageLink href="/get-started" class="rg-button">Get started</PageLink>
