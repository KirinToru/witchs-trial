//------------[2D point lighting and retro PSX/CRT post-processing shader in WGSL]-------------------

// Shader mode codes matching Rust ShaderMode::as_u32()
const MODE_PSX: u32 = 1u;
const MODE_CRT: u32 = 2u;

// Classic PlayStation 1 (PSX) tuning constants
const PSX_COLOR_STEPS: f32 = 31.0;
const PSX_DITHER_STRENGTH: f32 = 0.65;
const PSX_SCANLINE_STRENGTH: f32 = 0.07;
const PSX_VIGNETTE_STRENGTH: f32 = 0.18;

// Aggressive retro CRT tuning constants
const CRT_CURVATURE: f32 = 0.065;
const CRT_COLOR_STEPS: f32 = 15.0;
const CRT_DITHER_STRENGTH: f32 = 0.90;
const CRT_SCANLINE_STRENGTH: f32 = 0.24;
const CRT_VIGNETTE_STRENGTH: f32 = 0.36;
const CRT_CONTRAST: f32 = 1.14;
const CRT_VIRTUAL_SCAN_ROWS: f32 = 288.0;

struct PsxUniforms {
    resolution: vec2<f32>,
    virtual_scale: f32,
    shader_mode: u32,
};

struct LightUniforms {
    ambient_and_enabled: vec4<f32>,
    camera_and_viewport: vec4<f32>,
    light_count: vec4<u32>,
    lights_pos_radius: array<vec4<f32>, 32>,
    lights_color: array<vec4<f32>, 32>,
};

@group(0) @binding(0)
var<uniform> uniforms: PsxUniforms;

@group(0) @binding(1)
var t_scene: texture_2d<f32>;

@group(0) @binding(2)
var s_scene: sampler;

@group(0) @binding(3)
var<uniform> light_u: LightUniforms;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

//------------[Fullscreen triangle vertex shader]-------------------
@vertex
fn vs_post(@builtin(vertex_index) vertex_index: u32) -> VertexOutput {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 3.0, -1.0),
        vec2<f32>(-1.0,  3.0)
    );

    var out: VertexOutput;
    let p = pos[vertex_index];
    out.position = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>((p.x + 1.0) * 0.5, (1.0 - p.y) * 0.5);
    return out;
}

//------------[Bayer 4x4 matrix normalized to -0.5..+0.5]-------------------
fn get_bayer_4x4(x: u32, y: u32) -> f32 {
    let bayer = array<f32, 16>(
         0.0 / 16.0 - 0.5,  8.0 / 16.0 - 0.5,  2.0 / 16.0 - 0.5, 10.0 / 16.0 - 0.5,
        12.0 / 16.0 - 0.5,  4.0 / 16.0 - 0.5, 14.0 / 16.0 - 0.5,  6.0 / 16.0 - 0.5,
         3.0 / 16.0 - 0.5, 11.0 / 16.0 - 0.5,  1.0 / 16.0 - 0.5,  9.0 / 16.0 - 0.5,
        15.0 / 16.0 - 0.5,  7.0 / 16.0 - 0.5, 13.0 / 16.0 - 0.5,  5.0 / 16.0 - 0.5,
    );
    let idx = (y & 3u) * 4u + (x & 3u);
    return bayer[idx];
}

// Global 2D point lighting visibility tuning
const LIGHT_BRIGHTNESS_BOOST: f32 = 1.25;
const LIGHT_MAX_ACCUM: f32 = 1.45;

//------------[Multiply scene pixel by ambient base and smooth boosted 2D point lights]-------------------
fn apply_world_lighting(base_rgb: vec3<f32>, uv: vec2<f32>) -> vec3<f32> {
    if (light_u.ambient_and_enabled.w <= 0.5) {
        return base_rgb;
    }

    let world_pos = light_u.camera_and_viewport.xy + uv * light_u.camera_and_viewport.zw;
    var accum = light_u.ambient_and_enabled.rgb;
    let count = min(light_u.light_count.x, 32u);
    for (var i = 0u; i < count; i = i + 1u) {
        let pr = light_u.lights_pos_radius[i];
        let d = length(world_pos - pr.xy);
        if (d < pr.z) {
            let falloff = 1.0 - (d / pr.z);
            // Blend linear and quadratic falloff for a brighter, broader light pool with soft edges
            let atten = falloff * (0.45 + 0.55 * falloff);
            accum = accum + light_u.lights_color[i].rgb * (atten * pr.w * LIGHT_BRIGHTNESS_BOOST);
        }
    }
    return base_rgb * min(accum, vec3<f32>(LIGHT_MAX_ACCUM));
}

//------------[Apply classic PSX 15-bit quantization, Bayer dithering, and soft scanlines]-------------------
fn shade_psx(in: VertexOutput) -> vec4<f32> {
    // 1. Sample 1:1 scene color and apply 2D point lights before dithering
    let sample = textureSampleLevel(t_scene, s_scene, in.uv, 0.0);
    let lit_rgb = apply_world_lighting(sample.rgb, in.uv);

    // 2. Virtual pixel grid coordinates aligned to game resolution
    let vcoord = floor(in.position.xy / uniforms.virtual_scale);

    // 3. 15-bit RGB555 color quantization (31 steps) with ordered Bayer dithering
    let bayer_val = get_bayer_4x4(u32(vcoord.x), u32(vcoord.y));
    let dither_offset = bayer_val * (PSX_DITHER_STRENGTH / PSX_COLOR_STEPS);
    let rgb_dithered = clamp(lit_rgb + vec3<f32>(dither_offset), vec3<f32>(0.0), vec3<f32>(1.0));
    var quantized = floor(rgb_dithered * PSX_COLOR_STEPS + 0.5) / PSX_COLOR_STEPS;
    quantized = clamp(quantized, vec3<f32>(0.0), vec3<f32>(1.0));

    // 4. Subtle soft scanlines and gentle corner vignette
    let scanline = 1.0 - (f32(u32(in.position.y) & 1u) * PSX_SCANLINE_STRENGTH);
    quantized = quantized * scanline;

    let dist = length(in.uv - vec2<f32>(0.5, 0.5));
    let vignette = 1.0 - smoothstep(0.40, 0.75, dist) * PSX_VIGNETTE_STRENGTH;
    quantized = quantized * vignette;

    return vec4<f32>(quantized, sample.a);
}

//------------[Apply aggressive CRT curvature, RGB shift, lighting, phosphor mask, and 12-bit dithering]-------------------
fn shade_crt(in: VertexOutput) -> vec4<f32> {
    // 1. Bend UV coordinates gently outward from screen center for CRT glass curvature
    let centered = in.uv * 2.0 - vec2<f32>(1.0, 1.0);
    let r2 = dot(centered, centered);
    let crt_uv = (centered * (1.0 + CRT_CURVATURE * r2)) * 0.5 + vec2<f32>(0.5, 0.5);

    // Draw clean black bezel outside curved screen bounds
    if (crt_uv.x < 0.0 || crt_uv.x > 1.0 || crt_uv.y < 0.0 || crt_uv.y > 1.0) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }

    // 2. Sample scene with RGB chromatic aberration (~1.0-1.5 px, slightly stronger near edges)
    let pixel_step = 1.0 / max(uniforms.resolution.x, 1.0);
    let radial = clamp(length(centered), 0.0, 1.414);
    let chroma_offset = (1.0 + 0.35 * radial) * pixel_step;

    let uv_r = clamp(crt_uv + vec2<f32>(chroma_offset, 0.0), vec2<f32>(0.0), vec2<f32>(1.0));
    let uv_b = clamp(crt_uv - vec2<f32>(chroma_offset, 0.0), vec2<f32>(0.0), vec2<f32>(1.0));

    let sample_r = textureSampleLevel(t_scene, s_scene, uv_r, 0.0).r;
    let sample_ga = textureSampleLevel(t_scene, s_scene, crt_uv, 0.0);
    let sample_b = textureSampleLevel(t_scene, s_scene, uv_b, 0.0).b;
    let raw_rgb = vec3<f32>(sample_r, sample_ga.g, sample_b);

    // 3. Apply 2D point lighting along curved world UVs before dithering and quantization
    let lit_rgb = apply_world_lighting(raw_rgb, crt_uv);

    // 4. Lock 4x4 Bayer dithering to curved virtual pixels and quantize to 16 levels per channel
    let virtual_res = max(uniforms.resolution / max(uniforms.virtual_scale, 1.0), vec2<f32>(1.0));
    let vcoord = floor(crt_uv * virtual_res);
    let bayer_val = get_bayer_4x4(u32(vcoord.x), u32(vcoord.y));
    let dither_offset = bayer_val * (CRT_DITHER_STRENGTH / CRT_COLOR_STEPS);
    let rgb_dithered = clamp(lit_rgb + vec3<f32>(dither_offset), vec3<f32>(0.0), vec3<f32>(1.0));
    var out_rgb = floor(rgb_dithered * CRT_COLOR_STEPS + 0.5) / CRT_COLOR_STEPS;

    // Slight contrast boost to deepen shadows while keeping text readable
    out_rgb = clamp((out_rgb - vec3<f32>(0.5)) * CRT_CONTRAST + vec3<f32>(0.5), vec3<f32>(0.0), vec3<f32>(1.0));

    // Strong horizontal scanline rhythm aligned to 288 virtual world scan rows
    let scan_wave = 0.5 + 0.5 * sin(crt_uv.y * CRT_VIRTUAL_SCAN_ROWS * 6.2831853);
    let scanline = 1.0 - CRT_SCANLINE_STRENGTH * (1.0 - scan_wave);

    // Subtle vertical RGB phosphor triad mask repeating every 3 physical pixels
    let triad = u32(in.position.x) % 3u;
    var phosphor = vec3<f32>(0.92, 0.92, 1.06);
    if (triad == 0u) {
        phosphor = vec3<f32>(1.06, 0.92, 0.92);
    } else if (triad == 1u) {
        phosphor = vec3<f32>(0.92, 1.06, 0.92);
    }
    out_rgb = out_rgb * scanline * phosphor;

    // Deeper corner vignette and soft border anti-aliasing at curved edge
    let dist = length(crt_uv - vec2<f32>(0.5, 0.5));
    let vignette = 1.0 - smoothstep(0.32, 0.78, dist) * CRT_VIGNETTE_STRENGTH;
    let edge_dist = min(min(crt_uv.x, 1.0 - crt_uv.x), min(crt_uv.y, 1.0 - crt_uv.y));
    let border_aa = smoothstep(0.0, 0.004, edge_dist);
    out_rgb = clamp(out_rgb * vignette * border_aa, vec3<f32>(0.0), vec3<f32>(1.0));

    return vec4<f32>(out_rgb, sample_ga.a);
}

//------------[Select active post-processing shader pass from uniform mode]-------------------
@fragment
fn fs_post(in: VertexOutput) -> @location(0) vec4<f32> {
    if (uniforms.shader_mode == MODE_CRT) {
        return shade_crt(in);
    }
    if (uniforms.shader_mode == MODE_PSX) {
        return shade_psx(in);
    }
    // Shader OFF with active lighting: crisp pixel-art with point lights only
    let sample = textureSampleLevel(t_scene, s_scene, in.uv, 0.0);
    let lit_rgb = clamp(apply_world_lighting(sample.rgb, in.uv), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(lit_rgb, sample.a);
}
