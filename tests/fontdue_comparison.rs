use fontdue::Font;
use fontdue::FontSettings;
use teamy_slug::EMBEDDED_FONT;
use teamy_slug::slug::DEFAULT_BAND_SIZE_FONT_UNITS;
use teamy_slug::slug::Point;
use teamy_slug::slug::SlugFont;
use teamy_slug::slug::build_directional_bands;
use teamy_slug::slug::coverage_all_curves;
use teamy_slug::slug::coverage_banded;

#[derive(Debug)]
struct ComparisonStats {
    max_delta: f32,
    mean_delta: f32,
    mismatched_pixels: usize,
    pixels: usize,
}

fn compare_glyph(character: char, font_size_pixels: f32) -> ComparisonStats {
    let fontdue = Font::from_bytes(EMBEDDED_FONT, FontSettings::default())
        .expect("embedded font should be accepted by fontdue");
    let (fontdue_metrics, bitmap) = fontdue.rasterize(character, font_size_pixels);
    let slug_font = SlugFont::embedded().expect("embedded font should be accepted by ttf-parser");
    let geometry = slug_font
        .glyph_geometry(character)
        .expect("fixture glyph should produce geometry");
    let bands = build_directional_bands(
        &geometry.curves,
        geometry.bounds,
        DEFAULT_BAND_SIZE_FONT_UNITS,
    )
    .expect("fixture glyph should build directional bands");
    let scale = font_size_pixels / f32::from(slug_font.metrics().units_per_em);

    let mut max_delta = 0.0_f32;
    let mut total_delta = 0.0_f32;
    let mut mismatched_pixels = 0_usize;
    for row in 0..fontdue_metrics.height {
        for column in 0..fontdue_metrics.width {
            let design_x = (fontdue_metrics.xmin as f32 + column as f32 + 0.5) / scale;
            let design_y =
                (fontdue_metrics.ymin as f32 + fontdue_metrics.height as f32 - row as f32 - 0.5)
                    / scale;
            let oracle_coverage = coverage_all_curves(
                &geometry.curves,
                geometry.bounds,
                Point::new(design_x, design_y),
                scale,
            )
            .expect("Slug coverage should evaluate");
            let slug_coverage = coverage_banded(
                &geometry.curves,
                &bands,
                Point::new(design_x, design_y),
                scale,
            )
            .expect("banded Slug coverage should evaluate");
            assert!(
                (slug_coverage - oracle_coverage).abs() <= 0.000_1,
                "banded coverage diverged from the independent oracle at ({column}, {row})"
            );
            let fontdue_coverage = f32::from(bitmap[row * fontdue_metrics.width + column]) / 255.0;
            let delta = (slug_coverage - fontdue_coverage).abs();
            max_delta = max_delta.max(delta);
            total_delta += delta;
            mismatched_pixels += usize::from(delta > 0.2);
        }
    }

    let pixels = bitmap.len();
    ComparisonStats {
        max_delta,
        mean_delta: total_delta / pixels.max(1) as f32,
        mismatched_pixels,
        pixels,
    }
}

#[test]
fn slug_coverage_is_comparable_to_fontdue_for_representative_glyphs() {
    for character in ['g', '/', 'b', 'r', '6'] {
        for font_size_pixels in [64.0, 128.0] {
            let stats = compare_glyph(character, font_size_pixels);
            println!("{character:?} at {font_size_pixels}px: {stats:?}");
            assert!(stats.pixels > 0);
            assert!(stats.mean_delta <= 0.06, "{character:?}: {stats:?}");
            assert!(
                stats.mismatched_pixels * 10 <= stats.pixels,
                "{character:?}: {stats:?}"
            );
            assert!(stats.max_delta <= 1.0, "{character:?}: {stats:?}");
        }
    }
}

#[test]
fn banded_coverage_matches_the_all_curves_oracle_on_the_demo_grid() {
    let font = SlugFont::embedded().expect("embedded font should be accepted by ttf-parser");
    for character in ['g', '/', 'b', 'r', '6'] {
        let geometry = font
            .glyph_geometry(character)
            .expect("fixture glyph should produce geometry");
        let bands = build_directional_bands(
            &geometry.curves,
            geometry.bounds,
            DEFAULT_BAND_SIZE_FONT_UNITS,
        )
        .expect("fixture glyph should build directional bands");
        let scale = 128.0 / f32::from(font.metrics().units_per_em);
        let centered_offset = ((128.0 - geometry.advance * scale) * 0.5).max(0.0);
        let mut max_delta = 0.0_f32;
        let mut mismatched_pixels = 0_usize;
        for row in 0..128_u32 {
            for column in 0..128_u32 {
                let sample = Point::new(
                    (column as f32 + 0.5 - centered_offset) / scale,
                    font.metrics().ascender - (row as f32 + 0.5) / scale,
                );
                let all_curves =
                    coverage_all_curves(&geometry.curves, geometry.bounds, sample, scale)
                        .expect("all-curves coverage should evaluate");
                let banded = coverage_banded(&geometry.curves, &bands, sample, scale)
                    .expect("banded coverage should evaluate");
                let delta = (all_curves - banded).abs();
                max_delta = max_delta.max(delta);
                mismatched_pixels += usize::from(delta > 0.0001);
            }
        }
        println!("{character:?}: banded demo-grid max={max_delta}, mismatched={mismatched_pixels}");
        assert!(max_delta <= 0.0001, "{character:?}: max delta {max_delta}");
    }
}
