# Planner: Borrowed Time on our own engine

Three rounds, each one: **plan → fix → review**. A round's review (a bot playthrough, screenshots and
measurements) writes the next round's list. Realism targets come from published human and physics data
and are checked by tests, not by eye.

Status marks: `[ ]` to do, `[x]` done and verified, `[~]` partly done (the note says what is missing).

## Round 1: from engine slice to a whole game

The engine slice could render, simulate and break things. The game around it was missing.

### World
- [x] Physics from the town: merged static colliders, roof prisms, poles and trunks (746 bodies, 1,756 colliders, built in 17 ms)
- [x] Props as Rapier bodies with real masses (crate 25 kg, couch 60 kg, fridge 70 kg, car 1,200 kg; `props` test)
- [x] Condemned structures (5, orange X) as breakable panel walls whose roof or tank falls when they give way
- [x] Wall rule: a sprint into a condemned wall breaks 0 of 88 panels; a thrown 30 kg armchair breaks one and 12 more
      lose support (`thrown_props_break_condemned_walls_and_the_body_does_not`)
- [x] Doors open for whoever walks up (1.45 rad) and close behind them (0.00 rad 3 s later)
- [x] Propane explosions and fire spread work, but one tank flattens a whole house (88 → 0 panels): too strong.
      *Done in round 2: one tank now blows out the nearest walls of a small house, not all of it.*
- [x] Debris capped at 260 pieces; old sleeping rubble cleared after 45 s

### Player
- [x] Human numbers: sprint 7.40 m/s (target 7.4), jump 0.96 m, double jump 1.67 m
- [x] Hold to fly: climb 7.2 m/s (brief 6.5–8), settles at 64.3 m (brief about 64)
- [x] Tackle (10 m/s for 0.42 s = 4.2 m) knocks a walker down 4 of 4 times from 2.4 m; grab, throw, flop
- [x] Third-person camera: one pause screenshot looked into a wall; not yet measured. *Measured from round 2 on:
      0 frames inside a wall on every seed of the final review.*

### People and cops
- [x] 30 walkers and 24 residents; knockdowns become ragdolls and get back up (6.05 s)
- [x] Heat never reached 1 star in a 240 s bot run with 11 knockdowns, so cops, the drone, the ambush and busts
      were never seen in play (fixed in round 2: witnesses phone it in; see round 2's review)

### Run rules (from the brief)
- [x] Clock, bust, combo, rush, dollas, tolerance, comedown, golden/laced/mercy rates (`run` tests)
- [x] Feats hidden until earned, dailies and streak, the chrome bank (Ð47 carried into run 2 of the bot run)

### Interface and sound
- [x] HUD, title, pause, settings with all four tabs, warning, results, tutorial prompts, the 18+ notice
- [x] Sound commands are sent; nothing yet checks what the synth actually outputs (round 3: the bot meters the
      synth's output to BS.1770)

### Platforms and tests
- [x] Native build (winit, wgpu, cpal, gilrs); web build (WebGL2, 5.8 MB wasm) shows the warning 0.56 s after load
- [x] Review bot: 240 s of play in about 40 s, 30 screenshots, per-second metrics, anomaly checks
- [x] 20 tests: unit tests plus whole-game scenarios driven through keys and mouse

### Round 1 review: what the bot, the tests and the screenshots found
Bot: seed 7, 240 s of play, 4 runs (63.5 s, 54.9 s, 90.2 s, cut off), sim + scene + interface median 0.86 ms,
p99 4.85 ms, max 9.5 ms a frame, 0 anomalies. Fixed during the review: knockdowns weren't scored (events cleared
before they were read), the town's static scenery wasn't uploaded, condemned walls were as strong as sound ones,
early tackle presses were dropped, the flight overshot the ceiling, menus selected whatever the resting mouse was
over.

## Round 2: fixes from round 1's review

### Heat, cops and consequences
- [x] Witnesses phone it in: a knockdown seen by a bystander adds heat after a short call; heat under one star
      cools slowly, so a few knockdowns bring the first cop. *3 knockdowns → 2 calls in progress → heat 1.20
      (1 star) 4 s later. Knocking the caller down drops the call.*
- [x] Prove the chase: a scenario where heat brings cops who path to the player (A*) and bust them if they stand still.
      *First cop 64.5 m out, closest approach 1.05 m, bust at 18.75 s, clock 200 → 173.2 (−10 s fine + drain).*
- [x] The drone launches against a flier at 2+ stars and the landing ambush waits below. *It used to appear 18 m over
      the player 0.25 s after a hop. Now it needs 2.5 s of flight more than 6 m up, takes off from the nearest cop
      (78 m away in the test) and flies over at up to 14 m/s: up after 3.7 s of climbing, within 8 m of the flier
      5.4 s later, 2 cops waiting below. A double jump at 2 stars doesn't bring it.*

### Destruction
- [x] One propane tank blows out the nearest walls of a small house (about a third to two-thirds of it), not all of it.
      *Walls behind other walls now get a quarter of the blast. A tank 1.5 m outside: near wall 22 → 0, far wall
      24 → 23 from the blast itself; 44 of 88 panels still up 3 s later after the roof comes down.*
- [x] Found while doing that: rubble spawned overlapping a wall corner, and a panel starting to fall from between its
      neighbours, were scored as heavy hits (the solver pushing them apart). Hits are now capped at the kinetic
      energy the bodies actually had going into the step (½·μ·v²). Things that break a panel carry on through the
      hole with the energy left. *30 kg armchair: 88 → 81 panels (a real hole), sprinting into it: 88 → 88.*

### Interface
- [x] Tutorial: each step moves on when done or after a while; it can't sit on "double jump" for a whole run.
      *Steps move on when done, skip what the player already did, wait at most 15 s, and the end is saved: a run
      that never double jumps or throws is through it in 55 s.*
- [x] Feats screen fits all 20 (two columns when wide, scrolls on phones). *Two columns of 10 at 1280×720 (name,
      bonus and what it asked for under it); one column on a 390×844 phone with drag, wheel and arrow scrolling and a
      position bar.*
- [x] Title text readable over a bright sky; the outfit screen shows the character. *A dark plate behind the title
      column; on phones the name shrinks to fit and the lines under it wrap. The outfit camera stands in front of the
      player, swaying slowly: right half on wide screens, top half on phones.*
- [x] Menu selection: a button that changes screens no longer leaves the new screen's cursor on the wrong item.
      *Test walks warning → title → outfit → title → settings by keyboard: every screen opens on item 0.*
- [x] Phones: the interface is drawn at the right size (it came out about twice too big and cropped). *The canvas
      is measured every frame: 390×844 CSS at 2× → a 780×1688 surface, warning screen fits (screenshot).*
- [x] The fps readout smoothed per frame, so a 3 fps machine read 30+. It's now smoothed over half a second of real
      time. (Headless software rendering here runs about 3 real frames a second; below 15 fps the game slows down
      rather than skipping time.)

### Camera, sound and platforms
- [x] Measure the third-person camera: never inside a wall over a whole bot run. *Measured every frame: eye inside
      a solid 28 of 14,162 frames (0.20%), a wall between it and the player 2 (0.01%). Not zero yet: Round 3.*
- [x] Measure the sound: render the synth offline during the bot run (peak never above 1.0, every event audible).
      *Peak 0.624, 0 samples over 1.0; 426 sounds within 20 m, none under 5% gain. Loudness median RMS 0.038
      (about −28 dBFS): quiet, Round 3.*
- [x] Bot: fly for real (it was cut off every 0.6 s), grab props near condemned buildings and throw at a panel.
      *Flights run their course (64.3 m reached, was 5.4 m). It pressed E every frame next to a prop, which grabs
      and drops (66 grabs, 0 throws); now 6 grabs → aimed lobs, 7 panels and 2 collapses in 240 s.*
- [x] Spare cops walk off to a patrol point and sign off out of the camera's sight (they used to blink out). *Test:
      2 cops walk off, one signs off 37 m away out of sight, 0 vanish in view; one coming back if heat rises.*

### Round 2 review: what the bot, the tests and the screenshots found
Bot: seed 7, 240 s, 1280×720, 35 screenshots. Frame (sim + scene + interface) median 0.73 ms, p95 0.91 ms, p99
1.17 ms, max 8.95 ms (round 1: 0.86 / 1.27 / 4.85 / 9.5). After the grab fix: 3 runs of 80.2 s, 74.2 s and 85.6+ s
(round 1: 63.5, 54.9, 90.2), 7 panels, 2 collapses, 2 booms, 1 fire, 1 cop down, 3 busts, 0 anomalies. 29 tests
pass (14 engine, 15 game scenarios and units on top of the earlier ones).

Seen in the screenshots: the tutorial starts over every run, so a player who dies at 45 s keeps reading "double
jump"; the propane fireball is an opaque white ball; score popups stack on top of each other and of speech bubbles;
the stash arrows along the top edge sit on the HUD panels; the bot walked into a house wall trying to reach a
stash inside (it steers straight, no paths); a first-person frame was all wall.

## Round 3: fixes from round 2's review

### Feel and realism
- [x] The tutorial carries over between runs: it resumes at the step you reached and skips what you've done.
      `the_tutorial_resumes_in_the_next_run`: a run ended on step 1 with the tackle done; the next run starts on step 1.
- [x] Explosions look like one. Built from the fireball correlation for propane (D = 5.8·m^(1/3) m, t = 0.45·m^(1/3) s,
      Lihou 1982; for a 9 kg cylinder 12.1 m and 0.94 s): a yellow flash, puffs that fly out, slow, rise and cool from
      yellow through orange to deep red, soot that comes in as it cools and climbs, a ground dust ring, sparks, and a
      light on the street. `a_tank_fireball_is_the_size_and_length_of_a_real_one`: widest 13.0 m at 0.87 s, burnt out
      at 1.00 s, soot up 7.5 m in 3 s. Filmstrip from the bot's `--boom` mode: flash at 30 ms, orange ball by 0.3 s,
      black soot by 1.3 s. (Self-lit colours were clipping to white in the post pass; they are now set at 1/1.6.)
- [x] The blast knocks people down, less behind cover: a wall between the blast and the chest halves both the reach
      and the push. The player is thrown too (not while JUGGERNAUT or hiding as an object).
      `a_blast_knocks_down_the_exposed_and_spares_the_sheltered`: a real tank fuse; the walker in the open 5.1 m away
      goes down, the one round the corner at 5.1 m stays up, the player 6.1 m away is thrown.
- [x] The third-person camera keeps 0.2 m off walls and props (a swept ball, not a ray), re-checks the eased position
      round corners, and only shakes where the shake can't push it into something. Bot, 240 s, 14,399 frames in play,
      both views, near-plane ball 0.13 m: inside something solid 0 (round 2: 28, with a smaller ball and third person
      only), a wall between camera and player 0 (round 2: 2).
- [x] First person: the eye is checked against a 0.15 m ball (the near plane reaches 0.13 m); bob and shake are dropped,
      then the eye lowered, when it would touch a wall or a low ceiling. Counted in the same 0 above.

### Interface
- [x] Score popups stack instead of overlapping, and keep clear of speech bubbles: the HUD keeps a list of the space it
      has used, and every label looks for the nearest free spot (along its float direction, then back, then the
      columns either side). Two people talking at once stack their bubbles, with the tail stretched to the head.
      `popups_and_bubbles_never_pile_up`: six small popups, two big ones and three talking people in one spot,
      20 boxes on screen, 0 overlapping pairs (before: 8 pairs). Bot `--hud` shot to look at.
- [x] Stash arrows stay out of the HUD panels: an arrow that lands on a panel (or another arrow) slides in along the
      same line, so it still points the right way. On-screen stash labels drop below a panel they'd sit under.

### Sound
- [x] Louder with a limiter, to the published targets: +3.3 dB make-up into a look-ahead peak limiter (1.3 ms,
      150 ms release, ceiling -1 dBFS), with a knee behind it instead of a tanh on everything. Phones get +5 dB more.
      Targets: -24 ±2 LKFS for home platforms and -18 ±2 for portable ones (ITU-R BS.2434), -1 dBTP peak
      (Audiokinetic's mastering guide). The bot now meters loudness after BS.1770 (K-weighting, gating; calibrated in
      `the_loudness_meter_reads_the_standard_tones`: -3.01 / 0.00 / -20.00 LUFS on the standard tones).
      240 s run: desktop -23.0 LUFS integrated, loudest 3 s -16.9; phone -18.1 LUFS, loudest 3 s -13.6; peak 0.892
      (-1.0 dBFS) on both, 0 samples over 1.0; the limiter works in 0.2% (desktop) and 0.6% (phone) of frames.
      Round 2 for comparison: RMS median 0.038; now 0.073 on desktop.

### Review bot
- [x] It follows routes on the nav grid (A* on its own copy; replanned when the goal moves 2 m or every 2 s) whenever a
      wall stands between it and its goal. Four seeds x 240 s, routes against steering straight (`--no-routes`):
      grabs 54 / 38, panels broken 167 / 119, knockdowns 68 / 41, on a route 34-51% of its walking, 0 routes
      not found. Goals given up as stuck stayed at 10 / 10: what still stops it is not walls (props, roof edges).
- [x] More of its grabs end in a throw: it only carries a prop to a condemned building within 70 m, and otherwise
      throws it at someone nearby. Four seeds: 44 of 54 grabs thrown (81%), all at walls; 8 dropped, 1 lost in a fall,
      1 tank went off in the hands (round 2: 1 throw from 6 grabs).
- [x] Found on the way: a propane tank going off in the hands crashed the game once blasts threw the player (letting
      go set the velocity of a body the blast had removed). The release now checks the prop is still there and the
      physics setter ignores removed bodies. `a_tank_that_goes_off_in_the_hands_throws_the_player` fails without the
      fix (panic) and passes with it.

## Round 3 review: what the bot, the profiler and the screenshots found, and the fixes
Method: the review bot on six seeds (3, 7, 11, 19, 23, 31), 240 s each at 1280x720, run one at a time so frame times
aren't shared; a per-section profiler in its CSV (player, physics, people, rules, scene, interface, searches per second);
32 screenshots per run; then a test for each fix. Every finding below came out of those, and every fix was measured.

### Found and fixed
- [x] **Frame spikes up to 9.5 ms: a pathfinding storm.** Cops called off a chase were sent across town; a trip over
      about 140 m ran out of its 9,000-cell search budget, failed, and was retried every tick. Now a search that runs
      out of budget returns the stretch to the closest point it reached (a leg), the next leg is planned when that one
      is walked, failures back off, and cops sign off at nearer patrol points. Seed 7: searches 4,950 -> 369 per run,
      peak 362 -> 12 per second; the crowd's worst second 5.19 -> 0.75 ms. `out_of_budget_still_makes_headway` (a
      capped search still gets 7 m closer: 16.8 m from the goal, from 24 m), `cops_called_off_walk_away_without_flooding_the_planner`
      (8 cops, worst 10 searches/s, all gone 27 s after the heat drops).
- [x] **Cops stuck on parked cars.** A car that has come to rest is stamped onto the walking grid (its turned footprint
      plus 0.3 m) and lifted when it moves. "At rest" means barely moving (under 0.2 m/s and 0.3 rad/s) rather than
      asleep, because cops pressing on a car keep the physics from putting it to sleep. Someone pressed against
      something for 0.6 s steps to the freer side for 0.8 s. `a_parked_car_is_walked_round_until_it_moves` (13.4 m round
      a car across the way); without the stamps, 3-6 cops are left stuck in the called-off test.
- [x] **Off-duty cops lingered in plain view** at patrol points: they now sign off once outside the camera's 65 degree
      cone or behind walls (two rays), and walk on to a point 10 m farther from the player if they arrive in view.
- [x] **The interface was rebuilt every frame** (a font parse and a 1 MB glyph atlas: a `mem::take` on a struct whose
      default builds a new one). 0.511 -> 0.014 ms per frame.
- [x] Frame totals after those three, seed 7 (simulation + scene + interface, no GPU): average 1.38 -> 0.43 ms, p95
      3.68 -> 1.42, p99 5.88 -> 2.23, max 9.49 -> 5.24 ms.
- [x] **Smoke, soot, dust and the fireball's rim were hard-edged balls.** Each puff is now four nested shells whose
      opacities stack to the old one (each layer 1 - (1 - a)^w), squashed and turned per puff. Checked on before/after
      crops of the `--boom` filmstrip: soft soot, a softer fireball edge, dust that reads as haze.
- [x] **Trapped under a trailer roof** (seed 3: the player stood inside a collapsed roof for over 4 s). A falling roof,
      or rubble hitting him harder than 2.5 m/s, now knocks the player down; pinned in place for 1 s, he eases to the
      nearest spot he fits; getting up picks a free spot. `a_roof_coming_down_floors_the_player_and_he_gets_out`:
      floored 1.02 s after the collapse, up at 2.55 s, walks 6.0 m away; it fails with the knockdown off. It fired 2
      times in 6 x 240 s; with it off (`--no-rubble`) four seeds gave chaos 96,316 / knockdowns 38 / panels 65 against
      88,282 / 40 / 77 with it on.
- [x] **Indoors, the third-person camera filled the screen with the player's hat.** The camera keeps off the walls, so
      in a small room it ends up right behind his head. His model now fades (to 15% at 0.5 m) when the eye is within
      1.3 m of his body. Same frames before and after, seed 31 at 90 s and 210 s.
- [x] **Two "ADRENALINE RUSH +5 s" lines at once.** A hit that crosses two 3,000-point marks, or a second rush while the
      first line is up, adds to one line ("ADRENALINE RUSH +10 s"); each mark still pays its 5 s. `rushes_share_one_line`.
- [x] **The bot's "stuck" counts were mostly the game holding the player still on purpose.** Each goal it gives up on is
      now logged with what the body was pressed against and the player's state. Of 19 on seeds 7/11/23/31: 15 during
      SALVIA's INANIMATE trip (you're furniture for 15 s), 3 in the laced fold, 1 a carried prop jammed in a doorway
      among furniture. The bot now waits those trips out (the anomaly check already ignored them): 0 give-ups on the
      same seeds.
- [x] **Doorways on the walking grid were twice as wide as the doors.** The one real give-up left (seed 3) was the
      bot pressed into a door jamb, following a route the grid said was open. The cut-out cleared every 0.5 m cell that
      a 1.1 m box touched, so a 1 m door came out 2 m wide, with a free cell inside each jamb, for everyone who walks:
      people, cops and the bot. The cut now follows the door: cells whose centres lie within 0.3 m of its middle along
      the wall, and within 0.75 m across it, which opens every row the inflated wall blocked wherever it falls on the
      grid. `a_doorway_opens_only_as_wide_as_the_door` (a door off the grid lines, both turns: jambs stay blocked, all
      three rows open, the route crosses within 0.3 m of the middle). Paired A/B on 12 new seeds
      (101-112), the old cut against this one: goals given up 1 / 0 (the old one is the same jamb, reached on another
      seed), anomalies 1 / 0, grabs 70 / 64, throws 53 / 54, panels 86 / 174, knockdowns 72 / 103. The crowd's route
      searches follow the heat, not the doors (one new-cut seed reached 5 stars: 399 searches, at most 14 a second).

### The bot on the final code
Six seeds x 240 s, 1280x720. Frame = simulation + scene + interface (no GPU), in ms.

| Seed | Median | p95 | p99 | Max | Loudness (LUFS) | Peak (dBFS) | Anomalies | Gave up | Chaos | Knockdowns | Panels | Stashes |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 3 | 0.21 | 0.41 | 0.59 | 2.19 | -23.3 | -5.2 | 0 | 0 | 13,703 | 9 | 20 | 10 |
| 7 | 0.18 | 0.37 | 0.53 | 2.19 | -23.4 | -3.9 | 0 | 0 | 5,991 | 13 | 0 | 11 |
| 11 | 0.20 | 0.33 | 0.43 | 3.01 | -23.1 | -5.6 | 0 | 0 | 3,286 | 5 | 0 | 9 |
| 19 | 0.22 | 0.59 | 1.06 | 2.53 | -23.1 | -5.4 | 0 | 0 | 15,717 | 4 | 40 | 8 |
| 23 | 0.27 | 0.50 | 0.71 | 2.20 | -23.1 | -1.0 | 0 | 0 | 25,887 | 8 | 26 | 17 |
| 31 | 0.27 | 0.56 | 0.73 | 4.01 | -23.3 | -5.9 | 0 | 0 | 14,287 | 8 | 7 | 13 |

Round 2's review for comparison (seed 7): median 0.73, p95 0.91, p99 1.17, max 8.95 ms.

Camera: 0 frames with the near plane inside something solid and 0 with a wall between camera and player on every seed
(both views). Sound: integrated loudness -23.1 to -23.4 LUFS (target -24 +-2 for home platforms), 0 samples over full
scale on any seed.

### Why the totals are lower than the routes A/B earlier in round 3
That A/B (seeds 7/11/23/31: chaos 101,564, knockdowns 68, panels 167) ran before the mercy-stash fix: seed 23 picked up
32 stashes and spent 207 s on stash runs, sprinting through crowds (14 knockdowns with 12 s of chasing). The same
seeds after this review's fixes: 88,282 / 40 / 77. It isn't the rubble knockdown (above), and it isn't the sidestep:
knockdowns per minute of chasing were 13.5 with it and 13.0 without. One seed's total swings from 3,000 to 40,000
with small changes, which is why each fix here has its own test rather than leaning on run totals.

### Left open
- ~~39 Clippy style warnings~~ Cleared when shipping: 0 on desktop and web, tests included (`-D warnings`).
- Measured on a software GPU (llvmpipe) and in desktop Chromium only; not yet on real phones or GPUs.
- A carried prop can still jam in a doorway among furniture; the player can drop it and walk on.
- The roadmap's larger items are still to do: more detailed people and car models, a map five times the size, new
  events.
