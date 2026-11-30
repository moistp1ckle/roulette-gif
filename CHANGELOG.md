# Changelog

## 0.1.0

First public release.

- GIF is the default output; `--format webp` is opt-in.
- Faster GIF path: flat-interior pixels, parallel LZW and a still PNG on a
  separate thread.
- `--timings` JSON and `--verbose` phase output.
- Five-page docs with one Python bot and one Node.js bot.
- Bots support `/balance`, `/daily` and
  `/roulette bet:<amount> type:<choice> [number:<0-36>]`.

## Earlier development

- Revision 10: 0.82 loser dimming, shared reveal and chip badge.
- Revision 9: wheel anti-aliasing and pixelation work.
- Revision 8: fret ticks, badge and temp-file cleanup.
- Revision 7: layered maroon cone.
- Revision 6: backward-planned landing, teeter and still PNG.
