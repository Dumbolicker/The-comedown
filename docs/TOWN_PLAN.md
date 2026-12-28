# The town plan, after real towns (28 Dec 2026)

Requested: "Make sure that the architecture and city layout look like they would actually be used in real life (base
the city layout and buildings in real life buildings)."

The old town was a 157 m square of 28 m blocks (92 ft, under half a real block) with buildings set down wherever they
fit. The new one is laid out like a small American county-seat town, with real street widths, real lot sizes and real
building types. The code is `engine/crates/bt_game/src/town.rs` and the modules under `town/`.

Pictures: `screenshots/town/before_after.jpg` (the same fixed cameras in the old town and the new one) and
`screenshots/town/tour.jpg` (one view of each kind of place, from `borrowed_time --bot out/ --town`).

## The plan

```
                 north: the railroad, the grain elevator
     ┌──────────┬──────────┬──────────┬──────────┐
     │ houses   │ fire stn │ houses   │ trailer  │
     │          │ post off.│          │ park     │
     ├──────────┼──────────┼──────────┼──────────┤
     │ houses   │ downtown │ downtown │ gas and  │
     │          │          │          │ strip    │
 ════╪══════════╪══ Main Street, 18 m, angle parking ══╪════  the highway, both ways
     │ park and │ town     │ downtown │ office   │
     │ water tw │ square   │          │ tower    │
     ├──────────┼──────────┼──────────┼──────────┤
     │ houses   │ houses   │ building │ motel    │
     │          │          │ site     │          │
     └──────────┴──────────┴──────────┴──────────┘
```

16 blocks of 56 m (184 ft), cut by 10 m local streets and an 18 m Main Street: 274 × 282 m in all, about 3.1 times
the old area. Downtown is the three blocks round the town square, as in a courthouse-square town. The gas station sits
where Main Street leaves town. The trailer park, the motel and the building site are at the edges, where land is cheap.
The railroad and the grain elevator are just outside town, and the elevator is the tallest thing on the skyline, as in
most Midwest farm towns. Five structures are still condemned: the two houses nearest the trailer park, one other house,
one trailer and the water tower.

## Numbers used

| What | In the game | Real reference |
| --- | --- | --- |
| Block | 56 m (184 ft) curb to curb | Small for a US town: Portland's famously short blocks are 200 ft |
| Local street | 10 m: two 10 ft lanes plus a 7 ft parking lane each side | [NACTO lane widths](https://nacto.org/publication/urban-street-design-guide/street-design-elements/lane-width/) (10 ft lanes in cities, 7–9 ft parking lanes), [Minneapolis street design guide](https://sdg.minneapolismn.gov/design-guidance/roadways/lane-widths) |
| Main Street | 18 m: two lanes and 45° angle parking each side | Stalls 9 × 18 ft on 24 ft aisles: [North Salt Lake code](https://codelibrary.amlegal.com/codes/northsaltlakeut/latest/northsaltlake_ut/0-0-0-18261) |
| Sidewalks | Houses: 1.3 m tree lawn and 1.7 m walk. Downtown: 4 m of paving, 4.5 m on Main Street, trees in grates | Street trees every 30–40 ft in a planting strip: [NC Forest Service](https://www.ncagr.gov/divisions/nc-forest-service/NCFS-UCF_Street%20Tree_Planting_Site_Standards.pdf/open), [Minneapolis](https://sdg.minneapolismn.gov/design-guidance/boulevards-and-furnishings/street-trees), [Raleigh](https://udo.raleighnc.gov/node/381) |
| House lots | 6 per block, 16.7 × 25 m (55 × 82 ft) | At least 50 ft of frontage, 25 ft front yards, 5 ft side yards: [Midvale](https://midvale.municipal.codes/Code/Table17-7-3.4), [Alameda](https://www.alamedaca.gov/Departments/Planning-Building-and-Transportation/Permit-Center/FormsHandoutsVer2/Lot-Summary-Table), [ecode360](https://ecode360.com/37666213) |
| Stores | Two-part commercial blocks, 2–3 storeys, 25 ft (7.6 m) bays, built to the sidewalk | Longstreth's two-part block: [NPS Preservation Brief 11](https://www.nps.gov/orgs/1739/upload/preservation-brief-11-storefronts.pdf), [Indiana Landmarks](https://www.indianalandmarks.org/wp-content/uploads/2023/11/PHP-2023-Anatomy-of-a-Main-Street-Building.pdf), [Washington DAHP](https://dahp.wa.gov/sites/default/files/Anatomy_of_MainStreet.pdf) |
| Gas canopy | About 4.5 m (15 ft) clear | At least 14 ft, at most 18 ft: [Lakeville code](https://www.zoneomics.com/code/lakeville-MN/chapter_37) |
| Trailers | Single-wides, 4.3 × 16 m (14 × 52 ft) | 12–18 ft wide, 40–80 ft long: [MHVillage](https://resources.mhvillage.com/buyers/explore/mobile-home-sizes-guide) |
| Stop signs | 30 in (0.76 m) octagons, 7 ft (2.1 m) to the bottom | [MUTCD chapter 2B](https://mutcd-dr.fhwa.dot.gov/pdfs/11th_Edition/Chapter2b.pdf) |
| Houses | Ranch, Cape Cod, craftsman bungalow, front-gabled vernacular | American Foursquare and its neighbours: [Long Beach design guidelines](https://longbeach.gov/globalassets/lbcd/media-library/documents/planning/historic-preservation/district-maps/guidelines/chapter-4-2_american-foursquare) |

## What's on each block

- **Houses** (`town/homes.rs`). The four types above, each with a walk to the door, foundation shrubs and a curbside
  mailbox. All but the ranch have a driveway down one side to a detached garage. Walls are dressed panel by panel
  (casings, sills, muntins, shutters, corner boards), so a condemned wall's trim falls with it. Roofs are gables with
  overhanging eaves, fascia, gutters, a ridge cap, chimneys and dormers.
- **Downtown** (`town/downtown.rs`). Storefronts have a bulkhead, display windows, a transom, a sign band and an
  awning. The upper floors have regular windows and a cornice on a parapet. Each block is in one of four period styles
  (Italianate, commercial brick, Art Deco, a 1950s slipcover front), with fire escapes, ghost signs on corner walls, a
  service alley with dumpsters, and a municipal lot behind.
- **Town square** (`town/civic.rs`). A Classical Revival town hall: two storeys of brick on a stone base, a
  four-column portico and pediment, and a clock cupola. The square has a fountain, cross paths, a bandstand, benches,
  shade trees and the pigeon statue.
- **Fire station and post office.** Three apparatus bays and a hose-drying tower, and a New Deal brick post office on
  a raised base, with steps, lamps, a cupola and collection boxes.
- **Park.** A pond, a picnic shelter, a playground (swings, slide, see-saw) and the condemned water tower.
- **Gas station and strip mall.** Pumps under the canopy, the store behind with its own parking, propane and tires.
- **Motel.** A single-storey row of rooms behind a parking court, with a walkway canopy, an air-conditioner under every
  window, a pool and a neon pylon on the street.
- **Office tower.** Paved forecourt, planters, a flagpole and its own lot.
- **Building site.** A steel frame on a 6 m column grid, a tower crane, a chain-link fence with a gate, a site office,
  a dumpster, a porta-john and a generator.
- **Streets** (`town/streets.rs`). Curbs, crosswalks with stop lines, stop signs, a traffic signal on a mast arm where
  Main Street meets the middle street, street-name signs, hydrants, street lights, and parked cars (angle parking on
  Main Street, parallel parking on the side streets, kept clear of driveways).

## What changed besides the buildings

- **More walkers where it's busy.** 44 walkers (was 34), shared out by how busy each block's sidewalks are: downtown and
  the square count three times a house block, the gas station, the tower and the park twice.
- **Haze to fit the bigger town.** Fog now runs from 60 m to 480 m (was 50 to 190 m), and the fields around town reach
  520 m out, so the far side of town shows from any corner and the edge of the world never does.
- **Lawns no longer shine.** The grass scan's roughness map averages 0.26 (dirt 0.54), glossy enough for lawns and
  fields to mirror the sky. Both are scaled to average about 0.86.
- **Culling.** The renderer used to draw every piece of scenery in all three passes (camera, shadow map, ground
  reflection). It now keeps scenery and per-frame items in 48 m squares and draws only the squares each pass can see
  (`Frustum` in `bt_engine/src/render.rs`).

## Measured

On this 4-core cloud machine with no GPU (Mesa llvmpipe), seed 7.

| | Old town (commit 84f7e5f) | New town |
| --- | --- | --- |
| Area | 157 × 157 m | 274 × 282 m |
| Town description built | 3.0 ms | 3.0 ms |
| Scenery pieces / props / houses / doors / stash spots | 1,740 / 328 / 24 / 31 / 75 | 12,306 / 502 / 30 / 39 / 130 |
| World built (physics bodies, walking grid) | 23 ms | 37 ms |
| Simulation per frame, median / p99 / worst (40 s bot run) | 0.26 / 0.47 / 0.79 ms | 0.24 / 0.63 / 1.17 ms |
| Render plus readback per screenshot (software GPU) | 358 ms (16 shots) | 595 ms (13 shots) |
| What a bot-run frame drew | | 247 draw calls, 1.92 M triangles (1.38 M of them scenery) |
| Bot anomalies (stuck, through the floor, not-a-number) | 0 | 0 |

Culling, measured on the town tour (`--town`: the same 14 views with culling off, then on):

| | Without culling | With culling |
| --- | --- | --- |
| Scenery drawn: camera / shadow map / reflection | 100% / 97% / 97% | 8–99% / 9–37% / 4–97% of 12,472 pieces, by view |
| Triangles a frame, all passes, mean of the 14 views | 4.30 M | 1.70 M |
| ... on Main Street / in the park / outside town / from the air | 4.79 / 4.83 / 4.02 / 3.40 M | 2.20 / 1.18 / 0.10 / 2.48 M |
| Draw calls a frame | 86–92 | 23–284 |
| Tour time on the software GPU | 8.43 s | 7.28 s (14% less) |
| Pixels changed | | none in 13 views; 0.06% of the aerial view (road markings 300 m away z-fight in a different order) |

On the software GPU the time doesn't follow the triangle count closely, because each frame there has a fixed cost of
about 200 ms for shadows, post effects and readback. The triangle and draw-call counts are the figures that carry
over to a real GPU.

## Not verified, and next

- Not measured on a real GPU or phone. A Low-preset run on a mid-range phone is the check that matters.
- Road markings shimmer when seen from 300 m or more (the aerial view only). A reversed-Z depth buffer would fix it.
- The office tower is still a plain box, and the people and cars are the old models (R2).
- Atmospheric scattering, so high views get clearer air instead of the flat haze, is next on the list.
