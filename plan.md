# Teamy-Slug Implementation Plan

**Plan status:** Complete
**Primary implementation root:** `G:\Programming\Repos\Teamy-Slug`
**Last updated:** 2026-08-06
**Intent audit:** Passed 2026-08-06 against the current user request and the requested repository/skill sources.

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

## Intent audit evidence

- **Pass 1 — extraction:** Reread the complete current user message; recorded the requested repositories, destination path, two graphics APIs, fontdue comparison tests, public-repository constraint, MPL-2.0 license, and both requested planning/template sources as U1–U9.
- **Pass 2 — traceability:** Mapped every active ledger entry to scope, gates, work items, validation, or a stated source/asset policy. No active entry is left without a planned disposition.
- **Pass 3 — adversarial omission:** Reread the request after drafting the ledger and checked the qualifiers “familiarize,” “we shall be creating,” “ash/vulkan,” “DirectX,” “correctness checking,” “public repo,” and “mpl-2.0” for weakened or lost meaning. None were omitted.
- **Known source limitation:** The user’s request does not specify a DirectX generation, interactive-window requirement, CLI command names, target graphics feature level, or exact font fixture. These remain explicit decision gates; D3D12, deterministic offscreen snapshots, and the embedded Caskaydia face are reversible working assumptions grounded in the inspected repositories.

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
- The first demo will render deterministic offscreen glyph images and emit
  machine-readable summaries; an interactive window can be layered on after
  both backends share a proven image contract.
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

## Acceptance matrix

| Target/dialect | Support status | Required validation | Evidence |
| --- | --- | --- | --- |
| CPU geometry/oracle | supported on all hosts | unit + integration tests | `cargo test --quiet` passed |
| fontdue comparison | supported on all hosts | deterministic embedded-font image comparison | `cargo test --test fontdue_comparison -- --nocapture` passed |
| ash/Vulkan | supported when loader/device/format are available | compile + smoke + backend correctness; typed skip otherwise | RTX 4090 smoke/correctness passed |
| Direct3D 12 | provisionally supported on Windows with a compatible runtime | compile + offscreen smoke + backend correctness | RTX 4090 smoke/correctness passed |
| Interactive window presentation | not yet committed | separate decision gate and smoke test if added | intentionally out of scope |

## Overall completion criteria

- Every active user-guidance ID has evidence in this plan and the repository.
- The public contract and README agree on supported backends, prerequisites,
  commands, image format, tolerances, and fallback behavior.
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
