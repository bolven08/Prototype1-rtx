// Exact FC631B227FDDF45E / 5BD61BB06A9AF760 material equations, evaluated
// per vertex. Original PS soft-depth fading is replaced by hardware depth.
// No readback, random replacement noise, extra meshes or texture animation cache.
pub const K_SMOKE_VERTEX_SHADER: &str = r#"
row_major float4x4 wvp : register(c0);
float4 worldRows[3] : register(c4);
float4 eyeObject : register(c10);
float4 moveDir : register(c11);
float4 tiling : register(c12);
float4 gameTime : register(c13);
float4 speed : register(c14);
float4 colour0 : register(c220);
float4 colour1 : register(c221);
float4 parameters : register(c222); // LOD, variation, fade
sampler3D noiseVolume : register(s0);
float3 unitVector(float3 v) { return v * rsqrt(max(dot(v,v), 1e-20)); }
float3 worldVector(float3 v) {
    return v.x*worldRows[0].xyz + v.y*worldRows[1].xyz + v.z*worldRows[2].xyz;
}
struct Output { float4 position:POSITION; float2 uv:TEXCOORD0; float4 colour:COLOR0; };
Output main(float4 position:POSITION0, float3 normal:NORMAL0) {
    Output o;
    o.position = mul(float4(position.xyz,1),wvp);
    float3 coord = unitVector(position.xyz)*tiling.xyx + moveDir.xyz*gameTime.x*speed.x;
    float n = pow(max(tex3Dlod(noiseVolume,float4(coord,0)).r,0),parameters.y);
    float edge = abs(dot(unitVector(worldVector(normal)),unitVector(worldVector(eyeObject.xyz-position.xyz))));
    float opacity = max(edge-(1-n),0);
    o.colour.rgb = saturate(n * lerp(colour1.rgb,colour0.rgb,opacity));
    o.colour.a = saturate(opacity*parameters.x*parameters.z);
    o.uv = float2(.5,.5);
    return o;
}
"#;
