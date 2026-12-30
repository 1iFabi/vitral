// Liquid glass. Adapted from puw_notch (https://github.com/erikpuw/puw_notch), MIT, (c) 2026 erikpuw:
// the blur is theirs. The bend is that of AndroidLiquidGlass (https://github.com/Kyant0/AndroidLiquidGlass),
// Apache 2.0, (c) 2025 Kyant, changed. Here one canvas covers a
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
    // 1 is dark glass, 0 is white. Below that it is light and has the colour of Vitral: -1 softly, -2 strongly.
    float dark;
    // How far the rainbow has gone round, 0 to 1; less than 0: there is none.
    // From -3 to -2: nothing else cuts this glass out, and it is there from not at all to wholly.
    float turn;
    // The colour of Vitral, and how much of it the glass takes.
    float4 tint;
    // The point that is pressed, from the corner of the glass, how brightly it is lit, and how much is
    // still missing until this is glass.
    float4 glow;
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

float edge_of(float2 lp, float r) {
    float2 h = size * 0.5;
    r = min(r, min(h.x, h.y));
    float2 q = abs(lp - h) - h + r;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}
float edge(float2 lp) { return edge_of(lp, radius); }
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
    // Flat and clear in the middle; the edge is narrow and round, and pulls in what lies far inside.
    float half_side = min(size.x, size.y) * 0.5;
    float deep = min(half_side * 0.72, 20.0 * scale);
    // Rounder than the outline, or the bend would have a crease along the diagonal of every corner.
    float soft = max(radius, deep) * 1.2;
    float e = max(0.75 * scale, 0.75);
    float2 g = float2(edge_of(lp + float2(e, 0.0), soft) - edge_of(lp - float2(e, 0.0), soft), edge_of(lp + float2(0.0, e), soft) - edge_of(lp - float2(0.0, e), soft));
    float len = length(g);
    float2 n = len > 1e-4 ? g / len : float2(0.0, 1.0);
    float x = saturate(-d / deep);
    float bend = 1.0 - sqrt((2.0 - x) * x);
    float2 way = n * bend * min(half_side * 1.5, 56.0 * scale);
    float2 q = p - way;
    // Every colour bends a little differently.
    float2 prism = way * 0.06;
    float3 mist = float3(frost(q + prism).r, frost(q).g, frost(q - prism).b);
    float3 fine = float3(clear_at(q + prism).r, clear_at(q).g, clear_at(q - prism).b) - mist;
    // Nearly clear, but what stands out hard behind it, like the letters of a page, is softened:
    // it would be read together with what is written on the glass. At the edge nothing is written.
    float3 calm = fine * 0.95 / (1.0 + abs(lum(fine)) * 8.0);
    float3 col = vivid(mist + lerp(calm, fine, sqrt(bend)), 1.5);

    // Coloured glass: what is dark behind it passes as it is. What is too bright for the letters is
    // held back, and what loses its light that way takes the colour of the glass instead of going grey.
    float l = lum(frost(q));
    float3 hue = pow(max(tint.rgb, 0.0), 1.6);
    float grey = 1.0 - smoothstep(0.1, 0.6, max(col.r, max(col.g, col.b)) - min(col.r, min(col.g, col.b)));
    if (dark > 0.5) {
        // Middle tones come through a little brighter than they are, as light in clear glass does.
        float over = max(l - 0.3, 0.0);
        float keep = (l * (1.0 + 0.18 * saturate(1.0 - l / 0.7)) - over * 0.86) / max(l, 0.01);
        float3 held = col * keep;
        float3 dyed = hue * lum(held) / max(lum(hue), 0.05);
        col = lerp(held, dyed, saturate(over * 2.0) * grey * 0.75 * tint.a);
        // On black glass would not show at all: a breath of its colour.
        col += hue * 0.07 * tint.a * (1.0 - l);
    } else if (dark < -0.5) {
        float strong = saturate(-1.0 - dark);
        float own = lum(tint.rgb);
        float room = max(1.0 - own, 0.01);
        // Dark is lifted only as far as dark letters need, and by light of that colour instead of white.
        // What has a colour of its own keeps some of it.
        float3 lamp = lerp(tint.rgb, 1.0, saturate((lerp(0.82, 0.78, strong) - own) / room));
        float3 self = saturate(col / max(max(col.r, max(col.g, col.b)), 0.02));
        self = lerp(self, 1.0, saturate((lum(lamp) - lum(self)) / max(1.0 - lum(self), 0.01)));
        lamp = lerp(lamp, self, 0.6 * strong * (1.0 - grey));
        float now = lum(col);
        col = lerp(col, lamp, saturate((lerp(0.67, 0.66, strong) - now) / max(lum(lamp) - now, 0.01)));
        // What is bright comes through as through a coloured pane.
        float3 pane = lerp(tint.rgb, 1.0, saturate((0.86 - own) / room));
        col *= lerp(1.0, pane, lerp(0.1, lerp(0.8, 1.0, strong), grey));
    } else {
        float3 pale = lerp(1.0, tint.rgb, 0.3 * tint.a);
        col = lerp(col, pale, 0.25 + 0.40 * (1.0 - l));
    }

    // Light from the upper left. It gathers in two streaks on the edge, where it enters and where it
    // leaves, and fades between them: an even line all around would look drawn on.
    float at = dot(n, float2(-0.6, -0.8));
    float2 f = lp / size;
    // Each is brightest near its corner and runs out along the sides.
    float near = saturate(1.0 - (f.x * 0.75 + f.y * 0.5));
    float far = saturate(1.0 - ((1.0 - f.x) * 0.75 + (1.0 - f.y) * 0.5));
    float enter = pow(saturate(at), 1.5) * near * near * 1.5;
    float leave = pow(saturate(-at), 1.5) * far * far * 1.5;
    // Some glass is to have no edge drawn around it: it only bends.
    float drawn = 1.0 - glow.w;
    enter *= drawn;
    leave *= drawn;
    float streak = enter + 0.8 * leave;
    float3 light = lerp(1.0, tint.rgb, 0.18 * tint.a);
    // The round edge also catches what shines right beside the glass.
    float3 beside = frost(p + n * 10.0 * scale);
    float depth = -d / scale;
    float curve = saturate(1.0 - depth / 11.0);
    col += beside * beside * curve * curve * 0.3 * drawn;
    // Through the glass the light bundles on the far side, in the colour of the glass.
    col += lerp(hue, light, 0.35) * curve * curve * (0.35 * enter + leave) * 0.5;
    // Pressed, its own colours light up around that point, nearly twice as bright, and a little everywhere.
    // Measured on a recording of iOS 26. What is bright already gets less, or it would swallow the letters.
    float2 away = (lp - glow.xy) / scale;
    float lit = glow.z * exp(-dot(away, away) / (72.0 * 72.0));
    col *= 1.0 + (0.9 * lit + 0.08 * glow.z) * (1.0 - 0.8 * l);
    // On black there is nothing to light up.
    col += lerp(hue, light, 0.4) * lit * (0.07 * (1.0 - l) + 0.3 * curve * curve);
    // Where it is thin, white light falls apart into a few colours.
    float3 film = 0.5 + 0.5 * cos(6.2832 * (depth * 0.16 + dot(lp / size, float2(0.9, 0.6)) + float3(0.0, 0.33, 0.67)));
    col += (film - 0.35) * smoothstep(0.8, 2.2, depth) * saturate(1.0 - depth / 6.5) * (0.15 * drawn + streak) * 0.14;
    // A sheen on the face, from the lit side; dark letters need no help from it.
    float sheen = pow(saturate(1.0 - f.y * 1.5 - f.x * 0.35), 2.0) * (dark < -0.5 ? 0.5 : dark);
    col += light * sheen * 0.12 * (1.0 - 0.7 * l);
    // The edge itself is a hair of light, and swells to a drop where the light enters and leaves.
    float swell = saturate(streak);
    float outer = smoothstep(-(1.1 + 2.6 * swell) * scale, -0.5 * scale, d);
    col = lerp(col, light, outer * saturate(0.3 * drawn + streak * 1.2));
    col = saturate(col);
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

// The glass of Vitral 2.2, for whoever likes it better.
float4 ps_early(VSOut i) : SV_TARGET {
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
