// The window switcher of stained glass. Every pane is drawn on its own, over the ones before it, with premultiplied
// alpha. Lengths in heights of the screen, from its middle.
Texture2D screen_ : register(t0);   // the screen as it was, which breaks
Texture2D live : register(t1);      // all windows as they are now, side by side
SamplerState samp : register(s0);

#define ROOM 16
cbuffer Params : register(b0) {
    float2 size;        // of the screen, in pixels
    float wide, there;  // there: how much of the glass there is
    float time, count;
    float2 pad;
    float4 sun;         // where the chosen pane is, and its colour
    float4 warm;
    float4 big;         // where the chosen window is once more, larger
    float4 seed[ROOM];  // place, weight, how far it has turned over
    float4 box[ROOM];   // middle and half the size of what is left for it
    float4 jewel[ROOM]; // colour, and how much it is the chosen one
    float4 pic[ROOM];   // where its window lies: middle and size
    float4 slot[ROOM];  // where that window is in `live`
    float4 more[ROOM];  // sharp, a number of its own, pointed at, seen
};

struct VSOut { float4 pos : SV_POSITION; float2 at : TEXCOORD0; nointerpolation uint i : TEXCOORD1; };
VSOut vs_pane(uint id : SV_VertexID, uint i : SV_InstanceID) {
    VSOut o;
    float2 c = float2(id & 1, id >> 1) * 2.0 - 1.0;
    // Turning, it is lifted a little and stands out.
    float v = sin(3.14159 * seed[i].w);
    float2 b = v > 0.001 ? (max(box[i].z, box[i].w) * 1.55 + 0.05).xx : box[i].zw + 0.022;
    o.at = clamp(box[i].xy + c * b, -float2(wide, 1.0) * 0.5, float2(wide, 1.0) * 0.5);
    o.pos = float4(o.at.x * 2.0 / wide, -o.at.y * 2.0, 0.0, 1.0);
    o.i = i;
    return o;
}
VSOut vs_all(uint id : SV_VertexID) {
    VSOut o;
    float2 c = float2((id << 1) & 2, id & 2) * 2.0 - 1.0;
    o.pos = float4(c, 0.0, 1.0);
    o.at = float2(c.x * wide, -c.y) * 0.5;
    o.i = 0;
    return o;
}
// What is seen between the panes.
float4 ps_ground(VSOut v) : SV_TARGET {
    float3 c = lerp(float3(0.05, 0.08, 0.14), float3(0.15, 0.11, 0.19), v.at.y + 0.5) + float3(0.25, 0.15, 0.08) * exp(-3.0 * length(v.at - sun.xy));
    return float4(c, 1.0);
}

// Four looks at it, so that small letters do not crumble.
float3 look(float4 where_, float2 uv, float2 foot) {
    float2 n; live.GetDimensions(n.x, n.y);
    float2 edge = 0.75 / n;
    float2 p = where_.xy + uv * where_.zw, d = foot * where_.zw * 0.25;
    float2 lo = where_.xy + edge, hi = where_.xy + where_.zw - edge;
    float4 c = 0.0;
    c += live.SampleLevel(samp, clamp(p + d * float2(1.0, 0.4), lo, hi), 0);
    c += live.SampleLevel(samp, clamp(p + d * float2(-0.4, 1.0), lo, hi), 0);
    c += live.SampleLevel(samp, clamp(p + d * float2(-1.0, -0.4), lo, hi), 0);
    c += live.SampleLevel(samp, clamp(p + d * float2(0.4, -1.0), lo, hi), 0);
    return c.rgb * 0.25;
}

float4 ps_pane(VSOut v) : SV_TARGET {
    const float PI = 3.14159;
    uint i = v.i;
    float2 P = v.at;
    float px = 1.1 / size.y, f = seed[i].w, h = more[i].y, up = sin(PI * f);
    float2 s = box[i].xy, ax = float2(cos(h * 6.28), sin(h * 6.28)), ay = float2(-ax.y, ax.x);
    // Undo the turn: Q is the point of the pane that is seen here.
    float2 r = P - s * (1.0 + 0.18 * up) - float2(0.0, -0.05 * up);
    float a = abs(cos(PI * f));
    r *= (1.0 - 0.35 * dot(r, ay) * up * (f < 0.5 ? 1.0 : -1.0)) / (1.0 + 0.12 * up);
    r = ax * dot(r, ax) + ay * dot(r, ay) / max(a, 0.02);
    float2 Q = r + s;

    float e = min(wide * 0.5 - abs(Q.x), 0.5 - abs(Q.y));
    float2 n = 0.0;
    float own = dot(Q - seed[i].xy, Q - seed[i].xy) - seed[i].z;
    // At first there are no cracks.
    e += 0.02 * (1.0 - there);
    [loop] for (uint j = 0; j < (uint)count; j++) {
        if (j == i) continue;
        float2 d = seed[j].xy - seed[i].xy;
        float L = max(length(d), 0.0001);
        float g = (dot(Q - seed[j].xy, Q - seed[j].xy) - seed[j].z - own) / (2.0 * L) + 0.02 * (1.0 - there);
        if (g < e) { e = g; n = d / L; }
    }
    float m = smoothstep(-px, px, e);
    float shade = 0.5 * up * smoothstep(-0.05, 0.0, e) * (1.0 - m);
    if (m <= 0.0) return float4(0.0, 0.0, 0.0, shade);

    float sel = jewel[i].w, lit = max(sel, more[i].z * 0.7);
    float3 J = jewel[i].rgb;
    float2 bend = n * pow(smoothstep(0.03, 0.0, e), 2.0) * 0.012 * there;
    float3 b;
    if (f < 0.5) {
        b = screen_.SampleLevel(samp, (Q - bend) / float2(wide, 1.0) + 0.5, 0).rgb;
    } else {
        float2 uv = (Q - bend - pic[i].xy) / pic[i].zw + 0.5, foot = 1.0 / (pic[i].zw * size.y);
        float3 bare = J * (0.34 - 0.22 * uv.y);
        b = bare;
        if (more[i].w > 0.0) {
            float3 w = look(slot[i], uv, foot);
            if (more[i].x > 0.0) w = lerp(w, look(big, uv, foot), more[i].x);
            // Around the window its own colours go on, out of focus.
            float2 far = clamp((Q - s) / (box[i].zw * 2.6) + 0.5, 0.08, 0.92);
            float3 haze = 0.0;
            [loop] for (uint t = 0; t < 16; t++) {
                float2 o = sqrt((t + 0.5) / 16.0) * 0.13 * float2(cos(t * 2.4), sin(t * 2.4));
                haze += live.SampleLevel(samp, slot[i].xy + clamp(far + o, 0.01, 0.99) * slot[i].zw, 0).rgb;
            }
            haze = lerp(haze / 16.0, J * 0.6, 0.35) * 0.75;
            float2 q = abs(Q - bend - pic[i].xy) - pic[i].zw * 0.5 + 0.008;
            float out_ = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - 0.008;
            haze *= 1.0 - 0.45 * exp(-55.0 * max(out_, 0.0));
            w = lerp(w, haze, smoothstep(-px, px, out_));
            b = lerp(b, w, more[i].w);
        }
    }
    float l = dot(b, float3(0.3, 0.5, 0.2));
    float3 glazed = J * (0.16 + 1.05 * l) + 0.03;
    float stain = (1.0 - lit) * 0.13 * smoothstep(0.5, 0.75, f) + 0.75 * up;
    b = lerp(b, lerp(glazed, J * (0.5 + 0.6 * l), up * 0.5), clamp(stain, 0.0, 0.92));
    float D = length(Q - sun.xy), light = exp(-1.5 * max(0.0, D - 0.18)), done = there * smoothstep(0.5, 1.0, f);
    b *= lerp(1.0, lerp(0.80 + 0.22 * light, 1.03, lit), done);
    b += (1.0 - lit) * done * warm.rgb * light * 0.05;
    float rim = smoothstep(0.026, 0.004, e);
    float2 to = normalize(sun.xy - Q + 0.0001);
    b += there * rim * (0.10 + 0.6 * max(0.0, dot(n, to)) * (1.0 - sel * 0.6)) * lerp(1.0, warm.rgb, 0.45);
    float sweep = smoothstep(0.035, 0.0, abs(dot(Q, normalize(float2(1.0, 0.45))) - lerp(-1.3, 1.3, frac(time * 0.09)) + 0.1 * h));
    b += sweep * 0.07 * there * (1.0 - sel * 0.6);
    b += smoothstep(0.03, 0.0, abs(dot(r, normalize(float2(1.0, 0.5))) - 0.3 + 0.6 * f)) * 0.35 * up;
    float k = 0.0062 * there, is_lead = smoothstep(k + px, k - px, e) * step(0.02, there);
    float3 M = float3(0.035, 0.04, 0.05) + (0.18 + 0.75 * warm.rgb * light) * smoothstep(k * 0.6, 0.0, abs(e - k * 0.62));
    b = lerp(b, M, is_lead);
    return float4(saturate(b) * m, m + (1.0 - m) * shade);
}
