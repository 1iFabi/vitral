// The fan of wallpapers: a pane of glass at a time, over the desktop, with premultiplied alpha.
// Lengths in units of a screen 720 high, except where it says pixels.
Texture2D own_small : register(t0);
Texture2D own_full : register(t1);
Texture2D mid_small : register(t2);
Texture2D mid_full : register(t3);
SamplerState samp : register(s0);

cbuffer Params : register(b0) {
    float2 size;     // of the screen, in pixels
    float unit;      // pixels
    float far;       // the light of the panes goes this far: past the last corner
    float from, to, light, front;
    float flood, reach, melt, seen;
    float3 accent;   float sharp;
    float3 tint;     float age;
    float4 fit;      // how much of the small and of the whole picture is on the screen
    float4 mid_fit;
    float mid_sharp; float2 hub; float pad;
    float4 axes;     // the way angles grow, and the way into the screen
};

struct VSOut { float4 pos : SV_POSITION; float2 uv : TEXCOORD0; };
VSOut vs_main(uint id : SV_VertexID) {
    VSOut o;
    o.uv = float2((id << 1) & 2, id & 2);
    o.pos = float4(o.uv * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0);
    return o;
}

// A small picture as large as a screen: smooth, not in squares.
float3 smooth_at(Texture2D t, float2 uv) {
    float2 n; t.GetDimensions(n.x, n.y);
    float2 p = uv * n - 0.5, f = frac(p); p -= f;
    float2 f2 = f * f, f3 = f2 * f;
    float2 w0 = (1.0 - f) * (1.0 - f) * (1.0 - f) / 6.0, w1 = (4.0 - 6.0 * f2 + 3.0 * f3) / 6.0, w3 = f3 / 6.0, w2 = 1.0 - w0 - w1 - w3;
    float2 a = w0 + w1, b = w2 + w3;
    float2 h0 = (p - 0.5 + w1 / a) / n, h1 = (p + 1.5 + w3 / b) / n;
    return (t.SampleLevel(samp, h0, 0).rgb * a.x + t.SampleLevel(samp, float2(h1.x, h0.y), 0).rgb * b.x) * a.y
         + (t.SampleLevel(samp, float2(h0.x, h1.y), 0).rgb * a.x + t.SampleLevel(samp, h1, 0).rgb * b.x) * b.y;
}
float3 picture(Texture2D small, Texture2D full, float4 f, float s, float2 p) {
    float2 q = saturate(p * unit / size) - 0.5;
    float3 c = 0.0;
    if (s < 1.0) c = smooth_at(small, q * f.xy + 0.5);
    if (s > 0.0) c = lerp(c, full.SampleLevel(samp, q * f.zw + 0.5, 0).rgb, s);
    return c;
}
float away(float t, float r) { return t > 1.5708 ? r : t < -1.5708 ? -r : r * sin(t); }

float3 own(float2 p, float r) {
    // Glass in the colour the picture will have, with light going over it.
    // Dark pictures too: as bright as the others, or they would all be grey boxes.
    float3 c = max(lerp(dot(tint, float3(0.3, 0.6, 0.1)).xxx, tint, 1.5), 0.0);
    c /= max(max(c.r, max(c.g, c.b)), 0.08);
    float3 wait = c * (0.30 + 0.22 * smoothstep(1300.0, 0.0, r)) + lerp(1.0, c, 0.6) * 0.10 * exp(-pow(abs(frac(age * 0.55) * (far - 50.0) - r) / 150.0, 2.0));
    if (seen <= 0.0) return wait;
    return lerp(wait, picture(own_small, own_full, fit, sharp, p), seen);
}

float4 ps_pane(VSOut i) : SV_TARGET {
    float2 p = i.uv * size / unit;
    float2 q = float2(dot(p - hub, axes.xy), dot(p - hub, axes.zw));
    float r = length(q), th = atan2(q.x, q.y);
    float lo = away(th - from, r), hi = away(to - th, r), m = min(lo, hi), e = lo < hi ? from : to;
    float mid = smoothstep(0.8, 1.0, light), lit = step(r, reach * (far - 50.0)) * (1.0 - melt);
    // The line lies on both sides of the edge, so that no steps show where one picture ends.
    float wide = max(lerp(1.0, 1.5, mid), 1.3 / unit);
    float on = lit * lerp(0.34, 0.95, mid) * smoothstep(wide, wide * 0.3, abs(m));
    float3 bright = lerp(0.85, saturate(lerp(dot(accent, float3(0.3, 0.6, 0.1)).xxx, accent, 1.3) + 0.26), mid);
    if (m < 0.0) {
        if (on < 0.004) discard;
        return float4(bright, 1.0) * on;
    }
    float2 n = lo < hi ? float2(cos(e), -sin(e)) : float2(-cos(e), sin(e));
    float near = smoothstep(30.0, 210.0, r);
    // The edge of the glass, and the edge of the picture on its way.
    float t = saturate(1.0 - m / (5.0 + 13.0 * near)), b = 1.0 - sqrt(1.0 - t * t);
    float d = r - front * far, w = exp(-abs(d) / 46.0) * step(0.001, front) * step(front, 0.999);
    float s = b * 6.0 * near * lit + w * 8.0;
    float2 g = (n * b * 26.0 * near * lit) + q / max(r, 1.0) * w * -34.0;
    g = g.x * axes.xy + g.y * axes.zw; n = n.x * axes.xy + n.y * axes.zw;
    float3 k = 0.0; float a = 0.0;
    bool inside = d < 0.0 && front > 0.0;
    if (flood > 0.5 && inside) {
        k = picture(mid_small, mid_full, mid_fit, mid_sharp, p + g); a = 1.0;
    } else if (flood > 0.5 || inside) {
        k = float3(own(p + g + n * s, r).r, own(p + g, r).g, own(p + g - n * s, r).b);
        k = lerp(k, dot(k, float3(0.3, 0.6, 0.1)).xxx, (1.0 - light) * 0.55 * seen) * light;
        a = 1.0;
    }
    k *= 1.0 - 0.34 * smoothstep(24.0, 2.0, m) * near * lit;
    k += lit * mid * accent * 0.30 * exp(-m / 13.0) * near * max(a, 0.6);
    k = lerp(k, bright, on); a = lerp(a, 1.0, on);
    k += w * (0.55 * exp(-abs(d) / 7.0) + 0.10) * lerp(1.0, accent, 0.35);
    k += lit * smoothstep(3.0, 0.5, m) * exp(-abs(r - reach * (far - 50.0)) / 60.0) * step(reach, 0.98) * 1.2;
    return float4(saturate(k), a);
}
