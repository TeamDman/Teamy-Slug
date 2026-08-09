#![cfg(all(feature = "directx", windows))]

use teamy_slug::demo::DemoFrame;
use teamy_slug::demo::compare_frames;
use teamy_slug::demo::render_cpu;
use teamy_slug::directx_slug::DirectXSlugRenderRequest;
use teamy_slug::directx_slug::DirectXSlugRenderer;
use teamy_slug::gpu_verification::GPU_VERIFICATION_FIXTURES;
use teamy_slug::gpu_verification::verify_gpu_frame;

#[test]
fn directx_slug_matches_the_cpu_oracle_for_representative_glyphs() {
    let Ok(renderer) = DirectXSlugRenderer::new() else {
        eprintln!("DirectX unavailable; backend correctness skipped");
        return;
    };
    for fixture in GPU_VERIFICATION_FIXTURES {
        let request = DirectXSlugRenderRequest {
            character: fixture.character,
            width: fixture.width,
            height: fixture.height,
            font_size_pixels: fixture.font_size_pixels,
        };
        let result = renderer
            .render(request)
            .expect("available DirectX device should render the correctness fixture");
        let expected = render_cpu(
            fixture.character,
            request.width,
            request.height,
            request.font_size_pixels,
        )
        .expect("CPU oracle should render the correctness fixture");
        let actual = DemoFrame {
            width: result.width,
            height: result.height,
            rgba: result.rgba,
        };
        let summary = compare_frames(&expected, &actual).expect("frames should be comparable");
        assert!(
            summary.mean_delta <= 0.01
                && summary.mismatched_pixels.saturating_mul(100) <= summary.pixels,
            "{:?}: DirectX/CPU comparison failed: {summary:?}",
            fixture.character
        );
        let verification = verify_gpu_frame(*fixture, &actual)
            .expect("fontdue oracle should render the correctness fixture");
        assert_eq!(verification.resolved_character, result.resolved_character);
        assert!(
            verification.passed,
            "{:?}: DirectX/fontdue comparison failed: {:?}",
            fixture.character, verification.summary
        );
    }
}
