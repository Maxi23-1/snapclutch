// What the test game draws. Every pixel costs the same in every frame, so that only a recorder can change how long a
// frame takes. The picture itself moves, has fine detail and noise, and is hard to compress.

cbuffer Now : register(b0) {
    float time;
    uint stamp;
    uint load;
    uint waiting; // The bar that asks for a clip is shown.
    float2 size;
    uint batch;
    uint seed;
};

Texture2D ground : register(t0);
Texture2D moving : register(t1);
Texture2D picture : register(t2);
Texture2D glow : register(t3);
SamplerState smooth : register(s0);

float4 screen(uint id : SV_VertexID) : SV_Position {
    float2 corner = float2((id << 1) & 2, id & 2);
    return float4(corner * float2(2, -2) + float2(-1, 1), 0, 1);
}

// Clouds over a landscape: `load` steps along each ray, without an early end.
float4 world(float4 position : SV_Position) : SV_Target {
    float2 view = (position.xy * 2 - size) / size.y;
    float turn = sin(time * 0.6);
    float3 ray = normalize(float3(view.x, -view.y - 0.1, 1.2));
    ray.xz = float2(ray.x * cos(turn) + ray.z * sin(turn), ray.z * cos(turn) - ray.x * sin(turn));
    float3 from = float3(time * 1.7, 0.6, time * 2.3);
    float3 colour = lerp(float3(0.6, 0.7, 0.8), float3(0.1, 0.25, 0.6), saturate(ray.y + 0.4));
    float covered = 0;
    float reach = 14.0 / load;
    [loop] for (uint step = 0; step < load; step++) {
        float3 spot = from + ray * (step * reach);
        float4 near = ground.SampleLevel(smooth, spot.xz * 0.11 + spot.y * 0.05, 0);
        float4 fine = ground.SampleLevel(smooth, spot.zx * 0.53 - spot.y * 0.21, 0);
        float height = near.x * 0.9 + fine.y * 0.25 - 0.55;
        float inside = saturate((height - spot.y * 0.5) * 5) * reach;
        float light = saturate(0.35 + near.z * fine.z * 1.6);
        float3 own = lerp(float3(0.12, 0.3, 0.08), float3(0.9, 0.65, 0.4), fine.x) * light * 1.7;
        colour = lerp(colour, own, saturate(inside * 2.5) * (1 - covered));
        covered = saturate(covered + inside * 1.6);
    }
    return float4(colour, 1);
}

struct Corner {
    float4 position : SV_Position;
    float3 normal : NORMAL;
    float2 at : TEXCOORD0;
    float3 tint : COLOR;
};

float random(uint value) {
    value = value * 747796405u + 2891336453u;
    value = ((value >> ((value >> 28) + 4)) ^ value) * 277803737u;
    return ((value >> 22) ^ value) / 4294967295.0;
}

// Boxes that tumble around, made from nothing but numbers.
Corner box(uint id : SV_VertexID, uint instance : SV_InstanceID) {
    uint one = batch * 8 + instance;
    uint side = id / 6;
    float2 corner = float2(id % 6 == 1 || id % 6 == 2 || id % 6 == 4, id % 6 == 2 || id % 6 == 4 || id % 6 == 5);
    float3 normal = side < 2 ? float3(side * 2.0 - 1, 0, 0) : side < 4 ? float3(0, side * 2.0 - 5, 0)
                                                                         : float3(0, 0, side * 2.0 - 9);
    float3 spot = normal * 0.5 + normal.yzx * (corner.x - 0.5) + normal.zxy * (corner.y - 0.5);
    float speed = 0.5 + random(one) * 2;
    float2 turn = float2(sin(time * speed + one), cos(time * speed + one));
    spot.xy = float2(spot.x * turn.y - spot.y * turn.x, spot.x * turn.x + spot.y * turn.y);
    normal.xy = float2(normal.x * turn.y - normal.y * turn.x, normal.x * turn.x + normal.y * turn.y);
    spot.xz = float2(spot.x * turn.y - spot.z * turn.x, spot.x * turn.x + spot.z * turn.y);
    normal.xz = float2(normal.x * turn.y - normal.z * turn.x, normal.x * turn.x + normal.z * turn.y);
    float around = random(one + 7919) * 6.283 + time * 0.2 * speed;
    float away = 3 + random(one + 104729) * 9;
    float3 place = float3(cos(around) * away, (random(one + 1299709) - 0.5) * 7, sin(around) * away + 13);
    spot = spot * 0.35 + place;
    Corner result;
    result.position = float4(spot.x * 1.2 * size.y / size.x, spot.y * 1.2, spot.z - 0.1, spot.z);
    result.normal = normal;
    result.at = corner;
    result.tint = float3(random(one + 1), random(one + 2), random(one + 3)) * 0.7 + 0.3;
    return result;
}

float4 paint(Corner corner) : SV_Target {
    float light = saturate(dot(normalize(corner.normal), normalize(float3(0.4, 0.7, -0.6)))) * 0.9 + 0.25;
    return float4(moving.Sample(smooth, corner.at).rgb * corner.tint * light * 1.6, 1);
}

float4 blur(float4 position, float2 step, Texture2D from, float2 pixels) {
    float4 sum = 0;
    for (int tap = -8; tap <= 8; tap++) {
        sum += from.SampleLevel(smooth, position.xy / pixels + step * tap * 1.5, 0) * exp(-tap * tap / 24.0);
    }
    return sum / 8.6;
}
float4 across(float4 position : SV_Position) : SV_Target {
    return max(blur(position, float2(1 / size.x, 0), picture, size / 2) - 0.45, 0);
}
float4 down(float4 position : SV_Position) : SV_Target {
    return blur(position, float2(0, 2 / size.y), glow, size / 2);
}

float4 finish(float4 position : SV_Position) : SV_Target {
    uint2 at = position.xy;
    // See `stamp.rs`.
    if (at.x >= 64 && at.x < 576 && (at.y < 16 || at.y >= 1024 && at.y < 1040)) {
        return (stamp >> ((at.x - 64) / 16)) & 1 ? 1 : 0;
    }
    if (waiting && position.y > size.y - 36) return float4(0.91, 0.64, 0.004, 1);
    float3 colour = picture.Load(int3(at, 0)).rgb + glow.SampleLevel(smooth, position.xy / size, 0).rgb * 0.5;
    colour += random(at.x + at.y * 1920 + seed * 2073600) * 0.05 - 0.025;
    return float4(pow(saturate(colour), 1 / 2.2), 1);
}
