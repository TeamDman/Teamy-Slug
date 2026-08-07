# Teamy-Slug

Teamy-Slug is a public Rust demonstration of Slug-style analytic font
rendering. It drives one deterministic outline/data contract through an
independent CPU oracle, an ash/Vulkan compute backend, and a Direct3D 12
compute backend. `fontdue` remains an independent diagnostic raster reference.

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
```

The `render` command reports a deterministic FNV-1a frame hash and selected
device. `compare` renders the same request through a selected backend and the
CPU all-curves oracle, then enforces the declared maximum and mean coverage
deltas. The default diagnostic contract is a mean delta of at most `0.01`;
GPU correctness tests additionally require no more than one percent of pixels
to differ by more than one 8-bit coverage step. Maximum delta remains in the
report because isolated curve-edge pixels can be more sensitive to GPU
floating-point behavior.

```powershell
cargo run --features vulkan -- render --backend vulkan --character g
cargo run --features vulkan -- compare --backend vulkan --character g
cargo run --features directx -- render --backend directx --character g
cargo run --features directx -- compare --backend directx --character g
```

The current contract tests cover representative glyphs, fallback behavior,
malformed packed data, banded-vs-all-curves parity, and a machine-readable `g`
regression. The fontdue comparison test rasterizes the same embedded bytes and
checks the aligned Slug coverage grid against its alpha output. Backend tests
compare representative `g`, `/`, `b`, `r`, and `6` frames against the CPU
oracle. Host-installed fonts will not be the correctness baseline.

The Vulkan feature compiles `shaders/gpu_slug.wgsl` to SPIR-V with Naga during
the build. The DirectX feature compiles `shaders/directx_slug.hlsl` with the
Windows SDK `fxc.exe`; set `TEAMY_FXC_PATH` when `fxc.exe` is not discoverable.
Both backends are headless and use the embedded Caskaydia Cove Nerd Font Mono
fixture.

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
