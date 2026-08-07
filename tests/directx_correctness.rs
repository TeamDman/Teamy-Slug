#![cfg(all(feature = "directx", windows))]

use teamy_slug::demo::DemoFrame;
use teamy_slug::demo::compare_frames;
use teamy_slug::demo::render_cpu;
use teamy_slug::directx_slug::DirectXSlugRenderRequest;
use teamy_slug::directx_slug::DirectXSlugRenderer;

#[test]
fn directx_slug_matches_the_cpu_oracle_for_representative_glyphs() {
    let Ok(renderer) = DirectXSlugRenderer::new() else {
        eprintln!("DirectX unavailable; backend correctness skipped");
        return;
    };
    for character in ['g', '/', 'b', 'r', '6'] {
        let request = DirectXSlugRenderRequest {
            character,
            width: 128,
            height: 128,
            font_size_pixels: 128.0,
        };
        let result = renderer
            .render(request)
            .expect("available DirectX device should render the correctness fixture");
        let expected = render_cpu(
            character,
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
            "{character:?}: DirectX/CPU comparison failed: {summary:?}"
        );
    }
}
