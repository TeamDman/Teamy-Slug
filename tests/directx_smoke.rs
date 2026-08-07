#![cfg(all(feature = "directx", windows))]

use teamy_slug::directx_slug::DirectXAvailability;
use teamy_slug::directx_slug::DirectXSlugRenderRequest;
use teamy_slug::directx_slug::DirectXSlugRenderer;

#[test]
fn probe_reports_hardware_directx_without_a_window() {
    match DirectXSlugRenderer::probe() {
        DirectXAvailability::Available(facts) => {
            assert!(!facts.adapter_name.is_empty());
            assert!(!facts.software);
        }
        DirectXAvailability::Unavailable(message) => {
            assert!(!message.is_empty());
            eprintln!("DirectX unavailable; smoke render skipped: {message}");
        }
    }
}

#[test]
fn available_directx_device_renders_a_real_slug_image() {
    let Ok(renderer) = DirectXSlugRenderer::new() else {
        eprintln!("DirectX unavailable; real-device smoke render skipped");
        return;
    };
    let result = renderer
        .render(DirectXSlugRenderRequest::default())
        .expect("available DirectX device should render the default glyph");
    assert_eq!(result.width, 256);
    assert_eq!(result.height, 256);
    assert_eq!(result.rgba.len(), 256 * 256 * 4);
    assert!(
        result.rgba.chunks_exact(4).any(|pixel| pixel[0] > 0),
        "Slug shader should write visible glyph pixels"
    );
}
