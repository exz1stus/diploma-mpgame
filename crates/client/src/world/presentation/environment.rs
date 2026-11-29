//! A single world-camera pass for ambient light, ship light, and cold exposure.
use bevy::{
    asset::{embedded_asset, load_embedded_asset},
    camera::CameraUpdateSystems,
    core_pipeline::{Core2d, Core2dSystems, FullscreenShader},
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        extract_component::{
            ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin,
            UniformComponentPlugin,
        },
        render_resource::{
            binding_types::{texture_2d, uniform_buffer},
            *,
        },
        renderer::{RenderContext, ViewQuery},
        view::ViewTarget,
    },
    transform::TransformSystems,
};
use shared::inventory::survival::{SHIP_RADIUS, ThermalRisk};
use std::collections::HashMap;

use crate::{inventory::InventoryClient, player::camera::PlayerCamera, world::clock::WorldClock};

#[derive(Clone, Copy, Component, Default, ExtractComponent, ShaderType)]
struct EnvironmentLight {
    ambient: Vec4,
    /// Center in screen UVs and inverse radius along each axis.
    ship: Vec4,
    /// Twilight warmth, ship strength, frost strength.
    effects: Vec4,
}

pub(super) fn plugin(app: &mut App) {
    embedded_asset!(app, "environment.wgsl");
    app.register_required_components::<PlayerCamera, EnvironmentLight>()
        .add_plugins((
            ExtractComponentPlugin::<EnvironmentLight>::default(),
            UniformComponentPlugin::<EnvironmentLight>::default(),
        ))
        .add_systems(
            PostUpdate,
            update_light
                .after(TransformSystems::Propagate)
                .after(CameraUpdateSystems),
        );
    if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
        render_app
            .add_systems(RenderStartup, init_pipeline)
            .add_systems(
                Core2d,
                draw_light
                    .in_set(Core2dSystems::EarlyPostProcess)
                    .before(bevy_egui::render::egui_pass),
            );
    }
}

fn ship_glow(camera: &Camera, transform: &GlobalTransform) -> Option<Vec4> {
    let center: Vec3 = camera.world_to_ndc(transform, Vec3::ZERO)?;
    let radius = SHIP_RADIUS * 1.65;
    let east: Vec3 = camera.world_to_ndc(transform, Vec3::X * radius)?;
    let north: Vec3 = camera.world_to_ndc(transform, Vec3::Y * radius)?;
    let width = ((east.x - center.x) * 0.5).abs();
    let height = ((north.y - center.y) * 0.5).abs();
    (width > 0.0001 && height > 0.0001).then(|| {
        Vec4::new(
            0.5 + center.x * 0.5,
            0.5 - center.y * 0.5,
            width.recip(),
            height.recip(),
        )
    })
}

fn frost_target(risk: ThermalRisk) -> f32 {
    match risk {
        ThermalRisk::Safe => 0.0,
        ThermalRisk::Cold => 0.50,
        ThermalRisk::Severe => 0.86,
    }
}

fn update_light(
    mut camera: Single<(&Camera, &GlobalTransform, &mut EnvironmentLight), With<PlayerCamera>>,
    clock: Res<WorldClock>,
    inventory: Res<InventoryClient>,
    time: Res<Time<Real>>,
) {
    let (camera, transform, settings) = &mut *camera;
    let reading = clock.reading();
    let daylight = reading.map_or(1., |r| r.daylight);
    let twilight = reading.map_or(0., |r| r.twilight);
    let expedition = inventory.expedition_view();
    let glow = expedition
        .filter(|view| view.powered && daylight < 0.99)
        .and_then(|_| ship_glow(camera, transform));
    let frost = expedition.map_or(0., |view| frost_target(view.gear.thermal_risk()));
    let rate = if frost > settings.effects.z { 2.5 } else { 4.0 };
    let fade = 1. - (-rate * time.delta_secs()).exp();
    let frost = settings.effects.z.lerp(frost, fade);
    settings.ambient = Vec3::new(0.095, 0.185, 0.56)
        .lerp(Vec3::ONE, daylight)
        .extend(1.);
    settings.ship = glow.unwrap_or(Vec4::ZERO);
    settings.effects = Vec4::new(
        twilight,
        if glow.is_some() {
            (1. - daylight) * 0.92
        } else {
            0.
        },
        if frost < 0.001 { 0. } else { frost },
        0.,
    );
}

#[derive(Resource)]
struct LightingPipeline {
    layout: BindGroupLayoutDescriptor,
    shader: Handle<Shader>,
}

fn init_pipeline(mut commands: Commands, assets: Res<AssetServer>) {
    commands.insert_resource(LightingPipeline {
        layout: BindGroupLayoutDescriptor::new(
            "environment light inputs",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::FRAGMENT,
                (
                    texture_2d(TextureSampleType::Float { filterable: false }),
                    uniform_buffer::<EnvironmentLight>(true),
                ),
            ),
        ),
        shader: load_embedded_asset!(assets.as_ref(), "environment.wgsl"),
    });
}

fn draw_light(
    view: ViewQuery<(
        &ViewTarget,
        &EnvironmentLight,
        &DynamicUniformIndex<EnvironmentLight>,
    )>,
    pipeline: Res<LightingPipeline>,
    fullscreen: Res<FullscreenShader>,
    cache: Res<PipelineCache>,
    uniforms: Res<ComponentUniforms<EnvironmentLight>>,
    mut prepared: Local<HashMap<TextureFormat, CachedRenderPipelineId>>,
    mut ctx: RenderContext,
) {
    let (target, settings, index) = view.into_inner();
    // Warm the format while the menu/daylight camera is still neutral.
    let format = target.main_texture_format();
    let id = *prepared.entry(format).or_insert_with(|| {
        cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some("world lighting".into()),
            layout: vec![pipeline.layout.clone()],
            vertex: fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: pipeline.shader.clone(),
                targets: vec![Some(ColorTargetState {
                    format,
                    blend: None,
                    write_mask: ColorWrites::ALL,
                })],
                ..default()
            }),
            ..default()
        })
    });
    if settings.ambient.x >= 0.999 && settings.effects == Vec4::ZERO {
        return;
    }
    let (Some(pso), Some(uniform)) = (cache.get_render_pipeline(id), uniforms.uniforms().binding())
    else {
        return;
    };
    let write = target.post_process_write();
    let bindings = ctx.render_device().create_bind_group(
        "world lighting inputs",
        &cache.get_bind_group_layout(&pipeline.layout),
        &BindGroupEntries::sequential((write.source, uniform)),
    );
    let mut pass = ctx
        .command_encoder()
        .begin_render_pass(&RenderPassDescriptor {
            label: Some("world lighting"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: write.destination,
                depth_slice: None,
                resolve_target: None,
                ops: Operations::default(),
            })],
            ..default()
        });
    pass.set_pipeline(pso);
    pass.set_bind_group(0, &bindings, &[index.index()]);
    pass.draw(0..3, 0..1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shader_is_valid_and_uses_unfiltered_world_pixels() {
        let shader = include_str!("environment.wgsl")
            .replace("#import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput",
                "struct FullscreenVertexOutput { @builtin(position) position: vec4<f32>, @location(0) uv: vec2<f32> };");
        assert!(shader.contains("textureLoad("));
        let module = naga::front::wgsl::parse_str(&shader).unwrap();
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::default(),
        )
        .validate(&module)
        .unwrap();
    }

    #[test]
    fn severe_exposure_has_more_frost_than_ordinary_cold() {
        assert_eq!(frost_target(ThermalRisk::Safe), 0.);
        assert!(frost_target(ThermalRisk::Severe) > frost_target(ThermalRisk::Cold));
    }
}
