// Scales a picture, makes it fit for normal screens if it is HDR, draws the mouse pointer on it and splits it into
// brightness and colour as encoders want it. `convert.rs` says how to compile it.

Texture2D<float4> picture : register(t0);
Texture2D<float4> pointer : register(t1);
SamplerState smooth : register(s0);

cbuffer Settings : register(b0) {
    // From a pixel of the recording to one of the source: factor and start.
    float2 scale;
    float2 start;
    // One pixel of the source in the coordinates of its texture.
    float2 texel;
    // Makes the white of normal programs 1.0. Zero if the source is not HDR.
    float white;
    float has_pointer;
    // The part of the source that may be seen.
    float2 first;
    float2 last;
    // Where the pointer is, in pixels of the source.
    float2 pointer_at;
    float2 pointer_size;
};

// One triangle that covers everything.
float4 vertex(uint id : SV_VertexID) : SV_Position {
    float2 corner = float2((id << 1) & 2, id & 2);
    return float4(corner * float2(2, -2) + float2(-1, 1), 0, 1);
}

float3 tone(float3 colour) {
    colour = max(colour * white, 0);
    // Up to here nothing changes, so the interface of a game and the desktop look as always. What is brighter is
    // squeezed into the rest. Working on the brightest channel keeps the hue.
    const float knee = 0.75;
    float peak = max(colour.r, max(colour.g, colour.b));
    if (peak > knee) {
        colour *= (knee + (1 - knee) * (1 - exp((knee - peak) / (1 - knee)))) / peak;
    }
    return colour < 0.0031308 ? colour * 12.92 : 1.055 * pow(abs(colour), 1 / 2.4) - 0.055;
}

// `at` is in pixels of the recording.
float3 look(float2 at) {
    float2 spot = clamp(at * scale + start, first, last);
    float3 colour = picture.SampleLevel(smooth, spot * texel, 0).rgb;
    if (white > 0) {
        colour = tone(colour);
    }
    if (has_pointer > 0) {
        float2 inside = (spot - pointer_at) / pointer_size;
        if (all(inside >= 0) && all(inside < 1)) {
            float4 over = pointer.SampleLevel(smooth, inside, 0);
            colour = lerp(colour, over.rgb, over.a);
        }
    }
    return colour;
}

// BT.709 in the limited range.
static const float3 LUMA = float3(0.2126, 0.7152, 0.0722);

float brightness(float4 position : SV_Position) : SV_Target {
    return (dot(look(position.xy), LUMA) * 219 + 16) / 255;
}

float2 colour(float4 position : SV_Position) : SV_Target {
    // Four pixels share a colour. By the standard it belongs to the left two, so the pixels around those count.
    float2 corner = position.xy * 2;
    float3 mixed = (look(corner - float2(1, 0)) + look(corner)) * 0.5;
    float grey = dot(mixed, LUMA);
    return (float2((mixed.b - grey) / 1.8556, (mixed.r - grey) / 1.5748) * 224 + 128) / 255;
}
