// Liquid glass. Adapted from puw_notch (https://github.com/erikpuw/puw_notch), MIT, (c) 2026 erikpuw:
// the blur, the bend at the edge, the split colours and the rim are theirs. Here one canvas covers a
// whole screen and is drawn once per piece of glass; the outline and the shadow are the compositor's.
Texture2D frost_tex : register(t0);
Texture2D clear_tex : register(t1);
SamplerState samp : register(s0);

cbuffer Params : register(b0) {
    float2 canvas;
    float2 origin;
    float2 size;
    float radius;
    float scale;
    float2 blur_dir;
    float dark;
    // How far the rainbow has gone round, 0 to 1; less than 0: there is none.
    // From -3 to -2: nothing else cuts this glass out, and it is there from not at all to wholly.
    float turn;
};

struct VSOut {
    float4 pos : SV_POSITION;
    float2 uv : TEXCOORD0;
};

VSOut vs_main(uint id : SV_VertexID) {
    VSOut o;
    float2 uv = float2((id << 1) & 2, id & 2);
    o.pos = float4(uv * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0);
    o.uv = uv;
    return o;
}

float4 ps_blur(VSOut i) : SV_TARGET {
    static const float OFF[5] = { 0.0, 1.38461538, 3.23076923, 5.10, 7.0 };
    static const float W[5] = { 0.20, 0.25, 0.10, 0.038, 0.012 };
    float3 acc = frost_tex.SampleLevel(samp, i.uv, 0).rgb * W[0];
    [unroll]
    for (int k = 1; k < 5; ++k) {
        float2 d = blur_dir * OFF[k];
        acc += frost_tex.SampleLevel(samp, i.uv + d, 0).rgb * W[k];
        acc += frost_tex.SampleLevel(samp, i.uv - d, 0).rgb * W[k];
    }
    return float4(acc, 1.0);
}

float edge(float2 lp) {
    float2 h = size * 0.5;
    float r = min(radius, min(h.x, h.y));
    float2 q = abs(lp - h) - h + r;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}
float lum(float3 c) { return dot(c, float3(0.2126, 0.7152, 0.0722)); }
float3 vivid(float3 c, float s) { return saturate(lerp(lum(c).xxx, c, s)); }
float3 frost(float2 p) { return frost_tex.SampleLevel(samp, p / canvas, 0).rgb; }
float3 clear_at(float2 p) { return clear_tex.SampleLevel(samp, p / canvas, 0).rgb; }

float4 ps_glass(VSOut i) : SV_TARGET {
    float2 p = i.uv * canvas;
    float2 lp = p - origin;
    float d = edge(lp);
    // Beyond the round corners there may be another piece of glass.
    if (d > 1.5) discard;
    float e = max(0.75 * scale, 0.75);
    float2 g = float2(edge(lp + float2(e, 0.0)) - edge(lp - float2(e, 0.0)), edge(lp + float2(0.0, e)) - edge(lp - float2(0.0, e)));
    float len = length(g);
    float2 n = len > 1e-4 ? g / len : float2(0.0, 1.0);

    // Thick in the middle, round at the edge: there it bends what is behind, and splits its colours.
    float inside = saturate(max(-d, 0.0) / (22.0 * scale));
    float rim = 1.0 - sqrt(max(0.0, 1.0 - (1.0 - inside) * (1.0 - inside)));
    float2 q = p - n * pow(rim, 1.85) * 24.0 * scale;
    float2 prism = n * 3.0 * scale * smoothstep(-6.0 * scale, 0.0, d);
    float sharp = pow(rim, 0.8);
    float3 col = float3(
        lerp(frost(q + prism).r, clear_at(q + prism).r, sharp),
        lerp(frost(q).g, clear_at(q).g, sharp),
        lerp(frost(q - prism).b, clear_at(q - prism).b, sharp));
    col = vivid(col, 1.35);

    // What is written on it has to stay readable: a white page behind is held back, and for dark
    // letters a black one is lifted. By the blurred light, so that no detail gets lost.
    float l = lum(frost(p));
    col = dark > 0.5 ? col * lerp(1.0, 0.46, smoothstep(0.25, 0.95, l)) : lerp(col, 1.0, 0.55 * (1.0 - smoothstep(0.05, 0.75, l)));

    float3 around = frost(p + n * 3.0 * scale);
    float light = lum(around);
    float3 shine = lerp(float3(1.0, 1.0, 1.0), vivid(around, 1.65), 0.35);
    float top = smoothstep(0.2, -0.85, n.y);
    float on = lerp(0.22, lerp(0.78, 1.0, top), smoothstep(0.15, 0.85, abs(n.y)));
    float line_f = smoothstep(-2.0 * scale, -0.5 * scale, d);
    float halo = smoothstep(-5.5 * scale, -0.5 * scale, d);
    col = lerp(col, shine, halo * halo * (1.0 - line_f) * (0.03 + 0.02 * top + 0.16 * light) * on);
    col = lerp(col, shine, line_f * (0.14 + 0.04 * top + 0.52 * light) * on);
    if (turn >= 0.0) {
        float2 c = lp / size * 2.0 - 1.0;
        float a = atan2(c.y, c.x) / 6.2832 - turn;
        float3 rainbow = 0.5 + 0.5 * cos(6.2832 * (a + float3(0.0, 0.333, 0.667)));
        float bright = 0.5 + 0.5 * cos(6.2832 * a);
        col = lerp(col, rainbow, 0.6 * saturate(1.0 + d / (4.0 * scale)) * lerp(0.35, 1.0, bright * bright));
    }
    if (turn < -1.5) {
        // Where nothing is behind it yet, the desktop has to come through.
        return float4(col, max(clear_tex.SampleLevel(samp, p / canvas, 0).a, 0.6)) * saturate(0.5 - d) * (turn + 3.0);
    }
    return float4(col, 1.0);
}
