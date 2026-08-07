// Teamy-Slug Direct3D 12 compute demonstration.
//
// The curve records, glyph metadata, directional headers, and coverage math
// intentionally mirror shaders/gpu_slug.wgsl. The output is a packed RGBA8
// buffer so the offscreen readback is independent of texture row-layout rules.

StructuredBuffer<uint> Glyphs : register(t0);
StructuredBuffer<float4> Curves : register(t1);
StructuredBuffer<uint> Bands : register(t2);
RWStructuredBuffer<uint> OutputPixels : register(u0);

cbuffer Params : register(b0) {
    uint Width;
    uint Height;
    float Scale;
    float Ascender;
    float CenteredOffset;
    float Padding0;
    float Padding1;
    float Padding2;
};

static const float COVERAGE_EPSILON = 0.0000152587890625;
static const uint BAND_HEADER_WORDS = 4;

struct CurvePoints {
    float2 p0;
    float2 p1;
    float2 p2;
};

struct Accumulator {
    float xCoverage;
    float yCoverage;
    float xWeight;
    float yWeight;
};

float Saturate(float value) {
    return clamp(value, 0.0, 1.0);
}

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
    if (abs(a) <= COVERAGE_EPSILON) {
        if (abs(b) <= COVERAGE_EPSILON) {
            return float3(0.0, 0.0, 0.0);
        }
        float root = -c / b;
        return root >= 0.0 && root < 1.0 ? float3(root, 0.0, 1.0) : float3(0.0, 0.0, 0.0);
    }
    float discriminant = b * b - 4.0 * a * c;
    if (discriminant < 0.0) {
        return float3(0.0, 0.0, 0.0);
    }
    float rootDiscriminant = sqrt(max(discriminant, 0.0));
    float firstRoot = (-b - rootDiscriminant) / (2.0 * a);
    float secondRoot = (-b + rootDiscriminant) / (2.0 * a);
    if (firstRoot > secondRoot) {
        float temporary = firstRoot;
        firstRoot = secondRoot;
        secondRoot = temporary;
    }
    float count = 0.0;
    float outputFirst = 0.0;
    float outputSecond = 0.0;
    if (firstRoot >= 0.0 && firstRoot < 1.0) {
        outputFirst = firstRoot;
        count = 1.0;
    }
    if (secondRoot >= 0.0 && secondRoot < 1.0 &&
        (count == 0.0 || abs(secondRoot - outputFirst) > COVERAGE_EPSILON)) {
        if (count == 0.0) {
            outputFirst = secondRoot;
        } else {
            outputSecond = secondRoot;
        }
        count += 1.0;
    }
    return float3(outputFirst, outputSecond, count);
}

CurvePoints CurveAt(uint index) {
    float4 first = Curves[index * 2u];
    float4 second = Curves[index * 2u + 1u];
    CurvePoints result;
    result.p0 = first.xy;
    result.p1 = first.zw;
    result.p2 = second.xy;
    return result;
}

float4 CurveExtents(CurvePoints curve) {
    // Match the CPU band builder's conservative control-point extents. The
    // early-stop rule is valid only when both sides use the same bounds.
    float2 minimum = min(min(curve.p0, curve.p1), curve.p2);
    float2 maximum = max(max(curve.p0, curve.p1), curve.p2);
    return float4(minimum, maximum);
}

float DirectionalSample(float signedDistance, bool leftRay) {
    return leftRay ? Saturate(0.5 - signedDistance) : Saturate(signedDistance + 0.5);
}

float2 HorizontalSample(CurvePoints curve, float2 sample, bool leftRay) {
    float2 offset = float2(0.0, COVERAGE_EPSILON);
    float2 p0 = curve.p0 - sample + offset;
    float2 p1 = curve.p1 - sample + offset;
    float2 p2 = curve.p2 - sample + offset;
    float3 roots = QuadraticRoots(p0.y, p1.y, p2.y);
    float2 result = 0.0;
    for (uint index = 0; index < (uint)roots.z; ++index) {
        float root = index == 0u ? roots.x : roots.y;
        float derivative = QuadraticDerivative(p0.y, p1.y, p2.y, root);
        if (abs(derivative) > COVERAGE_EPSILON) {
            float distance = QuadraticValue(p0.x, p1.x, p2.x, root) * Scale;
            float directionSign = leftRay ? -sign(derivative) : sign(derivative);
            result.x += directionSign * DirectionalSample(distance, leftRay);
            result.y = max(result.y, Saturate(1.0 - abs(distance) * 2.0));
        }
    }
    return result;
}

float2 VerticalSample(CurvePoints curve, float2 sample, bool leftRay) {
    float2 p0 = curve.p0 - sample;
    float2 p1 = curve.p1 - sample;
    float2 p2 = curve.p2 - sample;
    float3 roots = QuadraticRoots(p0.x, p1.x, p2.x);
    float2 result = 0.0;
    for (uint index = 0; index < (uint)roots.z; ++index) {
        float root = index == 0u ? roots.x : roots.y;
        float derivative = QuadraticDerivative(p0.x, p1.x, p2.x, root);
        if (abs(derivative) > COVERAGE_EPSILON) {
            float distance = QuadraticValue(p0.y, p1.y, p2.y, root) * Scale;
            float directionSign = leftRay ? -sign(derivative) : sign(derivative);
            result.x += directionSign * DirectionalSample(distance, leftRay);
            result.y = max(result.y, Saturate(1.0 - abs(distance) * 2.0));
        }
    }
    return result;
}

uint BandIndex(float coordinate, float bandScale, float bandOffset, uint count) {
    return (uint)clamp(floor(coordinate * bandScale + bandOffset), 0.0, (float)(count - 1u));
}

bool ShouldStop(float4 extents, float coordinate, bool horizontal, bool leftRay) {
    float minimum = horizontal ? extents.x : extents.y;
    float maximum = horizontal ? extents.z : extents.w;
    return leftRay ? minimum - coordinate > 0.5 / Scale : maximum - coordinate < -0.5 / Scale;
}

void AccumulateHorizontal(uint curveStart, uint listStart, uint count, float2 sample, bool leftRay, inout Accumulator accumulator) {
    for (uint index = 0; index < count; ++index) {
        uint curveIndex = Bands[listStart + index];
        CurvePoints curve = CurveAt(curveStart + curveIndex);
        if (ShouldStop(CurveExtents(curve), sample.x, true, leftRay)) {
            break;
        }
        float2 contribution = HorizontalSample(curve, sample, leftRay);
        accumulator.xCoverage += contribution.x;
        accumulator.xWeight = max(accumulator.xWeight, contribution.y);
    }
}

void AccumulateVertical(uint curveStart, uint listStart, uint count, float2 sample, bool leftRay, inout Accumulator accumulator) {
    for (uint index = 0; index < count; ++index) {
        uint curveIndex = Bands[listStart + index];
        CurvePoints curve = CurveAt(curveStart + curveIndex);
        if (ShouldStop(CurveExtents(curve), sample.y, false, leftRay)) {
            break;
        }
        float2 contribution = VerticalSample(curve, sample, leftRay);
        accumulator.yCoverage += contribution.x;
        accumulator.yWeight = max(accumulator.yWeight, contribution.y);
    }
}

float CoverageSingle(float2 sample) {
    uint curveStart = Glyphs[0];
    uint curveCount = Glyphs[1];
    if (curveCount == 0u) {
        return 0.0;
    }
    uint bandStart = Glyphs[2];
    uint horizontalCount = Glyphs[3];
    uint verticalCount = Glyphs[4];
    float xScale = asfloat(Glyphs[12]);
    float yScale = asfloat(Glyphs[13]);
    float xOffset = asfloat(Glyphs[14]);
    float yOffset = asfloat(Glyphs[15]);
    Accumulator accumulator;
    accumulator.xCoverage = 0.0;
    accumulator.yCoverage = 0.0;
    accumulator.xWeight = 0.0;
    accumulator.yWeight = 0.0;

    uint horizontalBand = BandIndex(sample.y, yScale, yOffset, horizontalCount);
    uint horizontalHeader = bandStart + horizontalBand * BAND_HEADER_WORDS;
    uint horizontalCountInBand = Bands[horizontalHeader];
    bool horizontalLeft = sample.x < asfloat(Bands[horizontalHeader + 3u]);
    uint horizontalList = bandStart + (horizontalLeft ? Bands[horizontalHeader + 2u] : Bands[horizontalHeader + 1u]);
    AccumulateHorizontal(curveStart, horizontalList, min(horizontalCountInBand, curveCount), sample, horizontalLeft, accumulator);

    uint verticalBand = BandIndex(sample.x, xScale, xOffset, verticalCount);
    uint verticalHeader = bandStart + (horizontalCount + verticalBand) * BAND_HEADER_WORDS;
    uint verticalCountInBand = Bands[verticalHeader];
    bool verticalLeft = sample.y < asfloat(Bands[verticalHeader + 3u]);
    uint verticalList = bandStart + (verticalLeft ? Bands[verticalHeader + 2u] : Bands[verticalHeader + 1u]);
    AccumulateVertical(curveStart, verticalList, min(verticalCountInBand, curveCount), sample, verticalLeft, accumulator);

    float weighted = abs((accumulator.xCoverage * accumulator.xWeight + accumulator.yCoverage * accumulator.yWeight) /
        max(accumulator.xWeight + accumulator.yWeight, COVERAGE_EPSILON));
    return saturate(max(weighted, min(abs(accumulator.xCoverage), abs(accumulator.yCoverage))));
}

float Coverage(float2 sample) {
    float step = 0.25 / max(Scale, COVERAGE_EPSILON);
    return 0.25 * (
        CoverageSingle(sample + float2(-step, -step)) +
        CoverageSingle(sample + float2( step, -step)) +
        CoverageSingle(sample + float2(-step,  step)) +
        CoverageSingle(sample + float2( step,  step)));
}

[numthreads(8, 8, 1)]
void CSMain(uint3 id : SV_DispatchThreadID) {
    if (id.x >= Width || id.y >= Height) {
        return;
    }
    float2 sample = float2(
        ((float)id.x + 0.5 - CenteredOffset) / Scale,
        Ascender - ((float)id.y + 0.5) / Scale);
    uint coverage = (uint)round(Saturate(Coverage(sample)) * 255.0);
    OutputPixels[id.y * Width + id.x] = coverage | (coverage << 8) | (coverage << 16) | (255u << 24);
}
