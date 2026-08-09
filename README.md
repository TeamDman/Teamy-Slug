# Teamy-Slug

https://github.com/user-attachments/assets/d01dc907-b012-4983-8791-0fda7e196815

Teamy-Slug is a public Rust demonstration of Slug-style analytic font
rendering. It drives one deterministic outline/data contract through an
independent CPU oracle, an ash/Vulkan compute backend, and a Direct3D 12
compute backend. `fontdue` remains an independent raster oracle for the
headless GPU self-test.

The project is being developed from evidence in:

- [Slug](https://github.com/EricLengyel/Slug), the reference shader
  implementation;
- [Teamy-Studio](https://github.com/TeamDman/Teamy-Studio), which contains the
  original D3D12 renderer, snapshot harness, and font-verification history;
- [teamy-terminal](https://github.com/TeamDman/teamy-terminal), which contains
  the newer renderer-neutral geometry, directional-band, CPU-oracle, and
  ash/Vulkan extraction.

The durable implementation contract is in [plan.md](plan.md). The
renderer-neutral outline, directional-band, packing, CPU coverage, offscreen
Vulkan, and offscreen Direct3D 12 paths are implemented. Graphics tests are
availability-aware and skip with diagnostics when a host lacks the requested
runtime/device.

## Commands

```powershell
cargo run -- status
cargo run -- --output-format json status
cargo run -- render --backend cpu --character g
cargo run -- compare --backend cpu --character g
cargo run --features demo -- self-test
```

On Windows, the interactive demo opens two titled windows—one for ash/Vulkan
and one for Direct3D 12—with the same camera and wall scene:

```powershell
cargo run --features demo -- demo
```

For an automated pixel capture, add `--capture-dir`. The demo reads back the
actual GPU wall image from each backend, writes `vulkan-000.png`,
`directx-000.png`, an amplified `diff-000.png`, a `side-by-side-000.png`, and
`comparison-000.json`, then continues running normally. Use the global stop
timer for a bounded run:

```powershell
cargo run --features demo -- --stop-after-duration 5s demo `
  --capture-dir artifacts/demo-capture --capture-frames 1
```

The comparison report measures the two synchronized GPU images after converting
both B8G8R8A8 readbacks to canonical RGBA8. This capture path is deliberately
separate from desktop screenshots, so it works even when a window is occluded
or unfocused.

Each window retains the packed Slug curve, band, and glyph metadata on its
named GPU backend. A GPU compute pass ray-intersects the perspective wall and
evaluates analytic Slug coverage at native swapchain pixels; the result is
copied to the swapchain without CPU readback, bitmap stretching, or GDI
presentation. Hold the right mouse button and drag to look around; use `WASD`
to move, `Space`/`Ctrl` to move vertically, and `Esc` to exit. The window title
reports the measured two-window GPU frame rate and frame time. The demo
requires a Vulkan loader/device and the Direct3D 12/FXC prerequisites described
below; it intentionally fails with a backend-specific diagnostic if either
side is unavailable.

The `render` command reports a deterministic FNV-1a frame hash and selected
device. `compare` renders the same request through a selected backend and the
CPU all-curves oracle, then enforces the declared maximum and mean coverage
deltas. `self-test` is the stronger production-path check: it dispatches the
real Vulkan or D3D12 compute shader, reads back the GPU image, and compares it
directly with a separately rasterized fontdue frame. Both integration tests and
the command use the same curved, diagonal, and `L`/`G` straight-edge fixtures.
Select one backend with `--backend vulkan` or `--backend directx`; the default
runs both. The fontdue tolerance is mean delta `<= 0.06` and at most `10%` of
pixels differing by more than `0.20` coverage.

```powershell
cargo run --features vulkan -- render --backend vulkan --character g
cargo run --features vulkan -- compare --backend vulkan --character g
cargo run --features directx -- render --backend directx --character g
cargo run --features directx -- compare --backend directx --character g
cargo run --features demo -- self-test --backend vulkan
cargo run --features demo -- self-test --backend directx
```

The current contract tests cover representative glyphs, fallback behavior,
malformed packed data, banded-vs-all-curves parity, and a machine-readable `g`
regression. The fontdue comparison test rasterizes the same embedded bytes and
checks the aligned Slug coverage grid against its alpha output. Backend tests
and `self-test` compare real GPU readbacks for `g`, `/`, `b`, `r`, `6`, `L`, and
`G` against both the CPU contract and fontdue. Host-installed fonts will not be
the correctness baseline.

The Vulkan feature compiles `shaders/gpu_slug.wgsl` to SPIR-V with Naga during
the build. The DirectX feature compiles `shaders/directx_slug.hlsl` with the
Windows SDK `fxc.exe`; set `TEAMY_FXC_PATH` when `fxc.exe` is not discoverable.
Both backends are headless and use the embedded Caskaydia Cove Nerd Font Mono
fixture for the command and correctness paths. The `demo` feature adds winit
and native Windows presentation around those same backend-generated glyph
pixels; the scene camera and wall projection are deliberately common to both
windows so their Slug output can be viewed from matching angles.

## License and bundled sources

Teamy-Slug source is licensed under the Mozilla Public License 2.0; see
[LICENSE](LICENSE). Bundled or adapted third-party material will retain its
own required notices. The initial font fixture is the Caskaydia Cove Nerd Font
Mono regular face under the SIL Open Font License 1.1. See
[resources/PROVENANCE.md](resources/PROVENANCE.md) for hashes, source URLs, and
third-party notices.

## Quality gate

```powershell
./check-all.ps1
```

The quality gate runs formatting, clippy, a build, and tests. Vulkan and
DirectX tests are opt-in or availability-aware because graphics runtimes are
host-specific.
