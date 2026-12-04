# Asset and copyright notes

The GPL-3.0-only project license covers original project work. It does not
grant rights to third-party models, photographs, or reference datasets.

## Original player models included

`assets/models/hotdog-player.glb`, `src/player_model.rs`, and
`tools/build_hotdog_player.py` are original procedural hotdog models with
modeled sausage casing, split buns, mustard, eyes, limbs, and walk animation.
The original food maps under `assets/materials/food` are 2048 x 2048 PBR
textures. These files are included under GPL-3.0-only, copyright 2026 David
Nunes-Childs. No Renderpeople geometry or photographs are used by them.

## Bundled legacy scanned humans

The supplied legacy model files are included at the project owner's request.
The legacy breakfast cinematic uses Renderpeople Carla/Nathan-derived data
in `maya.glb`, `giant.glb`, and `giant_expressive.glb`. These are not original
hotdog models and are not GPL-licensed. Renderpeople GmbH retains its rights.
Their [terms](https://renderpeople.com/general-terms-and-conditions/),
especially sections 4.2(b) and 4.3(b), restrict redistribution of original
and modified model data. Adding attribution does not replace permission.
Public distribution of those files requires appropriate written consent.
Their inclusion here does not expand the rights granted by Renderpeople,
remove those restrictions, or place the models under GPL. Recipients must
check the original terms and obtain any permissions their use requires.
See `assets/CHARACTER_CREDITS.md` for provenance and local rebuild instructions.

The FPS game and five-player demo run without those optional human assets.
The model texture `assets/reconstructed/face.png` and likeness textures
embedded in the supplied GLBs retain their owners' rights and are outside
the project license. The original source photograph and reconstruction
intermediates are not included.

## Reference topology

The optional MediaPipe canonical face reference is Google-origin material
under Apache License 2.0; its existing notice is retained at
`assets/reference/MEDIAPIPE_LICENSE.txt`. It is not used by the hotdog models.

Rust and JavaScript dependencies retain their own licenses. GPL-3.0-only
applies to this project's original work, not to ownership of dependencies.
