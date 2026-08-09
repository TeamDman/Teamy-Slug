// GPU-only perspective demo pass. The host presents a GPU copy of Output.

StructuredBuffer<uint> Glyphs : register(t0);
StructuredBuffer<float4> Curves : register(t1);
StructuredBuffer<uint> Bands : register(t2);
RWTexture2D<float4> Output : register(u0);

cbuffer DemoParams : register(b0) {
    float4 P[8];
};

static const uint GLYPH_WORDS = 16u;
static const uint BAND_HEADER_WORDS = 4u;
static const float COVERAGE_EPSILON = 0.0000152587890625;
static const float QUADRATIC_LINEAR_EPSILON = 0.015625;

struct CurvePoints { float2 p0; float2 p1; float2 p2; };

float Saturate(float value) { return clamp(value, 0.0, 1.0); }
float QuadraticValue(float first, float control, float last, float t) {
    float inverse = 1.0 - t;
    return inverse * inverse * first + 2.0 * inverse * t * control + t * t * last;
}
float QuadraticDerivative(float first, float control, float last, float t) {
    return 2.0 * ((1.0 - t) * (control - first) + t * (last - control));
}
float3 QuadraticRoots(float first, float control, float last) {
    float a = first - 2.0 * control + last;
    float b = 2.0 * (control - first);
    float c = first;
    if (abs(a) <= QUADRATIC_LINEAR_EPSILON) {
        if (abs(b) <= COVERAGE_EPSILON) return float3(0.0, 0.0, 0.0);
        float root = -c / b;
        return root >= 0.0 && root < 1.0 ? float3(root, 0.0, 1.0) : float3(0.0, 0.0, 0.0);
    }
    float discriminant = b * b - 4.0 * a * c;
    if (discriminant < 0.0) return float3(0.0, 0.0, 0.0);
    float root_discriminant = sqrt(max(discriminant, 0.0));
    float first_root = (-b - root_discriminant) / (2.0 * a);
    float second_root = (-b + root_discriminant) / (2.0 * a);
    if (first_root > second_root) { float temporary = first_root; first_root = second_root; second_root = temporary; }
    float count = 0.0; float output_first = 0.0; float output_second = 0.0;
    if (first_root >= 0.0 && first_root < 1.0) { output_first = first_root; count = 1.0; }
    if (second_root >= 0.0 && second_root < 1.0 && (count == 0.0 || abs(second_root - output_first) > COVERAGE_EPSILON)) {
        if (count == 0.0) output_first = second_root; else output_second = second_root;
        count += 1.0;
    }
    return float3(output_first, output_second, count);
}
CurvePoints CurveAt(uint index) {
    float4 first = Curves[index * 2u]; float4 second = Curves[index * 2u + 1u];
    CurvePoints result; result.p0 = first.xy; result.p1 = first.zw; result.p2 = second.xy; return result;
}
float DirectionalSample(float distance, bool left_ray) { return left_ray ? Saturate(0.5 - distance) : Saturate(distance + 0.5); }
float2 HorizontalSample(CurvePoints points, float2 sample, float scale, bool left_ray) {
    float2 offset = float2(0.0, COVERAGE_EPSILON); float2 p0 = points.p0 - sample + offset; float2 p1 = points.p1 - sample + offset; float2 p2 = points.p2 - sample + offset;
    float3 roots = QuadraticRoots(p0.y, p1.y, p2.y); float2 result = 0.0;
    for (uint index = 0; index < (uint)roots.z; ++index) {
        float root = index == 0u ? roots.x : roots.y; float derivative = QuadraticDerivative(p0.y, p1.y, p2.y, root);
        if (abs(derivative) > COVERAGE_EPSILON) { float distance = QuadraticValue(p0.x, p1.x, p2.x, root) * scale; float direction = left_ray ? -sign(derivative) : sign(derivative); result.x += direction * DirectionalSample(distance, left_ray); result.y = max(result.y, Saturate(1.0 - abs(distance) * 2.0)); }
    }
    return result;
}
float2 VerticalSample(CurvePoints points, float2 sample, float scale, bool left_ray) {
    float2 p0 = points.p0 - sample; float2 p1 = points.p1 - sample; float2 p2 = points.p2 - sample; float3 roots = QuadraticRoots(p0.x, p1.x, p2.x); float2 result = 0.0;
    for (uint index = 0; index < (uint)roots.z; ++index) {
        float root = index == 0u ? roots.x : roots.y; float derivative = QuadraticDerivative(p0.x, p1.x, p2.x, root);
        if (abs(derivative) > COVERAGE_EPSILON) { float distance = QuadraticValue(p0.y, p1.y, p2.y, root) * scale; float direction = left_ray ? -sign(derivative) : sign(derivative); result.x += direction * DirectionalSample(distance, left_ray); result.y = max(result.y, Saturate(1.0 - abs(distance) * 2.0)); }
    }
    return result;
}
uint BandIndex(float coordinate, float scale, float offset, uint count) { return (uint)clamp(floor(coordinate * scale + offset), 0.0, (float)(max(count, 1u) - 1u)); }
float CoverageSingle(uint glyph_index, float2 sample, float scale) {
    uint glyph_base = glyph_index * GLYPH_WORDS; uint curve_start = Glyphs[glyph_base]; uint curve_count = Glyphs[glyph_base + 1u]; if (curve_count == 0u) return 0.0;
    uint band_start = Glyphs[glyph_base + 2u]; uint horizontal_count = Glyphs[glyph_base + 3u]; uint vertical_count = Glyphs[glyph_base + 4u];
    float x_scale = asfloat(Glyphs[glyph_base + 12u]); float y_scale = asfloat(Glyphs[glyph_base + 13u]); float x_offset = asfloat(Glyphs[glyph_base + 14u]); float y_offset = asfloat(Glyphs[glyph_base + 15u]);
    uint horizontal_header = band_start + BandIndex(sample.y, y_scale, y_offset, horizontal_count) * BAND_HEADER_WORDS; float horizontal_split = asfloat(Bands[horizontal_header + 3u]); bool horizontal_left = sample.x < horizontal_split;
    // Bands choose the ray direction. Keep the coverage path identical to the tested oracle by evaluating every contour member; the directional lists are an optional pruning optimization, not part of this demo contract.
    float x_coverage = 0.0; float x_weight = 0.0;
    for (uint index = 0; index < curve_count; ++index) { float2 contribution = HorizontalSample(CurveAt(curve_start + index), sample, scale, horizontal_left); x_coverage += contribution.x; x_weight = max(x_weight, contribution.y); }
    uint vertical_header = band_start + (horizontal_count + BandIndex(sample.x, x_scale, x_offset, vertical_count)) * BAND_HEADER_WORDS; float vertical_split = asfloat(Bands[vertical_header + 3u]); bool vertical_left = sample.y < vertical_split;
    float y_coverage = 0.0; float y_weight = 0.0;
    for (uint index = 0; index < curve_count; ++index) { float2 contribution = VerticalSample(CurveAt(curve_start + index), sample, scale, vertical_left); y_coverage += contribution.x; y_weight = max(y_weight, contribution.y); }
    float weighted = abs((x_coverage * x_weight + y_coverage * y_weight) / max(x_weight + y_weight, COVERAGE_EPSILON)); return Saturate(max(weighted, min(abs(x_coverage), abs(y_coverage))));
}
float GlyphCoverage(uint glyph_index, float2 sample, float scale) {
    float step = 0.25 / max(scale, COVERAGE_EPSILON);
    return 0.25 * (CoverageSingle(glyph_index, sample + float2(-step, -step), scale) + CoverageSingle(glyph_index, sample + float2(step, -step), scale) + CoverageSingle(glyph_index, sample + float2(-step, step), scale) + CoverageSingle(glyph_index, sample + float2(step, step), scale));
}
float WallCoverageScale(float3 camera_position, float3 forward, float3 right, float3 up, float2 screen, float4 resolution, float wall_z, float text_scale, float3 wall_point) {
    float2 screen_step = float2(2.0 / resolution.x, 2.0 / resolution.y);
    float3 ray_x = normalize(forward + right * ((screen.x + screen_step.x) * resolution.z * resolution.w) + up * (screen.y * resolution.w));
    float3 ray_y = normalize(forward + right * (screen.x * resolution.z * resolution.w) + up * ((screen.y - screen_step.y) * resolution.w));
    float x_distance = (wall_z - camera_position.z) / ray_x.z;
    float y_distance = (wall_z - camera_position.z) / ray_y.z;
    float3 x_point = camera_position + ray_x * x_distance;
    float3 y_point = camera_position + ray_y * y_distance;
    float world_per_pixel = max((length(x_point - wall_point) + length(y_point - wall_point)) * 0.5, COVERAGE_EPSILON);
    return text_scale / world_per_pixel;
}
float4 SceneColor(uint2 pixel) {
    float4 resolution = P[0]; float3 camera_position = P[1].xyz; float3 forward = P[2].xyz; float3 right = P[3].xyz; float3 up = P[4].xyz; float4 wall = P[5]; float4 text = P[6];
    float2 normalized = (float2(pixel) + 0.5) / resolution.xy; float2 screen = float2(normalized.x * 2.0 - 1.0, 1.0 - normalized.y * 2.0); float3 ray = normalize(forward + right * (screen.x * resolution.z * resolution.w) + up * (screen.y * resolution.w));
    float3 color = float3(0.006 + normalized.x * 0.008, 0.012 + (1.0 - normalized.y) * 0.014, 0.032 + (1.0 - normalized.y) * 0.025);
    if (abs(ray.y) > 0.0001) { float floor_distance = (wall.w - camera_position.y) / ray.y; if (floor_distance > 0.0) { float3 floor_point = camera_position + ray * floor_distance; if (floor_point.z > wall.z - 0.1 && floor_point.z < wall.z + 24.0 && abs(floor_point.x) < 14.0) { float grid_x = abs(frac(floor_point.x) - 0.5); float grid_z = abs(frac(floor_point.z) - 0.5); color = min(grid_x, grid_z) < 0.018 ? float3(0.045, 0.075, 0.12) : float3(0.012, 0.018, 0.035); } } }
    if (abs(ray.z) > 0.0001) { float wall_distance = (wall.z - camera_position.z) / ray.z; if (wall_distance > 0.0) { float3 wall_point = camera_position + ray * wall_distance; if (abs(wall_point.x) <= wall.x * 0.5 && abs(wall_point.y) <= wall.y * 0.5) { color = float3(0.018, 0.038, 0.075); float edge = min(min(wall.x * 0.5 - abs(wall_point.x), wall.y * 0.5 - abs(wall_point.y)), 1.0); if (edge < 0.055) color = float3(0.035, 0.12, 0.25); float slot_float = floor((wall_point.x - text.x) / text.y); if (slot_float >= 0.0 && slot_float < 4.0) { uint slot = (uint)slot_float; uint glyph_base = slot * GLYPH_WORDS; float advance = asfloat(Glyphs[glyph_base + 7u]); float cell_left = text.x + slot_float * text.y; float origin = cell_left + max((text.y - advance * text.z) * 0.5, 0.0); float2 sample = float2((wall_point.x - origin) / text.z, wall_point.y / text.z + text.w); float coverage_scale = WallCoverageScale(camera_position, forward, right, up, screen, resolution, wall.z, text.z, wall_point); float coverage = GlyphCoverage(slot, sample, coverage_scale); color = lerp(color, float3(0.12, 0.52, 1.0), coverage); } } } }
    return float4(color, 1.0);
}
[numthreads(8, 8, 1)]
void CSMain(uint3 id : SV_DispatchThreadID) {
    uint2 resolution = (uint2)P[0].xy; if (id.x >= resolution.x || id.y >= resolution.y) return; Output[id.xy] = SceneColor(id.xy);
}
