// GPU-only perspective demo pass. The output is a swapchain-sized storage
// image; the host only performs a GPU image copy into the present image.

struct U32Buffer {
    words: array<u32>,
}

struct CurveBuffer {
    records: array<vec4<f32>>,
}

struct DemoParams {
    p: array<vec4<f32>, 8>,
}

@group(0) @binding(0)
var output_image: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(1)
var<storage, read> glyphs: U32Buffer;
@group(0) @binding(2)
var<storage, read> curves: CurveBuffer;
@group(0) @binding(3)
var<storage, read> bands: U32Buffer;
@group(0) @binding(4)
var<uniform> params: DemoParams;

const GLYPH_WORDS: u32 = 16u;
const BAND_HEADER_WORDS: u32 = 4u;
const COVERAGE_EPSILON: f32 = 0.0000152587890625;
const QUADRATIC_LINEAR_EPSILON: f32 = 0.015625;

struct CurvePoints {
    p0: vec2<f32>,
    p1: vec2<f32>,
    p2: vec2<f32>,
}

fn saturate(value: f32) -> f32 {
    return clamp(value, 0.0, 1.0);
}

fn quadratic_value(first: f32, control: f32, last: f32, t: f32) -> f32 {
    let inverse = 1.0 - t;
    return inverse * inverse * first + 2.0 * inverse * t * control + t * t * last;
}

fn quadratic_derivative(first: f32, control: f32, last: f32, t: f32) -> f32 {
    return 2.0 * ((1.0 - t) * (control - first) + t * (last - control));
}

fn quadratic_roots(first: f32, control: f32, last: f32) -> vec3<f32> {
    let a = first - 2.0 * control + last;
    let b = 2.0 * (control - first);
    let c = first;
    if (abs(a) <= QUADRATIC_LINEAR_EPSILON) {
        if (abs(b) <= COVERAGE_EPSILON) {
            return vec3<f32>(0.0, 0.0, 0.0);
        }
        let root = -c / b;
        if (root >= 0.0 && root < 1.0) {
            return vec3<f32>(root, 0.0, 1.0);
        }
        return vec3<f32>(0.0, 0.0, 0.0);
    }
    let discriminant = b * b - 4.0 * a * c;
    if (discriminant < 0.0) {
        return vec3<f32>(0.0, 0.0, 0.0);
    }
    let root_discriminant = sqrt(max(discriminant, 0.0));
    var first_root = (-b - root_discriminant) / (2.0 * a);
    var second_root = (-b + root_discriminant) / (2.0 * a);
    if (first_root > second_root) {
        let temporary = first_root;
        first_root = second_root;
        second_root = temporary;
    }
    var count = 0.0;
    var output_first = 0.0;
    var output_second = 0.0;
    if (first_root >= 0.0 && first_root < 1.0) {
        output_first = first_root;
        count = 1.0;
    }
    if (second_root >= 0.0 && second_root < 1.0 &&
        (count == 0.0 || abs(second_root - output_first) > COVERAGE_EPSILON)) {
        if (count == 0.0) {
            output_first = second_root;
        } else {
            output_second = second_root;
        }
        count = count + 1.0;
    }
    return vec3<f32>(output_first, output_second, count);
}

fn curve_points(index: u32) -> CurvePoints {
    let first = curves.records[index * 2u];
    let second = curves.records[index * 2u + 1u];
    return CurvePoints(first.xy, first.zw, second.xy);
}

fn directional_sample(distance: f32, left_ray: bool) -> f32 {
    if (left_ray) {
        return saturate(0.5 - distance);
    }
    return saturate(distance + 0.5);
}

fn horizontal_sample(points: CurvePoints, sample: vec2<f32>, scale: f32, left_ray: bool) -> vec2<f32> {
    let offset = vec2<f32>(0.0, COVERAGE_EPSILON);
    let p0 = points.p0 - sample + offset;
    let p1 = points.p1 - sample + offset;
    let p2 = points.p2 - sample + offset;
    let roots = quadratic_roots(p0.y, p1.y, p2.y);
    var result = vec2<f32>(0.0, 0.0);
    var index = 0u;
    while (index < u32(roots.z)) {
        let root = select(roots.y, roots.x, index == 0u);
        let derivative = quadratic_derivative(p0.y, p1.y, p2.y, root);
        if (abs(derivative) > COVERAGE_EPSILON) {
            let distance = quadratic_value(p0.x, p1.x, p2.x, root) * scale;
            let direction_sign = select(sign(derivative), -sign(derivative), left_ray);
            result.x = result.x + direction_sign * directional_sample(distance, left_ray);
            result.y = max(result.y, saturate(1.0 - abs(distance) * 2.0));
        }
        index = index + 1u;
    }
    return result;
}

fn vertical_sample(points: CurvePoints, sample: vec2<f32>, scale: f32, left_ray: bool) -> vec2<f32> {
    let p0 = points.p0 - sample;
    let p1 = points.p1 - sample;
    let p2 = points.p2 - sample;
    let roots = quadratic_roots(p0.x, p1.x, p2.x);
    var result = vec2<f32>(0.0, 0.0);
    var index = 0u;
    while (index < u32(roots.z)) {
        let root = select(roots.y, roots.x, index == 0u);
        let derivative = quadratic_derivative(p0.x, p1.x, p2.x, root);
        if (abs(derivative) > COVERAGE_EPSILON) {
            let distance = quadratic_value(p0.y, p1.y, p2.y, root) * scale;
            let direction_sign = select(sign(derivative), -sign(derivative), left_ray);
            result.x = result.x + direction_sign * directional_sample(distance, left_ray);
            result.y = max(result.y, saturate(1.0 - abs(distance) * 2.0));
        }
        index = index + 1u;
    }
    return result;
}

fn band_index(coordinate: f32, scale: f32, offset: f32, count: u32) -> u32 {
    return u32(clamp(floor(coordinate * scale + offset), 0.0, f32(max(count, 1u) - 1u)));
}

fn coverage_single(glyph_index: u32, sample: vec2<f32>, scale: f32) -> f32 {
    let glyph_base = glyph_index * GLYPH_WORDS;
    let curve_start = glyphs.words[glyph_base];
    let curve_count = glyphs.words[glyph_base + 1u];
    if (curve_count == 0u) {
        return 0.0;
    }
    let band_start = glyphs.words[glyph_base + 2u];
    let horizontal_count = glyphs.words[glyph_base + 3u];
    let vertical_count = glyphs.words[glyph_base + 4u];
    let x_scale = bitcast<f32>(glyphs.words[glyph_base + 12u]);
    let y_scale = bitcast<f32>(glyphs.words[glyph_base + 13u]);
    let x_offset = bitcast<f32>(glyphs.words[glyph_base + 14u]);
    let y_offset = bitcast<f32>(glyphs.words[glyph_base + 15u]);

    let horizontal_band = band_index(sample.y, y_scale, y_offset, horizontal_count);
    let horizontal_header = band_start + horizontal_band * BAND_HEADER_WORDS;
    let horizontal_split = bitcast<f32>(bands.words[horizontal_header + 3u]);
    let horizontal_left = sample.x < horizontal_split;
    // Bands choose the ray direction. Keep the coverage path identical to the
    // tested oracle by evaluating every contour member; the directional lists
    // are an optional pruning optimization, not part of this demo contract.
    var x_coverage = 0.0;
    var x_weight = 0.0;
    var index = 0u;
    while (index < curve_count) {
        let contribution = horizontal_sample(curve_points(curve_start + index), sample, scale, horizontal_left);
        x_coverage = x_coverage + contribution.x;
        x_weight = max(x_weight, contribution.y);
        index = index + 1u;
    }

    let vertical_band = band_index(sample.x, x_scale, x_offset, vertical_count);
    let vertical_header = band_start + (horizontal_count + vertical_band) * BAND_HEADER_WORDS;
    let vertical_split = bitcast<f32>(bands.words[vertical_header + 3u]);
    let vertical_left = sample.y < vertical_split;
    var y_coverage = 0.0;
    var y_weight = 0.0;
    index = 0u;
    while (index < curve_count) {
        let contribution = vertical_sample(curve_points(curve_start + index), sample, scale, vertical_left);
        y_coverage = y_coverage + contribution.x;
        y_weight = max(y_weight, contribution.y);
        index = index + 1u;
    }
    let weighted = abs((x_coverage * x_weight + y_coverage * y_weight) /
        max(x_weight + y_weight, COVERAGE_EPSILON));
    return saturate(max(weighted, min(abs(x_coverage), abs(y_coverage))));
}

fn glyph_coverage(glyph_index: u32, sample: vec2<f32>, scale: f32) -> f32 {
    let step = 0.25 / max(scale, COVERAGE_EPSILON);
    return (
        coverage_single(glyph_index, sample + vec2<f32>(-step, -step), scale) +
        coverage_single(glyph_index, sample + vec2<f32>( step, -step), scale) +
        coverage_single(glyph_index, sample + vec2<f32>(-step,  step), scale) +
        coverage_single(glyph_index, sample + vec2<f32>( step,  step), scale)
    ) * 0.25;
}

fn wall_coverage_scale(
    camera_position: vec3<f32>,
    forward: vec3<f32>,
    right: vec3<f32>,
    up: vec3<f32>,
    screen: vec2<f32>,
    resolution: vec4<f32>,
    wall_z: f32,
    text_scale: f32,
    wall_point: vec3<f32>,
) -> f32 {
    let screen_step = vec2<f32>(2.0 / resolution.x, 2.0 / resolution.y);
    let ray_x = normalize(forward + right * ((screen.x + screen_step.x) * resolution.z * resolution.w) + up * (screen.y * resolution.w));
    let ray_y = normalize(forward + right * (screen.x * resolution.z * resolution.w) + up * ((screen.y - screen_step.y) * resolution.w));
    let x_distance = (wall_z - camera_position.z) / ray_x.z;
    let y_distance = (wall_z - camera_position.z) / ray_y.z;
    let x_point = camera_position + ray_x * x_distance;
    let y_point = camera_position + ray_y * y_distance;
    let world_per_pixel = max((length(x_point - wall_point) + length(y_point - wall_point)) * 0.5, COVERAGE_EPSILON);
    return text_scale / world_per_pixel;
}

fn scene_color(pixel: vec2<u32>) -> vec4<f32> {
    let resolution = params.p[0];
    let camera_position = params.p[1].xyz;
    let forward = params.p[2].xyz;
    let right = params.p[3].xyz;
    let up = params.p[4].xyz;
    let wall = params.p[5];
    let text = params.p[6];
    let font = params.p[7];
    let normalized = (vec2<f32>(pixel) + vec2<f32>(0.5, 0.5)) / resolution.xy;
    let screen = vec2<f32>(normalized.x * 2.0 - 1.0, 1.0 - normalized.y * 2.0);
    let ray = normalize(forward + right * (screen.x * resolution.z * resolution.w) + up * (screen.y * resolution.w));
    var color = vec3<f32>(0.006 + normalized.x * 0.008, 0.012 + (1.0 - normalized.y) * 0.014, 0.032 + (1.0 - normalized.y) * 0.025);

    if (abs(ray.y) > 0.0001) {
        let floor_distance = (wall.w - camera_position.y) / ray.y;
        if (floor_distance > 0.0) {
            let floor_point = camera_position + ray * floor_distance;
            if (floor_point.z > wall.z - 0.1 && floor_point.z < wall.z + 24.0 && abs(floor_point.x) < 14.0) {
                let grid_x = abs(fract(floor_point.x) - 0.5);
                let grid_z = abs(fract(floor_point.z) - 0.5);
                if (min(grid_x, grid_z) < 0.018) {
                    color = vec3<f32>(0.045, 0.075, 0.12);
                } else {
                    color = vec3<f32>(0.012, 0.018, 0.035);
                }
            }
        }
    }

    if (abs(ray.z) > 0.0001) {
        let wall_distance = (wall.z - camera_position.z) / ray.z;
        if (wall_distance > 0.0) {
            let wall_point = camera_position + ray * wall_distance;
            if (abs(wall_point.x) <= wall.x * 0.5 && abs(wall_point.y) <= wall.y * 0.5) {
                color = vec3<f32>(0.018, 0.038, 0.075);
                let edge = min(min(wall.x * 0.5 - abs(wall_point.x), wall.y * 0.5 - abs(wall_point.y)), 1.0);
                if (edge < 0.055) {
                    color = vec3<f32>(0.035, 0.12, 0.25);
                }
                let slot = floor((wall_point.x - text.x) / text.y);
                if (slot >= 0.0 && slot < 4.0) {
                    let glyph_index = u32(slot);
                    let cell_left = text.x + slot * text.y;
                    let glyph_base = glyph_index * GLYPH_WORDS;
                    let advance = bitcast<f32>(glyphs.words[glyph_base + 7u]);
                    let origin = cell_left + max((text.y - advance * text.z) * 0.5, 0.0);
                    let sample = vec2<f32>((wall_point.x - origin) / text.z, wall_point.y / text.z + text.w);
                    let coverage_scale = wall_coverage_scale(
                        camera_position,
                        forward,
                        right,
                        up,
                        screen,
                        resolution,
                        wall.z,
                        text.z,
                        wall_point,
                    );
                    let coverage = glyph_coverage(glyph_index, sample, coverage_scale);
                    color = mix(color, vec3<f32>(0.12, 0.52, 1.0), coverage);
                }
            }
        }
    }
    return vec4<f32>(color, 1.0);
}

@compute @workgroup_size(8, 8, 1)
fn demo_slug_main(@builtin(global_invocation_id) invocation: vec3<u32>) {
    let resolution = vec2<u32>(u32(params.p[0].x), u32(params.p[0].y));
    if (invocation.x >= resolution.x || invocation.y >= resolution.y) {
        return;
    }
    textureStore(output_image, vec2<i32>(invocation.xy), scene_color(invocation.xy));
}
