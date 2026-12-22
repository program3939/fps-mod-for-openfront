# FPS mod for OpenFront (unofficial)

A small performance mod for the Steam version of [OpenFront](https://github.com/openfrontio/OpenFrontIO). A private project, **not made or officially supported by OpenFront**. Contains no OpenFront code.

## Read this before using it
Section 6.5 of the [Terms of Service](https://openfront.io/terms-of-service.html) forbids modified clients and add-on software without written approval, even if they give no advantage. You risk a ban. **Get your own approval first.** This is why there is only source code here and no ready-made download.

## What it does
- **Log filter:** identical warnings are written at most 5 times per 10 seconds. Errors always get through.
- **Reduced motion:** turns on the game's own reduced motion mode during a match. Only with a frame limit, because without one it caused hitches in testing.

No automation, no extra game information, no changes to gameplay or network traffic. All of the mod's code is in [mod/mod.js](mod/mod.js).

## Measurements
Offline matches with 400 bots, GTX 1060, i7-4790K, 1080p, 179 Hz. Single measurements on one PC, no guarantee.

| Case | without | with |
|---|---|---|
| Main process response time at 1,000 warnings/s (p95) | 16–20 ms | 2 ms |
| FPS with no HUD animations running | 180 | 180 |
| FPS with HUD animations (alliance timer, tutorial highlight) | 164 | 179 |
| 1% low in that case | 44 | 80 |
| 32-minute match, 6 samples | 141–179 | 163–180 |

## Build and use
```
cargo build --release
target\release\openfront-fps-mod.exe
```
The dialog installs the mod, reinstalls it (needed after every game update) or removes it. The original is kept next to it as `app.asar.vor-fps-mod`. Without the dialog: `--install`, `--uninstall`, `--status`.

To switch it off for a moment: environment variable `OPENFRONT_FPS_MOD=0`.

Tests: `cargo test` and `node --test mod/test.js`.

## License
AGPL-3.0, see [LICENSE](LICENSE).
