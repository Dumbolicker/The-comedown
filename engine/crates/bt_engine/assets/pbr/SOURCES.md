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
| bark | [Bark012](https://ambientcg.com/view?id=Bark012) | no | 1.1 m (around a trunk, in whole repeats) | `6e26e4c24fe53cf564909b371afbfc84041d9077f39bf8eb4ae16951df1c4763` |
| corrugated | [CorrugatedSteel005](https://ambientcg.com/view?id=CorrugatedSteel005) | yes | 1.4 m | `4198faced790c75c551750d323ef384ea1ab353463b2067f44f8e5f5ff2d1a09` |
| dirt | [Ground110](https://ambientcg.com/view?id=Ground110) | no | 2.5 m | `5c4ba182af130afbf297bc167205c2640f3ea9e0df921fbe0c423ac68004f356` |
| pavers | [PavingStones136](https://ambientcg.com/view?id=PavingStones136) | yes | 2.4 m | `a0934b008683333265e061319aa1ceb018b3a721969147606415033b27a13ae3` |
| trim | [PaintedWood009C](https://ambientcg.com/view?id=PaintedWood009C) | yes | 1.6 m | `8cf82da3036a33a681dceb8c25a7e3f203d08d687f719969f7c060d3f09f0997` |
| fabric | [Fabric030](https://ambientcg.com/view?id=Fabric030) | yes | 0.8 m | `82d4d00ccf901cf4707c5489005945ab8574933fc60437e26c6737f0436699e0` |

## Leaf cards

The tree crowns are cards cut from ambientCG's photo-scanned leaf sets (also CC0 1.0, downloaded on 2026-12-28 as the
1K JPG packages). `engine/tools/bake_foliage.py` finds each whole leaf in a set's opacity map, then lays copies along
drawn twigs into a 512 px card. The card's albedo is premultiplied and its colour is spread into the clear area, so
mipmaps don't fringe. Its `_nrh.jpg` keeps the leaves' normals in red and green and puts the opacity in blue. The
engine keeps each card's coverage the same at every mip level, so distant crowns don't thin out.

| Engine card | ambientCG set | What it holds | Package SHA-256 |
| --- | --- | --- | --- |
| leaves_broad | [LeafSet024](https://ambientcg.com/view?id=LeafSet024) | a twig of broad leaves (linden, street trees, bushes) | `5038f0dfb53647b2eed16adb9043f530f82a4fde3321f91ae59df74ba2f7ace1` |
| leaves_maple | [LeafSet010](https://ambientcg.com/view?id=LeafSet010) | a twig of lobed leaves (maple) | `b72dbfeac10c42cbe17d34b4d744c19acdc818c064159ee9258e7e77648f3792` |
| leaves_oak | [LeafSet016](https://ambientcg.com/view?id=LeafSet016) | a twig of oak leaves | `c624926d28eeabc266ee942a1a0dc4aa559b10d575f3a37ecaa71915cde02220` |
| needles | [LeafSet019](https://ambientcg.com/view?id=LeafSet019) | needle sprigs on a branchlet (spruce) | `3654e5cd156ee99192ca0d006f08bdb6d1470f6a9686be2dfad625b37a135d55` |

Only the JPG maps in each package were read; the packages' other files (Blender, USD and Godot material files) were
not opened.
