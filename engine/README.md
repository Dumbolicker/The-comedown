# Borrowed Time on its own engine

Borrowed Time, the whole game, on an engine written for it in Rust. It runs as a desktop app and in the browser
(WebGL2, with touch controls on phones). Satire for adults (18+).

It's a clean-room build: written from public documentation, physics and published body measurements. It uses no code
from any other game. Goat Simulator's code isn't public, so any copy of it online would be leaked, and none of it is
used here. What the two share is the genre: physics comedy, where bodies flop and things break.

![Four frames from a review-bot run: a knockdown on a crosswalk, a house being wrecked at a x4 combo, flying high over the town, the plaza](../screenshots/engine/round3_review.jpg)

## Play it

```bash
cd engine
cargo run -p bt_game --release                      # desktop window (Windows, macOS, Linux)
bash web/build.sh && python3 -m http.server -d web 8765   # browser: open http://localhost:8765
```

On Linux without a GPU, install Mesa's software Vulkan driver first (`apt install mesa-vulkan-drivers`). The web build
needs `rustup target add wasm32-unknown-unknown`, `wasm-bindgen-cli` 0.2.130 and binaryen 116 or newer. The page shows
the download's progress; a browser with WebGL2 turned off gets a message saying so, without downloading the game.

| Action | Keys (rebindable in Settings) | Gamepad | Touch |
| --- | --- | --- | --- |
| Move | WASD or arrows | left stick | left side of the screen |
| Look | mouse (where a page can't capture the mouse, hold the right button and drag) | right stick | drag on the right side |
| Jump (hold in the air to fly) | Space | A | JUMP |
| Sprint | Left Shift | left trigger or L3 | |
| Tackle, throw | left click or F | X or right trigger | TACKLE |
| Grab, use | E | Y | GRAB |
| Flop | Q | B | FLOP |
| Holler | H | LB | YELL |
| First person | X | R3 | 1P |
| Pause | Esc or P | Start | II |
| Restart the run | R | | |

## What's in it

| Part | Files | What it does |
| --- | --- | --- |
| Physics | `bt_engine/src/physics.rs` | Rapier 0.36 at a fixed 60 Hz, real gravity, and the impulse of every hit, so the game can tell how hard things collide |
| Active ragdoll | `bt_engine/src/ragdoll.rs` | A 75 kg body of 11 parts with joints limited the way human joints are; segment masses from Winter's anthropometry tables |
| Breakable buildings | `bt_engine/src/destruct.rs`, `bt_game/src/world.rs` | Walls of panels (wood, glass, brick) that break when a hit's energy (E = J²/2m) reaches their strength; unsupported panels and roofs fall. Condemned buildings come down from props, blasts and JUGGERNAUT, never from the player's body |
| Renderer | `bt_engine/src/render.rs`, `*.wgsl` | wgpu 30 on Vulkan, Metal, DX12 and WebGL2: instanced shapes, triplanar textures, a sun with soft shadows, point lights, fog, soft smoke, an interface layer. Everything is kept in 48 m squares, and each pass (camera, shadow map, ground reflection) draws only the squares it can see |
| Walking grid | `bt_engine/src/nav.rs` | A 0.5 m grid with A*, partial routes when a search runs out of budget, parked cars stamped as obstacles, doorways cut as wide as the door |
| Interface, sound | `bt_engine/src/ui.rs`, `audio.rs`, `bt_game/src/hud.rs`, `menu.rs`, `sound.rs` | Text from one bundled font; a synth with music (94 BPM), effects, ambience and a peak limiter, metered to BS.1770 |
| The town | `bt_game/src/town.rs`, `town/*.rs` | A county-seat town on a real street grid ([`docs/TOWN_PLAN.md`](../docs/TOWN_PLAN.md)): 16 blocks of 56 m, 10 m streets and an 18 m Main Street with angle parking. Two-part commercial blocks downtown, a town hall on the square, ranch, Cape Cod, bungalow and gable-front houses on 55 × 82 ft lots, a fire station, a post office, a park, a gas station, a motel, a trailer park, an office tower, a building site, the railroad and a grain elevator; five condemned structures |
| People and cops | `bt_game/src/people.rs` | Walkers on routes and residents at home who stop, stare, talk, flee and get knocked down; witnesses who phone it in; cops who chase, ambush and bust you, then walk away out of sight when called off |
| Run rules | `bt_game/src/run.rs` | The brief's numbers: a 30 s clock capped at 240 s, busts (-10 s, -25% of dollas), combos to x4, +5 s per 3,000 chaos, tolerance, comedown, the shakes, nine made-up substances, golden, laced and mercy stashes, feats, dailies, the chrome bank |
| Player | `bt_game/src/player.rs` | Kinematic controller, jump, double jump and flight, tackle, grab and throw, flop, first person |
| Platforms, saving | `bt_game/src/platform.rs`, `input.rs`, `save.rs`, `settings.rs` | winit window or browser canvas; keyboard, mouse, gamepad and touch; saves on disk or in browser storage |
| Review bot, scenario tests | `bt_game/src/bot.rs`, `scenarios.rs` | A bot that plays a whole session headless and writes screenshots, per-second metrics and a report; tests that drive the whole game through keys |

## How it was built

Three rounds of plan, fix and review, written up in [`PLANNER.md`](PLANNER.md). Each review (a bot playthrough,
screenshots, measurements) wrote the next round's list, and every fix has a test or a measured before and after.
Round 3's review found and fixed, among others: a pathfinding storm behind 9.5 ms frame spikes, an interface rebuilt
every frame, cops stuck on parked cars, the player trapped under a fallen roof, and doorways on the walking grid that
were twice as wide as the doors.

## Measured

Final review, 11 December 2026, on a 4-core cloud machine with no GPU (Mesa llvmpipe). Six seeds x 240 s of play at
1280x720; frame = simulation + scene + interface, without the GPU.

| Check | Result |
| --- | --- |
| Frame time, median | 0.18-0.27 ms depending on the seed |
| Frame time, worst p99 / worst single frame | 1.06 ms / 4.01 ms (round 2: p99 1.17, max 8.95 ms) |
| World build | 16-19 ms |
| Camera near plane inside something, or a wall between camera and player | 0 frames of about 14,400 on every seed |
| Loudness | -23.1 to -23.4 LUFS integrated (target -24 +-2), 0 samples over full scale |
| Bot anomalies (stuck, through the floor, not-a-number) | 0 on every seed |
| Web download | 5.3 MB wasm, 2.1 MB gzipped; the game running 0.66 s after the page starts loading (desktop Chromium, software WebGL, local server) |
| Tests | 19 engine and 38 game tests pass (2 long ones ignored by default) |

## Review bot

```bash
./target/release/borrowed_time --bot out/ --secs 240 --seed 7
```

Writes `out/report.txt`, `out/metrics.csv` and about 30 screenshots, and reports what the renderer drew (scenery
per pass, draw calls, triangles). `--town` instead takes one shot of each kind of place in town (Main Street, the
square, a side street, the gas station, the motel and so on) with per-view draw counts, and `--showcase` five fixed
views. Flags: `--size WxH`, `--no-render` (no
screenshots), `--no-routes` (steer straight instead of following the walking grid), `--no-rubble` (no roof and rubble
knockdowns), `--touch` and `--hud` (staged interface shots), `--boom` (a propane tank filmed at fixed times).

## Tests

```bash
cargo test --release --workspace
cargo clippy --workspace --release --all-targets -- -D warnings                              # desktop, tests included
cargo clippy -p bt_game --release --target wasm32-unknown-unknown --all-targets -- -D warnings  # the web build
```

## Dependencies

All versions are pinned exactly in `Cargo.toml`, with `Cargo.lock` committed.

| Crate | Version | License | Why |
| --- | --- | --- | --- |
| rapier3d | 0.36.1 | Apache-2.0 | physics |
| wgpu | 30.0.2 | MIT or Apache-2.0 | graphics on Vulkan, Metal, DX12 and WebGL2 |
| glam | 0.33.12 | MIT or Apache-2.0 | math (the version Rapier uses) |
| winit | 0.30.13 | Apache-2.0 | windows and input |
| cpal | 0.18.2 | Apache-2.0 | sound output |
| gilrs | 0.11.2 | MIT or Apache-2.0 | gamepads |
| fontdue | 0.9.5 | MIT or Apache-2.0 or Zlib | text |
| serde, serde_json | 1.0.230, 1.0.157 | MIT or Apache-2.0 | saves and settings |
| bytemuck, pollster, image | 1.25.2, 1.0.3, 0.25.10 | MIT, Apache-2.0, Zlib | GPU buffers, headless rendering, PNG screenshots |
| wasm-bindgen, js-sys, web-sys, wasm-bindgen-futures, console_error_panic_hook | 0.2.130, 0.3.107, 0.3.107, 0.4.80, 0.1.7 | MIT or Apache-2.0 | the browser build |

`cargo audit` (11 Dec 2026, 1,641 advisories, 322 packages): 0 vulnerabilities. It reports 10 warnings:

| Package | Warning | Assessment |
| --- | --- | --- |
| heapless 0.8.0 (9 advisories, RUSTSEC-2026-0574 to -0582) | unsound | Comes in through Rapier's spatial index (rstar 0.13), which only uses heapless's `BinaryHeap`. None of the advisories covers `BinaryHeap`; they're in `Deque`, `IndexMap`, `SortedLinkedList`, `Spsc`, `HistoryBuf`, `vec::IntoIter` and the pool stack. Fixed in heapless 0.9.4, which rstar 0.13 can't use yet |
| ttf-parser 0.25.1 (RUSTSEC-2026-0192) | unmaintained | Through fontdue; it only parses the one font bundled with the game |

Yanked versions of serde and pin-project-lite were replaced. Every package's license is permissive (MIT, Apache,
Zlib, BSD, ISC, Unlicense; one offers LGPL as a third choice next to MIT and Apache).

## Not verified, and next

- Measured on a software GPU and in desktop Chromium; not yet on real phones or GPUs.
- From the roadmap, still to do: more detailed people and car models, new events. The town is now about 3.1 times its
  old area, on a real street grid, with the culling the bigger map needed.
