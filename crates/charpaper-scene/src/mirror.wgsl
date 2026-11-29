// A mirror: what its camera saw (mirror.rs), tinted by the material's base color and its
// texture, lit by nothing else. The camera's picture is already lit and exposed as the room
// is, and the scene camera tones both alike.

#import bevy_pbr::{
    forward_io::VertexOutput,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::main_pass_post_lighting_processing,
}

struct Reflection {
    clip_from_world: mat4x4<f32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> reflection: Reflection;
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var reflection_texture: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var reflection_sampler: sampler;

@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> @location(0) vec4<f32> {
    let pbr_input = pbr_input_from_standard_material(in, is_front);
    let clip = reflection.clip_from_world * vec4(in.world_position.xyz, 1.0);
    let uv = clip.xy / clip.w * vec2(0.5, -0.5) + vec2(0.5);
    let seen = textureSampleLevel(reflection_texture, reflection_sampler, uv, 0.0).rgb;
    let color = vec4(seen * pbr_input.material.base_color.rgb, 1.0);
    return main_pass_post_lighting_processing(pbr_input, color);
}
