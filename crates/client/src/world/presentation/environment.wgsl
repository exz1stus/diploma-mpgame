#import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput

struct EnvironmentLight {
    ambient: vec4<f32>,
    ship: vec4<f32>,
    effects: vec4<f32>,
}

@group(0) @binding(0) var scene: texture_2d<f32>;
@group(0) @binding(1) var<uniform> light: EnvironmentLight;

@fragment
fn fragment(input: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    // Exact texel lookup keeps the existing pixel-art sampling intact.
    let source = textureLoad(scene, vec2<i32>(input.position.xy), 0);
    let from_ship = (input.uv - light.ship.xy) * light.ship.zw;
    let lamp = (1.0 - smoothstep(0.20, 1.0, length(from_ship))) * light.effects.y;
    let twilight = mix(vec3<f32>(1.0), vec3<f32>(1.13, 0.91, 0.76), light.effects.x);
    let illumination = mix(light.ambient.rgb * twilight, vec3<f32>(1.02, 0.97, 0.86), lamp);
    var color = source.rgb * illumination + lamp * vec3<f32>(0.035, 0.026, 0.015);

    // Freeze the outer screen only. Quantized grain is static and never distorts the world.
    let grain_cell = floor(input.uv * vec2<f32>(240.0, 138.0));
    let grain = fract(dot(grain_cell, vec2<f32>(0.618, 0.414)));
    let edge = abs(input.uv * 2.0 - 1.0);
    let border = smoothstep(0.70, 1.02, max(edge.x, edge.y) + grain * 0.055);
    color = mix(color, vec3<f32>(0.43, 0.60, 0.73), border * light.effects.z * (0.44 + grain * 0.17));

    return vec4<f32>(color, source.a);
}
