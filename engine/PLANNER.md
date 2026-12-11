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
      were never seen in play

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
- [ ] Witnesses phone it in: a knockdown seen by a bystander adds heat after a short call; heat under one star
      cools slowly, so a few knockdowns bring the first cop
- [ ] Prove the chase: a scenario where heat brings cops who path to the player (A*) and bust them if they stand still
- [ ] The drone launches against a flier at 2+ stars and the landing ambush waits below

### Destruction
- [ ] One propane tank blows out the nearest walls of a small house (about a third to two-thirds of it), not all of it

### Interface
- [ ] Tutorial: each step moves on when done or after a while; it can't sit on "double jump" for a whole run
- [ ] Feats screen fits all 20 (two columns when wide, scrolls on phones)
- [ ] Title text readable over a bright sky; the outfit screen shows the character
- [ ] Menu selection: a button that changes screens no longer leaves the new screen's cursor on the wrong item
- [ ] Phones: the interface is drawn at the right size (it came out about twice too big and cropped)

### Camera, sound and platforms
- [ ] Measure the third-person camera: never inside a wall over a whole bot run
- [ ] Measure the sound: render the synth offline during the bot run (peak never above 1.0, every event audible)
- [ ] Bot: fly for real (it was cut off every 0.6 s), grab props near condemned buildings and throw at a panel

## Round 3
Written by round 2's review.
