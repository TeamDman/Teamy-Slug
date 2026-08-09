use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

fn main() {
    add_build_script_inputs();
    add_exe_resources();
    add_vulkan_shader();
    add_demo_vulkan_shader();
    add_directx_shader();
    add_demo_directx_shader();
    add_git_metadata();
    add_build_timestamp();
}

/// Re-run the build script when normal binary inputs change so embedded build metadata stays fresh.
fn add_build_script_inputs() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=shaders/gpu_slug.wgsl");
    println!("cargo:rerun-if-changed=shaders/demo_slug.wgsl");
    println!("cargo:rerun-if-changed=shaders/directx_slug.hlsl");
    println!("cargo:rerun-if-changed=shaders/demo_slug.hlsl");
    println!("cargo:rerun-if-env-changed=TEAMY_FXC_PATH");
}

/// Compile the optional Windows compute shader with the Windows SDK's FXC.
fn add_directx_shader() {
    if !cfg!(windows) || std::env::var_os("CARGO_FEATURE_DIRECTX").is_none() {
        return;
    }
    let fxc_path = std::env::var_os("TEAMY_FXC_PATH")
        .map(PathBuf::from)
        .filter(|path| path.exists())
        .or_else(|| {
            let kit_bin = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
            let mut versions = std::fs::read_dir(kit_bin)
                .ok()?
                .flatten()
                .filter_map(|entry| {
                    let path = entry.path().join("x64").join("fxc.exe");
                    path.exists().then_some(path)
                })
                .collect::<Vec<_>>();
            versions.sort();
            versions.pop()
        })
        .unwrap_or_else(|| {
            panic!("failed to locate fxc.exe; set TEAMY_FXC_PATH to compile the DirectX feature")
        });
    compile_directx_shader(
        &fxc_path,
        Path::new("shaders/directx_slug.hlsl"),
        &PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR")).join("directx_slug_cs.cso"),
    );
}

/// Compile the Windows demo compute shader. Unlike the offscreen shader, this
/// writes a GPU texture that is copied directly to the swapchain without a
/// CPU readback or GDI presentation step.
fn add_demo_directx_shader() {
    if !cfg!(windows) || std::env::var_os("CARGO_FEATURE_DIRECTX").is_none() {
        return;
    }
    let fxc_path = std::env::var_os("TEAMY_FXC_PATH")
        .map(PathBuf::from)
        .filter(|path| path.exists())
        .or_else(|| {
            let kit_bin = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
            let mut versions = std::fs::read_dir(kit_bin)
                .ok()?
                .flatten()
                .filter_map(|entry| {
                    let path = entry.path().join("x64").join("fxc.exe");
                    path.exists().then_some(path)
                })
                .collect::<Vec<_>>();
            versions.sort();
            versions.pop()
        })
        .unwrap_or_else(|| {
            panic!("failed to locate fxc.exe; set TEAMY_FXC_PATH to compile the DirectX feature")
        });
    compile_directx_shader(
        &fxc_path,
        Path::new("shaders/demo_slug.hlsl"),
        &PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR")).join("demo_slug_cs.cso"),
    );
}

fn compile_directx_shader(
    fxc_path: &std::path::Path,
    input_path: &std::path::Path,
    output_path: &std::path::Path,
) {
    let output = Command::new(fxc_path)
        .args(["/nologo", "/T", "cs_5_0", "/E", "CSMain", "/O3", "/Fo"])
        .arg(output_path)
        .arg(input_path)
        .output()
        .unwrap_or_else(|error| panic!("failed to start fxc at {}: {error}", fxc_path.display()));
    assert!(
        output.status.success(),
        "fxc failed for DirectX Slug shader\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout).trim(),
        String::from_utf8_lossy(&output.stderr).trim()
    );
}

/// Compile the repository-owned Slug compute shader to SPIR-V and freeze its
/// descriptor-facing ABI at build time.
fn add_vulkan_shader() {
    use std::fmt::Write as _;
    use std::fs;

    const SHADER_PATH: &str = "shaders/gpu_slug.wgsl";
    const ENTRY_POINT: &str = "gpu_slug_main";
    const CELL_WORDS: usize = 12;
    const MAX_COMBINING_GLYPHS: usize = 4;

    let source = fs::read_to_string(SHADER_PATH).expect("read Slug WGSL source");
    assert!(
        source.contains(&format!("const CELL_WORDS: u32 = {CELL_WORDS}u;")),
        "WGSL cell-word ABI changed without updating build.rs"
    );
    assert!(
        source.contains(&format!(
            "const MAX_COMBINING_GLYPHS: u32 = {MAX_COMBINING_GLYPHS}u;"
        )),
        "WGSL combining-glyph ABI changed without updating build.rs"
    );
    let module = naga::front::wgsl::parse_str(&source)
        .unwrap_or_else(|error| panic!("parse Slug WGSL: {error}"));
    let entry = module
        .entry_points
        .iter()
        .find(|entry| entry.name == ENTRY_POINT && entry.stage == naga::ShaderStage::Compute)
        .unwrap_or_else(|| panic!("WGSL must expose compute entry point {ENTRY_POINT}"));
    assert_eq!(
        entry.workgroup_size,
        [8, 8, 1],
        "shader workgroup ABI changed"
    );

    let mut validator = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    );
    let info = validator
        .validate(&module)
        .unwrap_or_else(|error| panic!("validate Slug WGSL: {error}"));
    let options = naga::back::spv::Options {
        lang_version: (1, 0),
        flags: naga::back::spv::WriterFlags::empty(),
        ..naga::back::spv::Options::default()
    };
    let pipeline = naga::back::spv::PipelineOptions {
        shader_stage: naga::ShaderStage::Compute,
        entry_point: ENTRY_POINT.to_owned(),
    };
    let words = naga::back::spv::write_vec(&module, &info, &options, Some(&pipeline))
        .unwrap_or_else(|error| panic!("emit Slug SPIR-V: {error}"));
    assert_eq!(
        words.first().copied(),
        Some(0x0723_0203),
        "invalid SPIR-V magic"
    );

    let source_hash = fnv1a64(source.as_bytes());
    let mut generated = String::new();
    writeln!(
        generated,
        "pub(crate) const GPU_SLUG_SHADER_ENTRY: &str = {ENTRY_POINT:?};"
    )
    .expect("write shader entry");
    writeln!(
        generated,
        "pub(crate) const GPU_SLUG_SHADER_CELL_WORDS: usize = {CELL_WORDS};"
    )
    .expect("write cell-word ABI");
    writeln!(
        generated,
        "pub(crate) const GPU_SLUG_SHADER_MAX_COMBINING_GLYPHS: usize = {MAX_COMBINING_GLYPHS};"
    )
    .expect("write combining-glyph ABI");
    writeln!(
        generated,
        "pub(crate) const GPU_SLUG_SHADER_SOURCE_FNV1A64: u64 = {};",
        readable_hex_u64(source_hash)
    )
    .expect("write shader identity");
    writeln!(
        generated,
        "pub(crate) const GPU_SLUG_SHADER_WORDS: &[u32] = &["
    )
    .expect("write shader words header");
    for chunk in words.chunks(8) {
        generated.push_str("    ");
        for word in chunk {
            write!(generated, "{}, ", readable_hex_u32(*word)).expect("write shader word");
        }
        generated.push('\n');
    }
    generated.push_str("];\n");
    let output =
        PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR")).join("gpu_slug_shader.rs");
    fs::write(output, generated).expect("write generated Slug SPIR-V");
}

/// Compile the GPU demo compute shader to SPIR-V and emit its frozen module.
fn add_demo_vulkan_shader() {
    use std::fmt::Write as _;
    use std::fs;

    const SHADER_PATH: &str = "shaders/demo_slug.wgsl";
    const ENTRY_POINT: &str = "demo_slug_main";
    let source = fs::read_to_string(SHADER_PATH).expect("read demo Slug WGSL source");
    let module = naga::front::wgsl::parse_str(&source)
        .unwrap_or_else(|error| panic!("parse demo Slug WGSL: {error}"));
    let entry = module
        .entry_points
        .iter()
        .find(|entry| entry.name == ENTRY_POINT && entry.stage == naga::ShaderStage::Compute)
        .unwrap_or_else(|| panic!("demo WGSL must expose compute entry point {ENTRY_POINT}"));
    assert_eq!(
        entry.workgroup_size,
        [8, 8, 1],
        "demo WGSL workgroup ABI changed"
    );
    let mut validator = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    );
    let info = validator
        .validate(&module)
        .unwrap_or_else(|error| panic!("validate demo Slug WGSL: {error}"));
    let options = naga::back::spv::Options {
        lang_version: (1, 0),
        flags: naga::back::spv::WriterFlags::empty(),
        ..naga::back::spv::Options::default()
    };
    let pipeline = naga::back::spv::PipelineOptions {
        shader_stage: naga::ShaderStage::Compute,
        entry_point: ENTRY_POINT.to_owned(),
    };
    let words = naga::back::spv::write_vec(&module, &info, &options, Some(&pipeline))
        .unwrap_or_else(|error| panic!("emit demo Slug SPIR-V: {error}"));
    assert_eq!(
        words.first().copied(),
        Some(0x0723_0203),
        "invalid demo SPIR-V magic"
    );
    let mut generated = String::new();
    writeln!(
        generated,
        "pub(crate) const DEMO_SLUG_SHADER_WORDS: &[u32] = &["
    )
    .expect("write demo shader header");
    for chunk in words.chunks(8) {
        generated.push_str("    ");
        for word in chunk {
            write!(generated, "{}, ", readable_hex_u32(*word)).expect("write demo shader word");
        }
        generated.push('\n');
    }
    generated.push_str("];\n");
    let output =
        PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR")).join("demo_slug_shader.rs");
    fs::write(output, generated).expect("write generated demo Slug SPIR-V");
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn readable_hex_u64(value: u64) -> String {
    format!(
        "0x{:04x}_{:04x}_{:04x}_{:04x}",
        value >> 48,
        (value >> 32) & 0xffff,
        (value >> 16) & 0xffff,
        value & 0xffff
    )
}

fn readable_hex_u32(value: u32) -> String {
    format!("0x{:04x}_{:04x}", value >> 16, value & 0xffff)
}

/// Embeds Windows resources (like application icon) into the executable.
fn add_exe_resources() {
    println!("cargo:rerun-if-changed=resources");

    embed_resource::compile("resources/app.rc", embed_resource::NONE)
        .manifest_required()
        .expect("failed to embed resources");
}

/// In your code you can now access git metadata using
/// ```rust
/// let git_rev = option_env!("GIT_REVISION").unwrap_or("unknown");
/// ```
fn add_git_metadata() {
    add_git_metadata_inputs();

    // Try to get a short git revision; on failure, set to "unknown".
    let rev =
        git_output(&["rev-parse", "--short", "HEAD"]).unwrap_or_else(|| "unknown".to_string());
    let branch = git_output(&["branch", "--show-current"]).unwrap_or_else(|| {
        git_output(&["describe", "--tags", "--exact-match"])
            .unwrap_or_else(|| "detached".to_string())
    });
    let repository = git_output(&["remote", "get-url", "origin"])
        .or_else(|| std::env::var("CARGO_PKG_REPOSITORY").ok())
        .unwrap_or_else(|| "unknown".to_string());
    let dirty = match git_output_allow_empty(&["status", "--short", "--untracked-files=no"]) {
        Some(status) if status.is_empty() => "clean",
        Some(_) => "dirty",
        None => "unknown",
    };

    println!("cargo:rustc-env=GIT_REVISION={rev}");
    println!("cargo:rustc-env=GIT_BRANCH={branch}");
    println!("cargo:rustc-env=GIT_REPOSITORY_URL={repository}");
    println!("cargo:rustc-env=GIT_WORKTREE_STATUS={dirty}");
}

/// Re-run the build script when the current git metadata changes.
fn add_git_metadata_inputs() {
    if let Some(git_config_path) = git_output(&["rev-parse", "--git-path", "config"]) {
        println!("cargo:rerun-if-changed={git_config_path}");
    }

    if let Some(head_path) = git_output(&["rev-parse", "--git-path", "HEAD"]) {
        println!("cargo:rerun-if-changed={head_path}");
    }

    if let Some(index_path) = git_output(&["rev-parse", "--git-path", "index"]) {
        println!("cargo:rerun-if-changed={index_path}");
    }

    if let Some(head_ref) = git_output(&["symbolic-ref", "--quiet", "HEAD"])
        && let Some(head_ref_path) = git_output(&["rev-parse", "--git-path", &head_ref])
    {
        println!("cargo:rerun-if-changed={head_ref_path}");
    }
}

fn git_output(args: &[&str]) -> Option<String> {
    git_output_allow_empty(args).filter(|s| !s.is_empty())
}

fn git_output_allow_empty(args: &[&str]) -> Option<String> {
    Command::new("git")
        .args(args)
        .output()
        .ok()
        .and_then(|o| o.status.success().then_some(o.stdout))
        .and_then(|v| String::from_utf8(v).ok())
        .map(|s| s.trim().to_string())
}

/// Capture build time as a UTC instant so the runtime can render it in the user's local timezone.
fn add_build_timestamp() {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock should be after Unix epoch")
        .as_secs();

    println!("cargo:rustc-env=BUILD_TIMESTAMP_UNIX={timestamp}");
}
