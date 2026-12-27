# Surface textures (PBR)

Every set comes from [ambientCG](https://ambientcg.com) and is released under **CC0 1.0** (public domain, no
attribution required; https://docs.ambientcg.com/license/). Downloaded on 2026-12-27 as the 1K JPG packages, then
baked by the build helper (`engine/tools/bake_pbr.py`) into two 512 px files per material:

- `<name>_albedo.jpg`: the colour map times half its ambient-occlusion map. Paintable surfaces are stored grey,
  because the game paints them (house colours, car colours).
- `<name>_nrh.jpg`: red and green are the OpenGL-style normal map's x and y, blue is the roughness map.

The engine divides each albedo by its average, so a texture adds its detail and variation while the colour the game
gives a surface stays the base colour.

| Engine material | ambientCG set | Paintable | One repeat covers | Package SHA-256 |
| --- | --- | --- | --- | --- |
| brick | [Bricks101](https://ambientcg.com/view?id=Bricks101) | no | 1.65 m (24 courses of 68 mm) | `0de30f3f5e78086a6b475c38b138ae116945eb61144b51aea1e892deb9233199` |
| siding | [WoodSiding009](https://ambientcg.com/view?id=WoodSiding009) | yes | 1.2 m (8 boards of 15 cm) | `58512fc4df9b7ff0d9adb49bb562e8e7f65b510de6231afadf124505b6274de4` |
| asphalt | [Asphalt031](https://ambientcg.com/view?id=Asphalt031) | yes | 3 m | `f98114b8fb083fc65925c3b4568b131e37c9a23357d432a16e59676dbc69f964` |
| grass | [Grass004](https://ambientcg.com/view?id=Grass004) | no | 2 m | `4b63495f459db8481f4d5144e4e9069345c81cf898cc71f2216f5dd3bb344469` |
| shingles | [WoodSiding013](https://ambientcg.com/view?id=WoodSiding013) | yes | 1 m (8 rows) | `f6389c9630f90c48ba3831369def19c5cacaa75c036ec5a6d7621eb23af8075a` |
| planks | [Planks037A](https://ambientcg.com/view?id=Planks037A) | no | 1.9 m (16 planks of 12 cm) | `df255df16475bad251f194eb173017c46d5354d572348d435808717c478cf144` |
| tile | [Tiles139](https://ambientcg.com/view?id=Tiles139) | yes | 1.8 m (6 tiles of 30 cm) | `0ac4f6e094874948027a1477ad4b9e4986d48ccede608ae59874672ab46265db` |
| metal | [PaintedMetal004](https://ambientcg.com/view?id=PaintedMetal004) | yes | 2 m | `02c243e8e8441f0ee24e68645f5d8c9bd6d8ee0a3b9bfa3d952840902653f978` |
| leaves | [ScatteredLeaves008](https://ambientcg.com/view?id=ScatteredLeaves008) | no | 1.2 m | `296076fbe07e658b8762c79859b9f56f54ca2693acc5448ead8ae40055f62e64` |
| concrete | [Concrete034](https://ambientcg.com/view?id=Concrete034) | yes | 3 m | `5839d284d94ffb8d2a56df742ec522b13dd311c52dbd42b8fd33f0409ceedb81` |
| plaster | [Plaster001](https://ambientcg.com/view?id=Plaster001) | yes | 2.5 m | `944b4831016e42ace4a89422e4e7190912ca2f7fed6f561354c48ec7bb54d3a4` |
