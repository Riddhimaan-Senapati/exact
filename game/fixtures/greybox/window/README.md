# Host Grey Box in a Windows game

This example owns the Win32 window, Vulkan device, frame targets and clock.
Contract draws the beacon count and pause button over the game. You need
neither a store SDK nor a console SDK.

Use x64 Windows with a Vulkan driver, Rust 1.100.1, Visual Studio C++ build
tools and SPIRV-Tools 2025.1 (`spirv-val.exe` on PATH). Start in a checkout
named `exact` with room for a sibling folder named `beacon-window`. In a
fresh PowerShell session, copy the example out so only the application
depends on both the game and the Windows host.

```powershell
Copy-Item -Recurse game/fixtures/greybox/window ../beacon-window
Copy-Item ../beacon-window/Cargo.toml.in ../beacon-window/Cargo.toml
cargo run --locked -p contract --bin contract -- build ../beacon-window/app.contract --target windows -o ../beacon-window/hud.plan
cargo run --locked --manifest-path game/Cargo.toml -p exact-game-greybox --example bake_shaders -- --contract vulkan ../beacon-window/greybox.shaders --meta ../beacon-window/manifest
cargo run --locked --manifest-path game/Cargo.toml -p exact-game-greybox --example bake_shaders -- --verify vulkan ../beacon-window/greybox.shaders
Set-Location ../beacon-window
$env:EXACT_VULKAN_MANIFEST_SHA256 = (ConvertFrom-StringData (Get-Content -Raw manifest)).manifest_sha256
$env:RUSTFLAGS = "--cfg exact_baked_shaders"
cargo +1.100.1 test
cargo +1.100.1 run --locked --release
```

Stop at any failed command. Bake again when changing the world or its
shaders. Rebuild the plan after editing the Contract file.

1. Hold W to approach the blue sphere. Press E near it. Look for
   **1 beacon lit**.
2. Click **Pause**. Watch the callback count in the title bar advance
   while the player stays still. The outer loop in [main.rs](src/main.rs)
   is where a platform adapter can pump callbacks and handle Resume.
3. Press F2 to detach. Resize the window and press F2 again.
   The panel should still say **1 beacon lit** and **Resume**.
4. Resume, hold D, press F2, release D while detached and press F2 again.
   The player should coast to a stop. Press D again to move.

[Game](src/game.rs) keeps the world alive and releases held inputs on
`Hide`. The device retires the old surface before the host attaches a new
one. A paused redraw starts and stops the game clock without taking a
tick. [Hud](src/hud.rs) selects one of two routes from the world's
one-beacon record. The host reads the pause state from the Contract title
and copies the opaque panel into the color target before presentation.

This small host handles surface replacement on the same device. It exits
on device failure. A console port must supply its own device and shader
package. See [the platform shader test](../tests/platform_shaders.rs).
