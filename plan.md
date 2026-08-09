# Teamy-Slug Implementation Plan

**Plan status:** Complete
**Primary implementation root:** `G:\Programming\Repos\Teamy-Slug`
**Last updated:** 2026-08-08
**Intent audit:** Passed 2026-08-07 against the original request, the follow-up interactive-demo request, the repaint/initial-frame/glyph-fidelity feedback, and the requested repository/skill sources.

## How to update this plan

- `[ ]` Not started
- `[~]` In progress
- `[x]` Complete
- `[!]` Blocked

Put a work item's status in its heading. Update its heading and completion
notes together. A phase is complete only when every work item in it is `[x]`.
Record decisions, commit IDs, validation results, and follow-ups below the task
they affect; do not append a detached chronological work log.

## Authoritative user guidance ledger

| ID | Active guidance | Required plan consequence | Superseded by |
| --- | --- | --- | --- |
| U1 | Familiarize the implementation with slug font rendering in Teamy-Terminal and Teamy-Studio. | Preserve a source/evidence map and use both repositories as design references before implementation. | — |
| U2 | Create the project at `G:\Programming\Repos\Teamy-Slug`. | This directory is the implementation root and must become an independently buildable repository. | — |
| U3 | Demonstrate slug font rendering using ash/Vulkan and DirectX. | Implement two real graphics backends behind one renderer-neutral contract; the first DirectX target is provisionally D3D12. | — |
| U4 | Add correctness tests that compare against fontdue. | Keep fontdue as an independent CPU reference and define explicit image/coverage tolerances, fixtures, and reproducible diagnostics. | — |
| U5 | History for this work should be recoverable from Teamy-Studio. | Preserve provenance links to the Slug reference, Studio notes/commits, and the extracted Terminal contract; do not silently rewrite the historical algorithm. | — |
| U6 | The repository is public. | Avoid machine-local font discovery as the correctness baseline; document build/runtime prerequisites and keep source assets redistributable. | — |
| U7 | The project is MPL-2.0. | Set package/repository metadata and license notices to MPL-2.0 while retaining required third-party notices for Slug and the embedded font. | — |
| U8 | Check `skills\.github\skills\resumable-implementation-plans\SKILL.md`. | Maintain this living plan, its evidence ledger, and the three-pass intent audit. | — |
| U9 | Check out `G:\Programming\Repos\teamy-rust-cli`. | Use its initializer/quality-gate conventions for the new CLI, then remove template-only identity and command surfaces before feature work. | — |
| U10 | Add a `demo` subcommand that opens both DirectX and Vulkan views. | Add an interactive Windows demo entrypoint that initializes both tested GPU Slug backends and opens one view per backend. | — |
| U11 | Show a simple 3D wall with Slug-rendered text and allow camera movement with right mouse and WASD. | Add a shared camera, perspective wall compositor, backend-generated `SLUG` texture, right-button look, WASD movement, and documented extra movement keys. | — |
| U12 | Keep both demo windows repainting while unfocused and show the first frame immediately. | Present both views from the demo timer instead of relying only on focus-sensitive redraw requests. | — |
| U13 | Remove the visible glyph striations in the demo. | Stabilize degenerate-quadratic root solving in the CPU oracle and both GPU shaders, with demo-sized `L`/`G` backend fixtures. | — |
| U14 | Add an FPS counter and fix the lag in the interactive demo. | Add a visible FPS/total-frame-time HUD, cache static wall scenes, reuse frame/presentation buffers, and avoid per-pixel camera-basis recomputation. | — |
| U15 | Preserve shader-quality glyph rendering instead of a pixelated wall texture. | Render the Slug glyph source at 2× demo resolution and use bilinear coverage sampling for the perspective wall. | — |
| U16 | The demo must use proper GPU rendering and must not be a slow CPU raster/GDI compositor. | Present both windows through native GPU swapchains; retain Slug curve/band buffers on the GPU and evaluate analytic coverage in a swapchain-resolution compute pass. | Supersedes U14/U15’s CPU wall compositor and texture-sampling implementation. |
| U17 | The faster demo must be verified by a real GPU-vs-fontdue harness, using the self-test history from Teamy-Studio. | Share fixed fixtures and tolerances between cargo integration tests and a runtime `self-test`; render with the actual offscreen Vulkan/D3D12 compute paths and compare readbacks directly to fontdue. | — |

## Guidance traceability

| Guidance | Plan coverage | Evidence when complete |
| --- | --- | --- |
| U1 | Established foundation; source references; Phase 1 | Source map, provenance notes, and completed contract/backend phases |
| U2 | Metadata and Phase 1 | Fresh independently buildable repository at the requested path |
| U3 | Scope; decision gates; Phases 3–4; acceptance matrix | Vulkan and Direct3D 12 smoke/correctness evidence |
| U4 | Decision gates; Phase 5; completion criteria | Independent fontdue comparisons, explicit metrics, and representative fixtures |
| U5 | Established foundation; provenance notes; Phase 2 | Studio notes/commit references and Terminal extraction boundary |
| U6 | Scope; font/asset policy; Phase 6 | Embedded redistributable font, prerequisites, and host-aware backend policy |
| U7 | Confirmed constraints; Phase 1 and Phase 6 | MPL-2.0 metadata/license plus Slug/OFL notices |
| U8 | This plan and intent audit evidence | This file |
| U9 | Phase 1 and repository workflow | Scaffold command and cleanup validation |
| U10 | Phase 7; acceptance matrix; README | `demo --help`, feature build, and bounded runtime smoke passed |
| U11 | Phase 7; demo controls; completion criteria | Camera unit tests and documented controls passed |
| U12 | Phase 8; acceptance matrix | Timer-driven redraw/presentation for both windows; bounded demo startup passed |
| U13 | Phase 8; backend correctness and contract fixtures | Vulkan and DirectX `L`/`G` demo-sized comparisons passed; the affected contract golden was refreshed |
| U14 | Phase 9; acceptance matrix | HUD code, cached scene/frame buffers, basis optimization, full tests, and bounded startup passed |
| U15 | Phase 9; interactive texture path | 320×384/352px Slug source glyphs and bilinear wall sampling are active in both backend windows |
| U16 | Phase 10; GPU presentation path | Both demo panes use native Vulkan/D3D12 swapchains, GPU-resident Slug buffers, GPU ray/wall composition, and no GDI/readback path |
| U17 | Phase 11; shared GPU/fontdue verification | `self-test` and backend integration tests use the same seven fixtures, true GPU readbacks, direct fontdue comparison, adapter diagnostics, and explicit tolerances |

## Intent audit evidence

- **Pass 1 — extraction:** Reread the original request and follow-up feedback; retained U1–U9 and the distinct interactive requirements as U10–U15.
- **Pass 2 — traceability:** Mapped U10–U15 to the Windows demo feature, CLI wiring, shared camera/compositor, timer-driven presentation, stable root math, FPS HUD, retained scene buffers, high-resolution texture generation, bilinear sampling, backend fixtures, and README/quality checks. No active entry is left without a disposition.
- **Pass 3 — adversarial omission:** Checked that “open both,” “simple 3d view,” “wall with text being rendered with slug,” “right mouse,” “wasd and stuff,” unfocused repaint, first-frame visibility, clean glyph contours, visible performance telemetry, responsive movement, and non-nearest glyph sampling remain observable requirements rather than being reduced to headless output.
- **Pass 4 — performance/architecture correction:** Re-read Teamy-Terminal’s surface presenter, Teamy-Studio’s D3D12 swapchain renderer, Slug’s analytic shader ABI, and fontdue’s CPU-only oracle role. The CPU perspective compositor and GDI blit were removed from the demo; fontdue remains test-only.
- **Pass 5 — verification follow-up:** Re-read Teamy-Studio’s offscreen render-verification notes and renderer seam. Added a shared fixture runner for runtime self-test and cargo backend tests, with direct fontdue comparison of actual GPU readbacks; added a regression assertion for demo metadata offsets measured in quadratic-curve units.
- **Known source limitation:** The original request did not specify a DirectX generation, target graphics feature level, or exact font fixture; D3D12 and the embedded Caskaydia face remain grounded reversible assumptions. The follow-up closes the interactive-window and `demo` command gates, but does not require one combined window versus two windows; the implementation uses two titled backend windows sharing one camera because each backend can then be clearly identified.

## Purpose

Create a small public Rust demonstration that makes the Slug outline pipeline
inspectable and comparable across an ash/Vulkan backend and a DirectX backend.
The same font outline/band data and test fixtures should drive both backends,
while fontdue provides an independent CPU raster reference for correctness and
debugging.

## Scope

In scope:

- a renderer-neutral font-face, outline, quadratic-curve, directional-band, and
  coverage contract;
- deterministic font assets and provenance/licensing documents;
- an ash-based Vulkan renderer and a DirectX renderer selected by a common demo
  surface;
- headless/offscreen glyph rendering and machine-readable comparison summaries;
- correctness tests for the CPU oracle, packed GPU data, Vulkan output, DirectX
  output, and fontdue comparisons where the host backend is available;
- a CLI/demo workflow suitable for public users and contributors.
- a Windows-only interactive `demo` command that opens Vulkan and Direct3D 12
  backend views, projects a Slug-rendered text wall in 3D, and supports camera
  look/movement input.

Out of scope for the initial implementation unless a decision gate reopens it:

- terminal emulation, shaping, BiDi, fallback-font discovery, or a full desktop
  terminal product;
- copying Teamy-Studio’s unrelated window shell, scene system, or app-host code;
- treating system-installed fonts as the correctness baseline;
- claiming exact cross-GPU pixel identity without a fixed backend/configuration;
- publishing or pushing a remote repository from this workspace without an
  explicit publish request.

## Established foundation

### Verified source findings

- `G:\Programming\Repos\Slug` is Eric Lengyel’s reference shader repository,
  dual-licensed MIT/Apache-2.0, with a required credit notice in `NOTICE`. Its
  README documents the curve texture, band texture, sorted directional lists,
  straight-edge guidance, and hinting limitations.
- `G:\Programming\Repos\Teamy-Studio\docs\notes\slug-font-renderer.md`
  records the original Studio design: `fontdb` + `ttf-parser`, quadratic curve
  data, D3D12/HLSL analytic coverage, directional bands, Slug-style dilation,
  and known fidelity gaps.
- `G:\Programming\Repos\Teamy-Studio\docs\notes\font-verification.md`
  records the offscreen D3D12 verification harness. It explicitly demotes
  legacy fontdue visual-oracle tests to diagnostic-only coverage once the real
  shader-path fixture exists.
- Studio’s relevant history includes `fe7c1da` (`Add Slug banded curve
  selection`) and `9ca606f` (`windowing: add offscreen render verification
  harness`). These commits are provenance references, not a license to copy
  unrelated Studio code into this project.
- `G:\Programming\Repos\teamy-terminal\crates\teamy-terminal-font\src\slug.rs`
  is the newer renderer-neutral extraction. It parses `ttf-parser` outlines,
  approximates cubics with bounded quadratics, builds horizontal/vertical
  directional bands, packs a stable `u32` shader contract, and exposes both
  `coverage_all_curves` and `coverage_banded`.
- `G:\Programming\Repos\teamy-terminal\crates\teamy-terminal-font\tests\slug_contract.rs`
  proves banded-vs-all-curves parity, malformed-data rejection, fallback
  behavior, stable word layouts, and a checked-in `g` false-line regression.
- `G:\Programming\Repos\teamy-terminal\crates\teamy-terminal-renderer\src\gpu_slug.rs`
  and `shaders\gpu_slug.wgsl` show the current ash/Vulkan compute path. The
  retained Vulkan lifecycle is separated in `src\vulkan_offscreen.rs` and
  exposes a crate-internal recording seam so the renderer owns pipeline and
  descriptor state while the target owns barriers, fences, submission, and
  readback.
- The Terminal renderer uses `ash = 0.38`, no-window Vulkan 1.0 instance/device
  setup, `R8G8B8A8_UNORM`, a compute shader compiled from WGSL to SPIR-V by
  Naga, and deterministic RGBA readback.
- `G:\Programming\Repos\teamy-rust-cli` provides the CLI scaffold and
  `\.github\skills\initialize-from-teamy-rust-cli\SKILL.md` requires metadata,
  crate paths, docs, environment names, template markers, and quality-gate
  cleanup after copying.

### Confirmed decisions

- The destination is a fresh repository scaffolded at the requested path.
- The package/repository identity will be `teamy-slug` / `TeamDman/Teamy-Slug`.
- The source license is MPL-2.0; third-party Slug and font notices remain
  separately visible.
- The correctness baseline will be repo-controlled font bytes, not a fontdb
  query against the host machine.

### Reversible working assumptions

- The first DirectX backend will use Direct3D 12 because Studio’s current
  production path and its offscreen harness are D3D12-based. The common API
  must not make D3D12-specific concepts part of the renderer-neutral contract.
- The interactive demo will reuse the proven offscreen backend contract to
  create the wall texture once per backend, then use a small common perspective
  compositor and native Windows presentation for the two comparison windows.
  This keeps camera and scene behavior backend-neutral while ensuring both
  actual Slug GPU paths are initialized and exercised.
- The first interactive slice uses two windows rather than a single mixed
  swapchain window: one titled Vulkan and one titled Direct3D 12, with shared
  camera state and matching wall content.
- Caskaydia Cove Nerd Font Mono regular is the initial embedded fixture because
  Terminal already embeds it with an OFL-1.1 license and a recorded SHA-256.
- A separate core crate plus backend crates is preferred over one large binary,
  but the exact crate split remains subject to the dependency decision gate.

## Design questions that must be closed before implementation

| Question | Current evidence / working answer | Acceptance consequence |
| --- | --- | --- |
| What is the public demo entrypoint? | CLI with `render`, `compare`, and backend selection is the current direction; exact names are open. | Help output and command roundtrip tests must cover the final surface. |
| Is DirectX D3D12 or another generation? | D3D12 is the reversible default from Studio. | The acceptance matrix must name the exact Windows feature/runtime requirement. |
| Offscreen only or interactive window too? | Offscreen first; interactive presentation is a later slice unless needed to demonstrate the backend. | Headless tests must not depend on a window; interactive support gets a separate smoke test if added. |
| How should both interactive backends be shown? | The follow-up explicitly requests both to open; use two titled windows sharing one camera rather than hiding one backend behind a selector. | Demo startup must initialize both backends, create both windows, and fail with an actionable diagnostic if either backend is unavailable. |
| What input and scene are required? | A simple wall with backend-rendered Slug text, right-button mouse look, WASD movement, plus useful vertical/escape controls. | Camera state tests cover movement/look math; README documents the controls; the interactive path must render both views. |
| What is the canonical geometry ABI? | Start from Terminal’s explicit curve records, 16-word glyph metadata, four-word band headers, and packed absolute offsets. | Rust packing tests and shader-side descriptor/layout checks must assert every word and offset. |
| What does “compare against fontdue” mean? | Compare alpha/coverage images after an explicit coordinate transform, with summary metrics and deterministic fixture output. | Tests need tolerance rules, dimensions, alignment, and reproducible diagnostics documented in fixtures. |
| What font(s) are supported? | One embedded Caskaydia face first; arbitrary font bytes may be a later library feature. | Correctness tests must include the embedded-font hash and never silently use a system font. |
| What counts as backend correctness? | Each backend must match the renderer-neutral CPU oracle within its declared tolerance and compare diagnostically to fontdue. | Vulkan and DirectX must have backend-specific availability handling and evidence. |

The D3D12/offscreen and comparison-contract gates are now closed for the first
headless demonstration slice. Interactive presentation and richer artifact
export remain separate follow-up decisions.

## Source and implementation references

| Area | Reference |
| --- | --- |
| Algorithm reference | `G:\Programming\Repos\Slug\README.md`, `SlugPixelShader.hlsl`, `SlugVertexShader.hlsl`, `NOTICE` |
| Studio design/history | `G:\Programming\Repos\Teamy-Studio\docs\notes\slug-font-renderer.md`, `docs\notes\font-verification.md`, commits `fe7c1da`, `9ca606f` |
| Studio HLSL implementation | `G:\Programming\Repos\Teamy-Studio\crates\teamy_studio_shell\src\windows_panel_shaders.hlsl`, `windows_d3d12_renderer.rs` |
| Terminal core contract | `G:\Programming\Repos\teamy-terminal\crates\teamy-terminal-font\src\slug.rs`, `tests\slug_contract.rs` |
| Terminal Vulkan backend | `G:\Programming\Repos\teamy-terminal\crates\teamy-terminal-renderer\src\gpu_slug.rs`, `src\vulkan_offscreen.rs`, `shaders\gpu_slug.wgsl` |
| Interactive demo | `G:\Programming\Repos\Teamy-Slug\src\interactive_demo.rs`, `src\cli\demo\demo_cli.rs`; winit event-loop shape adapted from `G:\Programming\Repos\teamy-terminal\crates\teamy-terminal-cli\src\interactive.rs` |
| CLI scaffold | `G:\Programming\Repos\teamy-rust-cli\.github\skills\initialize-from-teamy-rust-cli\SKILL.md`, `check-all.ps1`, `build.rs` |

Useful evidence commands:

```powershell
cargo test -p teamy-terminal-font
cargo test -p teamy-terminal-renderer
cargo test --test slug_snapshot -- --ignored --nocapture
git -C G:\Programming\Repos\Teamy-Studio show --stat fe7c1da
git -C G:\Programming\Repos\Teamy-Studio show --stat 9ca606f
```

## Execution order

```text
repository identity + plan
        ↓
font/geometry contract and deterministic fixtures
        ↓
CPU oracle + fontdue comparison harness
        ↓
ash/Vulkan offscreen backend ─┐
                              ├─ shared backend acceptance
Direct3D 12 offscreen backend ┘
        ↓
CLI/demo presentation, docs, licensing, and quality gate
        ↓
interactive two-window camera demo and acceptance
```

## Phases and work items

### [x] Phase 1 — Repository identity and planning

### [x] 1.1 Replace the CLI template identity and preserve this plan

**Completion notes:**

- Scaffolded the fresh repository with `G:\Programming\Repos\teamy-rust-cli\init-other-repo.ps1`.
- Replaced package identity with `teamy-slug`, `TeamDman/Teamy-Slug`, MPL-2.0 metadata, project-specific home/cache environment names, and the `teamy-slug` binary path.
- Removed the template-only `home`, `cache`, and `init` command modules, the initializer test, and copied sample Tracy profile manifests.
- Added a project-specific `status` command and rewrote the README to describe the current planning slice and intended rendering workflow.
- Validation passed on the current source tree: `cargo fmt --all`, `cargo test --quiet`, `cargo run --quiet -- --help`, `cargo run --quiet -- status`, and `./check-all.ps1`.
- The repository has not been published or pushed; the next safe focus is Phase 2.1 provenance and deterministic font assets.

**Work:**

- Replace `teamy-rust-cli` metadata, crate paths, repository links, placeholder
  environment variables, and profiling defaults with Teamy-Slug identity.
- Remove or replace template-only command groups and tests before adding the
  rendering surface.
- Keep the standard logging, cancellation, output-format, build metadata, and
  quality-gate infrastructure where it remains useful.
- Keep this plan as the durable implementation contract.

**Validation:**

```powershell
rg 'TODO\(template\)|teamy-rust-cli|TeamDman/teamy-rust-cli|APP_HOME_DIR|APP_CACHE_DIR' G:\Programming\Repos\Teamy-Slug --glob '!plan.md'
cargo run -- --help
```

**Completion criteria:** No unintended template markers or template command
surfaces remain; help describes Teamy-Slug; package metadata and build output
identify `TeamDman/Teamy-Slug`; this plan records the next safe work item.

### [x] Phase 2 — Deterministic font and renderer-neutral contract

### [x] 2.1 Establish the embedded-font and third-party provenance boundary

**Completion notes:**

- Added the embedded Caskaydia Cove Nerd Font Mono regular face from the
  documented Nerd Fonts v3.4.0 release, its complete OFL-1.1 text, upstream
  release notes, SHA-256, and a self-contained provenance boundary.
- Preserved Slug's required credit notice and dual MIT/Apache-2.0 license texts
  without copying reference shader source into the renderer-neutral crate.
- Recorded the Teamy-Slug/MPL-2.0 versus third-party ownership boundary in
  `resources/PROVENANCE.md`.
- Verified the checked-in font hash with `Get-FileHash`.

**Work:**

- Add the selected font fixture and its OFL-1.1 license text, hash, and source
  URL.
- Add Slug’s required credit notice and preserve its MIT/Apache source license
  terms for any copied reference shader portions.
- Record which new code is original Teamy-Slug MPL-2.0 code versus adapted
  reference material.

**Validation:**

```powershell
rg -n 'OFL|Caskaydia|Cascadia|Eric Lengyel|Slug|MIT|Apache' G:\Programming\Repos\Teamy-Slug
```

**Completion criteria:** A fresh checkout can identify every bundled asset,
license, hash, and upstream provenance without relying on another local repo.

### [x] 2.2 Implement the shared outline, band, and coverage contract

**Completion notes:**

- Added the renderer-neutral `src/slug.rs` contract: validated outlines,
  bounded cubic-to-quadratic conversion, glyph fallback, explicit GPU words,
  directional bands, packed offsets, and independent all-curves coverage.
- Added the Terminal contract fixtures and adapted their schema and command
  identity for Teamy-Slug.
- Added an aligned fontdue comparison suite with explicit mean-error and
  mismatched-pixel tolerances. It checks both banded and all-curves coverage
  against the same deterministic fontdue raster.
- Validation passed: `cargo test --test slug_contract -- --nocapture` (7/7) and
  `cargo test --test fontdue_comparison -- --nocapture` (1/1).

**Work:**

- Port or independently re-express the Terminal renderer-neutral contract with
  exact curve, bounds, band, transform, metadata, fallback, and error rules.
- Keep GPU-facing layout explicit as words/records rather than relying on Rust
  struct padding.
- Keep an independent all-curves CPU coverage function that never consumes
  caller-provided band data.

**Validation:**

```powershell
cargo test --workspace --lib
cargo test --test slug_contract
```

**Completion criteria:** Representative glyphs including `g`, `/`, `b`, `r`,
and `6` produce deterministic geometry and band data; malformed geometry and
packed offsets are rejected; banded coverage matches the independent oracle.

### [x] Phase 3 — ash/Vulkan demonstration backend

### [x] 3.1 Build a retained no-window ash/Vulkan target

**Completion notes:**

- Added the retained no-window ash/Vulkan context and target/readback seam,
  with no surface, window, or swapchain dependency.
- Added repository-owned WGSL compilation through Naga, SPIR-V generation,
  workgroup/ABI assertions, typed availability diagnostics, and deterministic
  RGBA8 readback.
- Added a true seven-descriptor Slug compute pass consuming the shared packed
  glyph, curve, band, region, and frame words. The host exercised an NVIDIA
  GeForce RTX 4090 device.

**Validation:**

```powershell
cargo test --features vulkan --test vulkan_smoke -- --nocapture
```

The smoke suite passed on the available device and retains an availability-aware
skip path for hosts without a Vulkan loader/device.

**Work:**

- Create a Vulkan 1.0-capable no-window instance/device selection path with
  `R8G8B8A8_UNORM` storage/readback targets.
- Compile a repository-owned compute shader to SPIR-V during the build and
  validate its descriptor ABI against the Rust packing constants.
- Keep target synchronization, barriers, fences, timeout/cancellation, and
  readback ownership separate from Slug pipeline/descriptor state.

**Validation:**

```powershell
cargo test --features vulkan --test vulkan_smoke -- --nocapture
```

**Completion criteria:** On a Vulkan-capable host, the backend renders a glyph
to deterministic RGBA bytes and reports device/format/backend identity; on an
unavailable host it returns an actionable typed diagnostic and does not make
the default CPU contract tests fail.

### [x] 3.2 Prove Vulkan output against the CPU oracle

**Completion notes:**

- Added representative `g`, `/`, `b`, `r`, and `6` GPU-to-CPU frame checks.
- The tests compare the red coverage channel against the independent
  all-curves oracle with an explicit aggregate tolerance: mean delta ≤ `0.01`
  and no more than one percent of pixels beyond one 8-bit step. Maximum delta
  remains reported for edge-precision diagnostics.

**Validation:**

```powershell
cargo test --features vulkan --test backend_correctness -- --nocapture
```

The available Vulkan device passed the representative-glyph suite.

**Work:**

- Render the same glyph fixtures through the compute shader and read back alpha.
- Compare the output against the renderer-neutral CPU oracle using the declared
  sample coordinates, supersampling, and tolerance policy.

**Validation:**

```powershell
cargo test --features vulkan --test backend_correctness -- --nocapture
```

**Completion criteria:** Backend correctness cases cover straight segments,
  quadratic curves, holes, diagonal strokes, and the checked-in `g` regression.

### [x] Phase 4 — DirectX demonstration backend

### [x] 4.1 Implement the selected DirectX offscreen renderer

**Completion notes:**

- Implemented the selected D3D12 headless compute backend with hardware DXGI
  adapter selection, upload/readback buffers, root signature, HLSL compute
  pipeline, fence wait, and typed runtime errors.
- Added build-time FXC discovery through `TEAMY_FXC_PATH` or the Windows SDK.
  The shader consumes the same packed geometry and directional-band contract
  as Vulkan.
- The host exercised an NVIDIA GeForce RTX 4090 hardware adapter; software
  adapters are rejected by the probe.

**Validation:**

```powershell
cargo test --features directx --test directx_smoke -- --nocapture
```

The smoke suite passed on the available adapter and retains an
availability-aware skip path.

**Work:**

- Implement the common backend contract using Direct3D 12 unless the decision
  gate changes the target.
- Reuse the same packed geometry and band data; keep HLSL shader math visibly
  comparable to the Vulkan shader and Slug reference.
- Add deterministic offscreen readback and explicit adapter/runtime diagnostics.

**Validation:**

```powershell
cargo test --features directx --test directx_smoke -- --nocapture
```

**Completion criteria:** On the supported Windows runtime, DirectX renders the
  same fixture set with a declared format/readback configuration and no hidden
  system-font or software-raster fallback.

### [x] 4.2 Prove DirectX output against the CPU oracle

**Completion notes:**

- Added the same representative `g`, `/`, `b`, `r`, and `6` frame checks used
  by Vulkan, keeping the backend tolerance and CPU transform shared.
- Readback uses the device descriptor stride and explicit resource barriers;
  no software raster fallback is involved.

**Validation:**

```powershell
cargo test --features directx --test directx_correctness -- --nocapture
```

The available Direct3D 12 adapter passed the representative-glyph suite.

**Work:**

- Exercise the Studio-derived cases that caught missing rows, edge holes, and
  flat-edge drift.
- Emit machine-readable comparison diagnostics on failure.

**Validation:**

```powershell
cargo test --features directx --test directx_correctness -- --nocapture
```

**Completion criteria:** DirectX backend cases pass the declared oracle
  tolerance and preserve useful machine-readable comparison diagnostics when
  they do not.

### [x] Phase 5 — fontdue correctness and comparative diagnostics

### [x] 5.1 Add the fontdue reference renderer and comparison model

**Completion notes:**

- Added an independent `fontdue` raster path over the checked-in font bytes,
  with explicit fontdue metric alignment, top-left row mapping, alpha
  interpretation, mean delta, maximum delta, and mismatch counts.
- Covered representative glyphs at 64px and 128px, and added a separate
  demo-grid test proving Rust banded coverage agrees with the all-curves oracle.
- Backend comparison reports are available as JSON through the CLI output
  layer; host font discovery is not used.

**Work:**

- Rasterize the same embedded font/glyph/size through fontdue.
- Define coordinate alignment, alpha interpretation, image dimensions, and
  tolerance metrics explicitly instead of comparing unaligned PNGs.
- Keep fontdue independent from the Slug geometry path; it must not consume
  Slug curves, bands, or backend output as its input.

**Validation:**

```powershell
cargo test --test fontdue_comparison -- --nocapture
```

**Completion criteria:** Comparison reports max/mean error and mismatched pixel
  count; representative glyphs have stable embedded-font fixtures.

### [x] 5.2 Add regression fixtures derived from Studio history

**Completion notes:**

- Preserved the checked-in `g` false-line regression and the representative
  `b`, `r`, `/`, `6`, and Unicode/fallback contract cases from the Terminal
  extraction, with Teamy-Studio notes and commit IDs retained as provenance.
- Kept correctness against the independent Slug CPU oracle separate from the
  diagnostic similarity comparison against fontdue.

**Work:**

- Port the meaningful `b`, `r`, `/`, `g`, and Unicode snapshot cases from Studio
  as small deterministic tests.
- Preserve the distinction between correctness against the independent CPU
  oracle and diagnostic similarity to fontdue; document where they differ.

**Validation:**

```powershell
cargo test --workspace --tests
```

**Completion criteria:** The test suite catches the Studio-era false-line,
  stem-hole, endpoint-row, and flat-edge regressions without depending on the
  Studio repository or an installed font.

### [x] Phase 6 — Demo surface, docs, and release readiness

### [x] 6.1 Expose backend selection and comparison summaries

**Completion notes:**

- Added `status`, `render`, and `compare` commands with CPU, Vulkan, and
  DirectX backend selection, resolved-character reporting, frame hashes,
  device identity, and coverage comparison metrics.
- Documented feature flags, headless prerequisites, FXC discovery, tolerance
  semantics, and the MPL/Slug/OFL licensing boundary in the README.

**Work:**

- Replace the remaining template CLI command groups with project-specific
  commands for rendering one glyph and comparing backends.
- Make backend availability and prerequisites visible in help/output.
- Add a compact README workflow for CPU, Vulkan, DirectX, and fontdue paths.

**Validation:**

```powershell
cargo run -- --help
cargo run -- render --help
cargo run -- compare --help
```

**Completion criteria:** A contributor can discover and run each supported path
  from the README, and failures identify whether the problem is font parsing,
  CPU geometry, Vulkan availability, DirectX availability, or image mismatch.

### [x] 6.2 Run the public-repository quality and license checkpoint

**Completion notes:**

- Verified the MPL-2.0 package metadata and source license, bundled font
  provenance/hash/OFL notice, and Slug attribution/license boundary.
- Verified top-level, `render`, and `compare` help; `status`; CPU render and
  compare; and the feature-gated Vulkan/DirectX CLI comparison roundtrips.
- Confirmed `./check-all.ps1` passes formatting, all-feature clippy, build, and
  the opt-in graphics test matrix. The template marker search and
  `git diff --check` are clean.
- The repository remains local and has not been published or pushed.

**Work:**

- Replace all template documentation and examples.
- Verify MPL-2.0 metadata and third-party notices.
- Keep the quality gate covering default CPU tests and opt-in graphics tests.

**Validation:**

```powershell
./check-all.ps1
git diff --check
rg 'TODO\(template\)|teamy-rust-cli|TeamDman/teamy-rust-cli|APP_HOME_DIR|APP_CACHE_DIR' G:\Programming\Repos\Teamy-Slug --glob '!plan.md'
```

**Completion criteria:** The repository is independently buildable, public-user
documentation matches the implemented CLI, all advertised supported targets
have evidence, and no template-only identity remains.

### [x] Phase 7 — Interactive two-backend 3D demo

### [x] 7.1 Wire the `demo` subcommand and shared camera scene

**Completion notes:**

- Added `src/cli/demo/mod.rs` and `src/cli/demo/demo_cli.rs`, plus the
  Windows-only `demo` feature and `src/interactive_demo.rs`.
- Startup creates one Vulkan-titled and one Direct3D 12-titled winit window,
  renders `SLUG` through the existing Vulkan and D3D12 Slug compute renderers,
  and feeds each result into the same perspective wall scene.
- Right-button drag updates yaw/pitch; WASD moves in the camera plane;
  Space/Ctrl move vertically; Escape and window close exit the event loop.
- Validation passed: `cargo check --features demo`, `cargo run --features demo
  -- demo --help`, and a bounded `cargo run --features demo --
  --stop-after-duration 5s demo`. The bounded run reached the expected
  cancellation diagnostic after the two-backend startup path, rather than a
  graphics or window construction error.

**Work:**

- Add a dedicated CLI subcommand directory and implementation file following
  the repository’s teamy-rust-cli module convention.
- Add a Windows-only demo feature that creates two titled windows, initializes
  the existing Vulkan and Direct3D 12 Slug renderers, and uses their outputs as
  the two wall textures.
- Implement perspective projection for a wall, a shared camera, right-button
  mouse look, WASD movement, vertical movement, and escape/close handling.

**Validation:**

```powershell
cargo fmt --all -- --check
cargo build --features demo
cargo run --features demo -- demo
```

**Completion criteria:** `demo` is discoverable in CLI help; on the supported
Windows host it opens both backend views with visible Slug text on a wall, and
the camera responds to right-mouse look and WASD movement.

### [x] 7.2 Verify controls, backend startup, and public documentation

**Completion notes:**

- Added host-independent camera/look/movement and text-frame validation tests;
  `cargo test --quiet` and `cargo test --all-features --quiet` passed.
- `cargo clippy --all-features -- -D warnings` passed after the interactive
  module’s intentional bounded-coordinate conversion expectations were scoped.
- README documents the feature flag, two-window behavior, controls, runtime
  prerequisites, and the common-scene/backend-text boundary.

**Work:**

- Add unit coverage for camera movement/look and wall projection edge cases
  without requiring a window or GPU.
- Keep backend availability failures explicit and preserve the headless test
  matrix as the correctness proof for the glyph path.
- Document the feature flag, two-window behavior, controls, and the boundary
  between backend Slug rasterization and common scene presentation.

**Validation:**

```powershell
cargo test --quiet
cargo clippy --all-features -- -D warnings
./check-all.ps1
```

**Completion criteria:** Camera logic has host-independent tests, the README
matches the command and controls, and the existing CPU/fontdue/Vulkan/D3D12
correctness suites remain green.

### [x] Phase 8 — Interactive repaint and glyph-fidelity follow-up

**Completion notes:**

- Repaint/present now runs for both panes from the fixed demo timer, so an
  unfocused window does not depend on a focus-sensitive `RedrawRequested`
  event. This also paints the initial Vulkan frame without requiring a window
  move or other native invalidation.
- Stabilized the linear fallback for degenerate quadratic edges at large font
  coordinates in `src/slug.rs`, WGSL, and HLSL. The band metadata still selects
  ray direction, while every contour is evaluated to avoid pruning/precision
  bands.
- Added demo-sized `L` and `G` cases to both backend-vs-oracle suites and
  refreshed the checked-in `g` contract hash caused by the corrected CPU
  coverage samples.
- Validation passed: `cargo clippy --all-features -- -D warnings`,
  `cargo test --all-features --quiet`, `./check-all.ps1`, focused Vulkan and
  DirectX correctness suites, and bounded demo startup. The bounded run
  reached the expected five-second cancellation diagnostic after startup.

**Work:**

- Ensure both native demo windows are presented on every timer tick, including
  when neither window has focus.
- Make straight-edge root classification stable across the CPU, Vulkan, and
  Direct3D 12 floating-point paths.
- Add regression coverage for the exact demo-sized contours that exposed the
  visible striations.

**Validation:**

```powershell
cargo test --features vulkan --test backend_correctness -- --nocapture
cargo test --all-features --test directx_correctness -- --nocapture
cargo test --all-features --quiet
./check-all.ps1
```

**Completion criteria:** Both windows repaint without interaction, the first
Vulkan frame is visible, demo-sized `L`/`G` output is free of the prior
striation regression on both backends, and the full quality gate remains
green.

### [x] Phase 9 — Interactive performance, telemetry, and sampling quality

**Completion notes:**

- Added a visible HUD counter showing FPS and total two-window frame time;
  completed glyph patterns make the counter and controls readable.
- Cached the projected wall scene per pane and rerender it only after camera
  movement or resize. Idle timer ticks now restore only the HUD region and
  present the retained frame.
- Reused scene, display, and BGRA presentation buffers; computed the camera
  basis once per scene render rather than recalculating trigonometry and ray
  normalization for every output pixel.
- Raised the Slug glyph generation request from 160×192/176px to 320×384/352px
  and changed the perspective wall sampler from nearest-neighbor byte lookup
  to bilinear normalized coverage sampling.
- Validation passed: `cargo clippy --all-features -- -D warnings`,
  `cargo test --all-features --quiet`, formatting/diff checks, demo feature
  build, and bounded two-backend demo startup (expected cancellation after the
  requested duration).

**Work:**

- Add FPS/frametime telemetry to the interactive presentation.
- Separate static scene projection from HUD composition and reuse allocations.
- Preserve Slug’s analytic raster output through higher-resolution source
  textures and smooth wall sampling.

**Validation:**

```powershell
cargo check --features demo
cargo clippy --all-features -- -D warnings
cargo test --all-features --quiet
cargo run --features demo -- --stop-after-duration 5s demo
```

**Completion criteria:** The running demo exposes its measured FPS/frame time,
does not rebuild an unchanged wall every timer tick, responds more smoothly to
camera movement, and displays smooth Slug coverage rather than nearest-sampled
source pixels.

### [x] Phase 10 — Native GPU wall presentation

**Completion notes:**

- Re-read the relevant Teamy-Terminal Vulkan surface/swapchain presenter,
  Teamy-Studio D3D12 swapchain/pipeline implementation, Slug reference vertex
  and pixel shader contract, and fontdue’s CPU rasterizer/oracle boundary.
- Added a shared GPU demo data packer that uploads `SLUG` curve records,
  directional-band words, and glyph metadata once per backend.
- Added a Vulkan storage-image compute pass and a D3D12 UAV compute pass. Both
  ray-intersect the wall, evaluate Slug’s analytic coverage from GPU-resident
  curve/band buffers, and copy the resulting image to a native swapchain.
- Removed the demo’s CPU perspective rasterizer, CPU bitmap sampling, GDI
  `StretchDIBits` presentation, and per-glyph offscreen readbacks from the
  interactive path. The existing offscreen renderers remain the correctness
  and fixture APIs.
- The timer-driven event loop remains authoritative for both panes, including
  unfocused windows and the initial frame; window titles expose measured GPU
  frame rate and frame time.
- Validation passed: offline clippy with `-D warnings`, the complete
  all-features test suite, feature build, and bounded two-window startup.

**Work:**

- Replace the CPU wall/texture/GDI compositor with native Vulkan and D3D12
  swapchain ownership.
- Use the Slug curve/band metadata directly in the GPU demo pass rather than
  sampling an intermediate glyph bitmap.
- Preserve shared camera pose, resize handling, timer repaint, and backend
  diagnostics while eliminating CPU/GDI work from the frame path.

**Validation:**

```powershell
cargo fmt --all -- --check
cargo clippy --offline --all-features -- -D warnings
cargo test --offline --all-features -- --nocapture
cargo build --offline --features demo
& .\target\debug\teamy-slug.exe --stop-after-duration 5s demo
```

**Completion criteria:** The demo owns a native GPU presentation path for both
  backend windows, no interactive frame calls GDI or reads back a glyph/image
  buffer, the Slug curve/band data is evaluated in the demo shader, and the
  existing CPU/fontdue/backend correctness gates remain green.

### [x] Phase 11 — Shared GPU/fontdue self-test

**Completion notes:**

- Added `src/gpu_verification.rs` with one fixture table shared by the Vulkan
  and DirectX integration tests and the runtime `self-test` command.
- Added a separate fontdue frame renderer using the embedded bytes and an
  explicit inverse coordinate transform. It does not call Slug coverage or
  reuse GPU packing, so it remains an independent oracle.
- Upgraded backend correctness checks from GPU-vs-CPU-only to GPU-vs-CPU plus
  direct GPU-vs-fontdue comparisons. The report records max/mean delta,
  mismatched pixels, dimensions, resolved glyph, and adapter name.
- Fixed the demo `SLUG` packer so metadata `curve_start` advances by quadratic
  curves rather than the two-`vec4` GPU record count, and rebased each packed
  band header’s descending/ascending list offsets into the global band buffer.
  Regression assertions now validate both ABI boundaries and every referenced
  curve index.
- Added `self-test`, defaulting to both backends, with per-backend selection
  and JSON/text output through the normal CLI output layer.

**Validation:**

```powershell
cargo test --offline --all-features -- --nocapture
cargo run --offline --features demo -- self-test --backend vulkan
cargo run --offline --features demo -- self-test --backend directx
```

Both runtime suites passed on the current NVIDIA GeForce RTX 4090 host. The
shared fontdue policy is mean delta `<= 0.06`, with at most `10%` of pixels
over a `0.20` coverage delta; the current suites are below both limits.

### [x] Phase 12 — GPU demo capture and visual diagnosis

**Completion notes:**

- Added `demo --capture-dir` and `--capture-frames`; each requested frame is
  rendered by both native GPU swapchains and read back from the demo’s actual
  offscreen output image before presentation.
- Added canonical RGBA8 conversion, a small dependency-free PNG encoder,
  backend-to-backend comparison metrics, amplified diff images, side-by-side
  images, and JSON reports.
- Used the capture output to identify the remaining shared defect: the wall
  shader was passing world-units-per-font-unit as the coverage scale. The demo
  now derives pixels-per-font-unit from the projected wall pixel footprint in
  both WGSL and HLSL.
- Stabilized startup geometry by keeping each backend on its established
  swapchain extent until Windows reports the requested initial client size;
  transient DPI/setup sizes are no longer treated as real user resizes.
- Fixed the D3D12 `ResizeBuffers` invalid-call failure: temporary transition
  barriers cloned their resources into nested `ManuallyDrop` fields but never
  released those COM references. Every recorded barrier now releases its
  temporary resource reference immediately, and resize additionally replaces
  the command list/allocator and drops all back-buffer handles in
  Teamy-Studio's proven lifetime order. HRESULT diagnostics remain attached to
  any future resize failure.

**Validation:**

```powershell
cargo build --offline --features demo
& .\target\debug\teamy-slug.exe --stop-after-duration 5s demo `
  --capture-dir artifacts/demo-capture --capture-frames 1
```

The generated capture showed readable `SLUG` glyphs, Vulkan/DirectX maximum
channel delta `1`, and only two differing pixels in the 800x600 frame.
An automated HWND smoke check then resized the DirectX window four times by one
pixel; all four `ResizeBuffers` calls completed and the demo remained live until
the bounded cancellation fired.

## Acceptance matrix

| Target/dialect | Support status | Required validation | Evidence |
| --- | --- | --- | --- |
| CPU geometry/oracle | supported on all hosts | unit + integration tests | `cargo test --quiet` passed |
| fontdue comparison | supported on all hosts | deterministic embedded-font image comparison | `cargo test --test fontdue_comparison -- --nocapture` passed |
| ash/Vulkan | supported when loader/device/format are available | compile + smoke + GPU/fontdue self-test; typed skip otherwise | RTX 4090 smoke/correctness/self-test passed |
| Direct3D 12 | provisionally supported on Windows with a compatible runtime | compile + offscreen smoke + GPU/fontdue self-test | RTX 4090 smoke/correctness/self-test passed |
| Interactive window presentation | supported through the Windows `demo` command | feature build + command help + bounded runtime smoke + camera tests + timer-driven repaint + native GPU swapchains | Phase 7–10 evidence above |
| Windows interactive demo | supported on Windows with `--features demo`, Vulkan loader/device, and D3D12/FXC prerequisites | build + camera unit tests + bounded runtime smoke + demo-sized backend correctness + GPU curve/band wall pass + self-test | passed on the current Windows host; Phase 10–11 validation passed |

## Overall completion criteria

- Every active user-guidance ID has evidence in this plan and the repository.
- The public contract and README agree on supported backends, prerequisites,
  commands, image format, tolerances, and fallback behavior.
- The `demo` subcommand opens both backend views, evaluates Slug-rendered text
  directly from GPU curve/band buffers on a perspective wall, and documents
  right-mouse/WASD camera controls.
- Both graphics backends consume the same deterministic font/curve/band data and
  have backend-specific offscreen readback proof.
- The all-curves CPU oracle remains independent of band packing and GPU output.
- fontdue comparisons emit actionable, reproducible mismatch summaries.
- Default host-independent tests pass without Vulkan, DirectX, or system-font
  availability; opt-in graphics tests pass or report typed, documented skips.
- MPL-2.0, Slug attribution/license, and embedded-font licensing are complete.
- `./check-all.ps1` and the focused backend/test commands pass for the current
  source tree.

## Risk register

| Risk | Guardrail / mitigation | Controlled by |
| --- | --- | --- |
| Geometry and GPU packing drift apart | Stable word-layout tests plus shader build-time constants | Phase 2 and Phase 3 |
| Banded evaluator hides a correctness bug | Independent all-curves oracle never consumes bands | Phase 2.2 |
| fontdue comparison is falsely aligned or overly strict | Explicit coordinate/tolerance model and reproducible summaries | Phase 5.1 |
| GPU tests are machine-dependent | Deterministic embedded font, fixed format, offscreen readback, typed availability | Phases 3–4 |
| Studio history is copied without preserving known limitations | Provenance notes distinguish reference algorithm, Studio adaptations, and Terminal extraction | Phase 2.1 and Phase 5.2 |
| Public repo violates bundled asset terms | Keep MPL, Slug, and OFL notices separate and visible | Phase 2.1 and Phase 6.2 |
| Template identity leaks into the new project | Repo-wide marker search before feature work and at release checkpoint | Phase 1.1 and Phase 6.2 |
| Interactive demo masks backend differences | Each window is initialized by its named existing backend renderer; startup fails if either is unavailable, while headless correctness remains the authoritative pixel proof | Phase 7.1 and acceptance matrix |
| Window/input code destabilizes headless correctness | Keep the scene/compositor and presenter behind the new demo feature; retain independent camera unit tests and run the existing full quality gate | Phase 7.2 |
| Degenerate quadratic edges cross the linear/quadratic threshold per row | Use a separate design-coordinate linearity tolerance and keep `L`/`G` demo-sized backend fixtures | Phase 8 |
| CPU wall projection rebuilds too much work per idle frame | Retain per-pane scene/frame buffers and invalidate only for camera or size changes | Phase 9 |
| Interactive demo falls back to CPU raster/GDI presentation | Keep GPU-resident curve/band buffers and assert the demo path contains no GDI/readback presentation API | Phase 10 |
