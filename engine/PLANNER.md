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
- [~] Propane explosions and fire spread work, but one tank flattens a whole house (88 → 0 panels): too strong
- [x] Debris capped at 260 pieces; old sleeping rubble cleared after 45 s

### Player
- [x] Human numbers: sprint 7.40 m/s (target 7.4), jump 0.96 m, double jump 1.67 m
- [x] Hold to fly: climb 7.2 m/s (brief 6.5–8), settles at 64.3 m (brief about 64)
- [x] Tackle (10 m/s for 0.42 s = 4.2 m) knocks a walker down 4 of 4 times from 2.4 m; grab, throw, flop
- [~] Third-person camera: one pause screenshot looked into a wall; not yet measured

### People and cops
- [x] 30 walkers and 24 residents; knockdowns become ragdolls and get back up (6.05 s)
- [ ] Heat never reached 1 star in a 240 s bot run with 11 knockdowns, so cops, the drone, the ambush and busts
      were never seen in play (fixed in round 2: witnesses phone it in; see round 2's review)

### Run rules (from the brief)
- [x] Clock, bust, combo, rush, dollas, tolerance, comedown, golden/laced/mercy rates (`run` tests)
- [x] Feats hidden until earned, dailies and streak, the chrome bank (Ð47 carried into run 2 of the bot run)

### Interface and sound
- [x] HUD, title, pause, settings with all four tabs, warning, results, tutorial prompts, the 18+ notice
- [~] Sound commands are sent; nothing yet checks what the synth actually outputs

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

## Round 3 review
Written when round 3's fixes are in.
