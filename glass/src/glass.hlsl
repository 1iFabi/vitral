// liquid-glass-react (MIT, Max Rovensky) as pixel shaders. Same order and numbers as its default "standard" mode:
// backdrop blur + saturate, displacement map with one scale per colour channel, then its two light borders.
cbuffer C : register(b0) {
  float2 pillPos, pillSize;   // px in this window
  float2 regPos, regSize;     // the copied piece of the app behind, px in this window
  float2 valMin, valMax;      // the part of it that really has pixels
  float2 mouse;               // the library's mouseOffset, % of the size
  float rTop, rBottom, k, hasSrc;
  float hover, blurX, blurY, spin; // spin: where the rainbow is, in turns; below 0, none
};
Texture2D src : register(t0); Texture2D map : register(t1); SamplerState s : register(s0);

float4 vs(uint i : SV_VertexID) : SV_Position { return float4(i == 1 ? 3 : -1, i == 2 ? -3 : 1, 0, 1); }

float3 at(float2 p) { return src.SampleLevel(s, (clamp(p, valMin + 0.5, valMax - 0.5) - regPos) / regSize, 0).rgb; }

// CSS blur(6px): 4 + blurAmount(0.0625) * 32
float4 blur(float4 pos : SV_Position) : SV_Target {
  float2 dir = float2(blurX, blurY) * 1.5 * k; float3 c = 0; float w = 0;
  [loop] for (int i = -9; i <= 9; i++) { float g = exp(-pow(i * 1.5 / 6, 2) / 2); c += at(pos.xy + regPos + dir * i) * g; w += g; }
  c /= w;
  if (blurY > 0) c = saturate(lerp(dot(c, float3(0.213, 0.715, 0.072)), c, 1.4)); // saturate(140%)
  return float4(c, 1);
}

float box(float2 p, float2 half_, float r) { float2 q = abs(p) - half_ + r; return min(max(q.x, q.y), 0) + length(max(q, 0)) - r; }
float ramp(float t, float a1, float s1, float a2, float s2) {
  return t < s1 ? a1 * t / s1 : t < s2 ? lerp(a1, a2, (t - s1) / (s2 - s1)) : a2 * saturate((1 - t) / (1 - s2));
}
float3 overlayWhite(float3 b, float a) { return lerp(b, min(1, b * 2), a); }

float4 main(float4 pos : SV_Position) : SV_Target {
  float2 p = pos.xy - pillPos, h = pillSize / 2, c = p - h, uv = p / pillSize;
  float r = min(c.y < 0 ? rTop : rBottom, min(h.x, h.y));
  float d = box(c, h, r), mask = saturate(0.5 - d);
  // boxShadow: 0 12px 40px rgba(0,0,0,.25)
  float shadow = 0.25 * (1 - smoothstep(-20, 24, box(c - float2(0, 6 * k), h, r) / k)) * (1 - mask);
  float2 e = min(pos.xy, regPos + regSize - pos.xy); // never a hard cut at this window's border
  shadow *= saturate(min(e.x, e.y) / (10 * k));

  float3 col = float3(0.16, 0.16, 0.17);
  if (hasSrc > 0) {
    // displacementScale 70 was made for glass 69px tall; keep that proportion. aberrationIntensity 2: 1 / 1.1 / 1.2
    float2 m = map.SampleLevel(s, uv, 0).rg - 0.5, o = m * 70 * pillSize.y / 69;
    col = float3(at(pos.xy - o).r, at(pos.xy - o * 1.1).g, at(pos.xy - o * 1.2).b);
  }
  // the library's overLight, by degrees: white text has to be readable over a white page too
  float lum = dot(col, float3(0.213, 0.715, 0.072));
  col *= 1 - lerp(0.10, 0.62, smoothstep(0.12, 0.85, lum));

  float ang = radians(135 + mouse.x * 1.2); float2 dir = float2(sin(ang), -cos(ang));
  float t = saturate(dot(c, dir) / (abs(pillSize.x * dir.x) + abs(pillSize.y * dir.y)) + 0.5);
  float s1 = max(0.10, 0.33 + mouse.y * 0.003), s2 = min(0.90, 0.66 + mouse.y * 0.004), mx = abs(mouse.x);
  float ring = saturate(1.5 * k + d + 0.5), in_ = -d / k;
  float hair = 0.5 * saturate(1 - in_), glow = 0.25 * saturate(1 - in_ / 3);
  float a1 = saturate(ramp(t, 0.12 + mx * 0.008, s1, 0.4 + mx * 0.012, s2) + hair + glow) * ring;
  float a2 = saturate(ramp(t, 0.32 + mx * 0.008, s1, 0.6 + mx * 0.012, s2) + hair + glow) * ring;
  col = lerp(col, 1, a1 * 0.2);     // border 1: screen, opacity .2
  col = overlayWhite(col, a2);      // border 2: overlay
  col = overlayWhite(col, hover * 0.25 * saturate(1 - length((uv - float2(0.5, 0)) * float2(1, 0.7)) / 0.5)); // hover light
  if (spin >= 0) { // not in the library: a soft rainbow along the dock's edge, brighter on the side that goes round
    float turn = atan2(c.y / h.y, c.x / h.x) / 6.2832 - spin;
    float3 rainbow = 0.5 + 0.5 * cos(6.2832 * (turn + float3(0, 0.333, 0.667)));
    col = lerp(col, rainbow, 0.6 * saturate(1 - in_ / 4) * lerp(0.35, 1, pow(0.5 + 0.5 * cos(6.2832 * turn), 2)));
  }
  return float4(col * mask, mask + shadow);
}
