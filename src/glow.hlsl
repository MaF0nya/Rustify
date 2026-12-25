// What moves around the cover: the light or the ring of `pulse.rs`, drawn anew sixty times a second.
// Compiled into assets/glow_vs.cso and glow_ps.cso by: fxc /O3 /Qstrip_debug /Qstrip_reflect /T vs_5_0 /E vs /Fo assets/glow_vs.cso src/glow.hlsl, and the same with ps
cbuffer Look : register(b0) { float4 color; float middle, edge, low, high; float turn; uint ring; float2 unused; float4 bands[3]; };

static const float PI = 3.14159265;

float4 vs(uint i : SV_VertexID) : SV_Position { return float4(i == 1 ? 3 : -1, i == 2 ? -3 : 1, 0, 1); }

float band(float i) { i = abs(i); uint n = (uint)(i > 8 ? 16 - i : i); return bands[n / 4][n % 4]; }

// how strong the sound is at an angle: `strength` in pulse.rs
float strength(float angle)
{
    float around = (angle + turn) / (2 * PI), at = abs((around - floor(around)) * 2 - 1) * 8, n = floor(at), t = at - n;
    float a = band(n - 1), b = band(n), c = band(n + 1), d = band(n + 2);
    return saturate(b + 0.5 * t * (c - a + t * (2 * a - 5 * b + 4 * c - d + t * (3 * (b - c) + d - a))));
}

float ramp(float from, float to, float a, float b, float at) { return lerp(a, b, saturate((at - from) / (to - from))); }

float4 ps(float4 at : SV_Position) : SV_Target
{
    float2 p = at.xy - middle;
    float r = length(p), far = low + high * strength(atan2(p.x, -p.y)), light;
    if (ring) light = saturate(edge - r + 0.5) * saturate((r - far) / max(length(float2(ddx(r - far), ddy(r - far))), 0.001) + 0.5);
    else
    {
        float t = (r - edge) / far;
        light = t < 0 ? 0.95 * saturate(r - edge + 1) : t < 0.33 ? ramp(0, 0.33, 0.95, 0.68, t) : t < 0.67 ? ramp(0.33, 0.67, 0.68, 0.28, t) : ramp(0.67, 1, 0.28, 0, t);
    }
    light *= color.a;
    return float4(color.rgb * light, light);
}
