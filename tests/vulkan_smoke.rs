#![cfg(feature = "vulkan")]

use teamy_slug::vulkan_offscreen::VulkanOffscreenAvailability;
use teamy_slug::vulkan_slug::VulkanSlugRenderRequest;
use teamy_slug::vulkan_slug::VulkanSlugRenderer;

#[test]
fn probe_reports_availability_without_a_window() {
    match VulkanSlugRenderer::probe() {
        VulkanOffscreenAvailability::Available(facts) => {
            assert!(!facts.device_name.is_empty());
            assert!(facts.enabled_instance_extensions.is_empty());
            assert!(facts.enabled_device_extensions.is_empty());
        }
        VulkanOffscreenAvailability::Unavailable(unavailable) => {
            assert!(!unavailable.message.is_empty());
            eprintln!("Vulkan unavailable; smoke render skipped: {unavailable:?}");
        }
    }
}

#[test]
fn available_vulkan_device_renders_a_real_slug_image() {
    let Ok(renderer) = VulkanSlugRenderer::new() else {
        eprintln!("Vulkan unavailable; real-device smoke render skipped");
        return;
    };
    let result = renderer
        .render(VulkanSlugRenderRequest::default())
        .expect("available Vulkan device should render the default glyph");
    assert_eq!(result.width, 256);
    assert_eq!(result.height, 256);
    assert_eq!(result.rgba.len(), 256 * 256 * 4);
    assert!(
        result.rgba.chunks_exact(4).any(|pixel| pixel[0] > 0),
        "Slug shader should write visible glyph pixels"
    );
}
