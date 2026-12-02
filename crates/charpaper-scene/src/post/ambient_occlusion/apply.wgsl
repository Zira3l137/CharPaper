// The picture multiplied by how much of each pixel the occlusion leaves visible. The blend does
// the multiplying (see pass.rs), so this only hands over the visibility.

#import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput

@group(0) @binding(0) var ambient_occlusion: texture_2d<f32>;

@fragment
fn apply(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let visibility = textureLoad(ambient_occlusion, vec2<i32>(in.position.xy), 0).r;
    return vec4(vec3(visibility), 1.0);
}
