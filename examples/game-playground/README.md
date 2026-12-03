# Cinch Hotswapping Video Game Playground

A live-hotpatchable OpenGL neon arcade arena built with **`cinch/opengl`**
([`packages/opengl`](../../packages/opengl)), **`Effect.Evolution`**, and
**`cinch hotpatch`**.

## What it demonstrates

| Stage | Revision | Live Transition | Visual & Gameplay Change |
| --- | --- | --- | --- |
| 1 | `revisions/rev1/Game.cinch` | Initial boot (`state_repr = 1`) | Midnight blue arena, emerald-teal delta ship, steady thrusters |
| 2 | `revisions/rev2/Game.cinch` | **Same-schema hot-swap** (`repr 1 -> 1`) | Cyberpunk violet arena, electric cyan ship, 2x hyperdrive speed + long thruster trail — live `(x, y, score)` preserved with zero restart |
| 3 | `revisions/rev3/Game.cinch` | **Checked linear schema migration** (`GameStateV1 %1 -> GameStateV2`, `repr 1 -> 2`) | Solar ember arena, gold overdrive ship + **hexagonal energy shield ring** + dash & combo multiplier (`migrate-game` initializes `shield=10, combo=3` while preserving `(x, y, score)`) |
| 4 | Rollback (`evo-rollback`) | **Authorized reverse transition** (`GameStateV2 %1 -> GameStateV1`, `repr 2 -> 1`) | Folds `combo * 25` bonus points into `score` and cleanly restores Revision 2 mid-flight |

## Run the automated headless OpenGL demo

Runs against Mesa EGL offscreen rendering (no display server required), captures
4 real `.ppm` screenshots under `frames/`, and verifies distinct framebuffer
hashes and preserved state across every live transition:

```bash
./examples/game-playground/run_demo.sh
```

## Play interactively with live `cinch hotpatch watch`

Terminal 1 — watch and live-bundle your edits:

```bash
cp examples/game-playground/revisions/rev1/Game.cinch examples/game-playground/Game.cinch
cinch hotpatch watch examples/game-playground/Game.cinch \
  --out-dir examples/game-playground/build/live --state-repr 1 --strategy drain
```

Terminal 2 — launch the interactive SDL2 + OpenGL arena:

```bash
cd examples/game-playground
clang -O2 -c native/game_gl_host.c -o build/game_gl_host.o
CINCH_GAME_INTERACTIVE=1 cinch run --native-object build/game_gl_host.o ./Host.cinch
```

Controls: **WASD / Arrow keys** to fly, **Space** to dash (in Rev 3), **R** to
trigger a live runtime rollback, **Esc** to quit. Edit `Game.cinch` (or copy
`revisions/rev2/Game.cinch` / `revisions/rev3/Game.cinch` over it) and watch the
running game hot-swap live on the next frame!
