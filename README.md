# Gladecraft (`terraform-exact`)

A cozy Tiny Glade-inspired 3D diorama builder and terraforming game built on the [Exact (`expo/exact`)](https://github.com/expo/exact) Rust + WebGPU game engine.

## Features

- **Hold-to-Grow Building & Terraforming**:
  - **Build (`1`)**: Hold on land to raise cottages, manors, or round watchtowers upward in real time; drag horizontally to stretch footprints; hold on an existing building to grow it taller. Pick between **Plaster**, **Stone**, **Brick**, and **Moss** walls plus **Clay**, **Slate**, **Sage**, and **Honey** scalloped shingle roofs.
  - **Wall (`2`)** and **Fence (`3`)**: Hold and drag across hills and valleys to drape crenellated medieval stone walls or weathered oak rail fences; hold stationary to grow wall height.
  - **Path (`4`)**: Paint organic mossy cobblestone paths that clear meadow grass and trigger structural reformation.
  - **Raise (`5`)** and **Pond (`6`)**: Sculpt smooth rolling hills and plateaus or carve basins below water level that automatically fill with shimmering refracted pond water, caustics, shoreline foam, lily pads, and reeds.
  - **Trees (`7`)**: Tap for flowering garden shrubs; hold to grow gnarled oaks, golden birches, or slender cypresses; drag to plant groves.
  - **Erase (`8`)**: Remove buildings, walls, fences, paths, or trees and watch surrounding structures reform.
- **Contextual Auto-Reformation**:
  - **Connected Buildings**: Raising a taller building beside a shorter cottage automatically reforms the shorter cottage into a tucked lean-to roof and shifts the taller building's windows above the attached roofline.
  - **Walls & Fences × Paths**: Stone walls crossing cobblestone paths automatically carve vaulted stone archways with hanging lanterns; wooden fences open into flower-draped garden arbor gates.
  - **Corners & Foundations**: Wall junctions automatically form round crenellated bastion pillars; buildings on sloped or terraformed hills automatically extend deep stone plinth foundations so nothing floats; path-adjacent facades sprout arched oak doors and cobblestone thresholds.
- **Atmosphere & Graphics**:
  - **3D Volumetric Raymarched Clouds** (`render/shaders/sky_clouds.wgsl`) backed by a deterministic 48³ 3D Perlin-Worley noise volume with Beer-Powder multi-scattering, Henyey-Greenstein silver lining, and Morning / Golden Hour / Sunset / Twilight presets (`T`).
  - **104,976 Thin Curved Wind-Blown Grass Blades** (`render/shaders/grass_forward.wgsl`) drawn in one instanced GPU pass, riding the live heightmap, parting cleanly under buildings, walls, paths, and ponds, swaying in multi-octave wind gusts, and receiving cascaded sun and cloud shadows.
  - **Procedural Storybook PBR Textures** (`tools/generate-textures.mjs`): Seamless 512×512 albedo, normal, and metallic-roughness texture sets for fieldstone, mossy stone, limewash plaster, rose brick, scalloped shingles, oak timber, cobblestones, tree bark, meadow turf, and leaf clusters.

## Commands

```sh
# Check pinned Exact commit, Rust determinism lints, and Contract build
bun run check

# Run hostless Rust simulation, save/restore determinism, and model validation tests
bun exact.mjs test-rust

# Run the WebGPU Contract test suite in headless Chromium
bun exact.mjs test web

# Start the live WebGPU dev server
bun exact.mjs web

# Build and launch natively on macOS or iOS Simulator
bun exact.mjs mac --run
bun exact.mjs ios --run

# Regenerate procedural PBR textures into art/textures/ and art/data/
bun run textures
```

## Controls

- **Left-click / Touch & Hold**: Sculpt land, grow buildings/trees, or drag walls, fences, and paths
- **Right-drag / Middle-drag / `Q` & `E` / Two-finger drag**: Orbit camera
- **`WASD` / Arrow keys**: Pan across the glade
- **Scroll wheel / `+` & `-` / Two-finger pinch**: Zoom
- **`1`–`8`**: Switch tools · **`T`**: Cycle Time of Day · **`Z`**: Undo
