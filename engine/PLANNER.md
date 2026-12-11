# Planner: Borrowed Time on our own engine

Three rounds, each one: **plan → fix → review**. A round's review (a bot playthrough, screenshots and
measurements) writes the next round's list. Realism targets come from published human and physics data
and are checked by tests, not by eye.

Status marks: `[ ]` to do, `[x]` done and verified, `[~]` partly done (the note says what is missing).

## Round 1: from engine slice to a whole game

The engine slice could render, simulate and break things. The game around it was missing.

### World
- [ ] Physics from the town: merged static colliders, roof prisms, poles and trunks
- [ ] Props as Rapier bodies with real masses (crate 25 kg, couch 60 kg, fridge 70 kg, car 1,200 kg)
- [ ] Condemned structures (5, orange X) as breakable panel walls whose roof or tank falls when they give way
- [ ] Wall rule: condemned walls break from props, explosions and JUGGERNAUT, not the player's body
- [ ] Doors that open for whoever walks up and close behind them
- [ ] Propane explosions (blast falls off with the inverse square), fire spreading through wood
- [ ] A debris cap so rubble can't pile up past the frame budget

### Player
- [ ] Character controller with human numbers: walk 1.4 m/s base pace, jog 4 m/s, sprint 7 m/s, a 1.1 m jump
- [ ] Double jump, hold to fly (climb 6.5–8 m/s, glide down 2.6–5 m/s, ceiling about 64 m)
- [ ] Tackle (about 4.5 m), grab and throw (props up to 40 kg), flop into a ragdoll, holler
- [ ] Third-person camera that doesn't clip through walls; first-person on X

### People and cops
- [ ] Walkers on the sidewalks, residents who leave by the door, all knocked into ragdolls by hits
- [ ] Heat up to 5 stars; cops who find paths with A*, a drone against flying, a landing ambush, busts

### Run rules (from the brief)
- [ ] Clock 30 s start, 240 s cap, 1 s/s drain; bust −10 s and −25% dollas
- [ ] Chaos, combo up to ×4, +5 s per 3,000 chaos, dollas = points ÷ 8
- [ ] 9 stashes with their effects, tolerance ×0.62 (floor 0.2, one stack fades per 20 s),
      comedown, overamped, the shakes, golden (8.5%), laced and mercy stashes
- [ ] Feats hidden until earned, three dailies and a streak, the chrome bank (10% in, up to Ð250 out)

### Interface and sound
- [ ] HUD, title, pause, settings (quality, volumes, look, rebinding), first-launch flashing warning,
      reduced flashing, shake slider, results, tutorial prompts, the 18+ satire notice
- [ ] Sounds through the synth with distance falloff (60 m → 14%), music at 94 BPM, ambience, four buses

### Platforms and tests
- [ ] Native window with keyboard, mouse and gamepad; web build with touch; saves on both
- [ ] A headless bot that plays a run and screenshots every system

## Round 2
Written by round 1's review.

## Round 3
Written by round 2's review.
