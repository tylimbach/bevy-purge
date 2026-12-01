mod binder;
mod blas;
mod extract;
mod types;

use bevy_asset::embedded_asset;
use bevy_shader::load_shader_library;
pub use binder::prepare_raytracing_scene_resources;
pub use binder::{RaytracingSceneBindings, RaytracingSceneNeedsPreviousFrameData};
pub use types::RaytracingMesh3d;

use crate::SolariPlugins;
use bevy_app::{App, Plugin};
use bevy_ecs::{
    query::With,
    resource::Resource,
    schedule::{
        common_conditions::{not, resource_exists},
        IntoScheduleConfigs, SystemCondition,
    },
    system::Query,
    world::{FromWorld, World},
};
use bevy_render::{
    mesh::{
        allocator::{allocate_and_free_meshes, MeshAllocatorSettings},
        RenderMesh,
    },
    render_asset::prepare_assets,
    render_resource::{update_sparse_buffers, BufferUsages},
    renderer::{RenderDevice, RenderGraph, RenderGraphSystems, RenderQueue},
    Extract, ExtractSchedule, GpuResourceAppExt, Render, RenderApp, RenderSystems,
};
use binder::{
    build_raytracing_tlas, prepare_raytracing_scene_bind_group, TlasInstanceSetupPipeline,
};
use blas::{compact_raytracing_blas, delete_raytracing_blas, prepare_raytracing_blas, BlasManager};
use extract::{
    extract_raytracing_environment_map_light, extract_raytracing_material_assets,
    extract_raytracing_scene_meshes_and_materials, extract_raytracing_scene_structural,
    extract_raytracing_scene_transforms, ExtractedEnvironmentMapLight, StandardMaterialAssets,
};
use tracing::warn;

/// Creates acceleration structures and binding arrays of resources for raytracing.
pub struct RaytracingScenePlugin;

impl Plugin for RaytracingScenePlugin {
    fn build(&self, app: &mut App) {
        load_shader_library!(app, "brdf.wesl");
        load_shader_library!(app, "bindings.wesl");
        load_shader_library!(app, "sampling.wesl");
        embedded_asset!(app, "binder/setup_tlas_instances.wesl");
    }

    fn finish(&self, app: &mut App) {
        let render_app = app.sub_app_mut(RenderApp);

        let render_device = render_app.world().resource::<RenderDevice>();
        let features = render_device.features();
        if !features.contains(SolariPlugins::required_wgpu_features()) {
            warn!(
                "RaytracingScenePlugin not loaded. GPU lacks support for required features: {:?}.",
                SolariPlugins::required_wgpu_features().difference(features)
            );
            return;
        }

        render_app
            .world_mut()
            .resource_mut::<MeshAllocatorSettings>()
            .extra_buffer_usages |= BufferUsages::BLAS_INPUT | BufferUsages::STORAGE;

        render_app
            .init_resource::<ExtractedEnvironmentMapLight>()
            .init_gpu_resource::<BlasManager>()
            .init_gpu_resource::<StandardMaterialAssets>()
            .init_gpu_resource::<RaytracingSceneBindings>()
            .init_gpu_resource::<TlasInstanceSetupPipeline>()
            .add_systems(
                ExtractSchedule,
                (
                    extract_raytracing_scene_structural,
                    extract_raytracing_scene_transforms,
                    extract_raytracing_scene_meshes_and_materials,
                    extract_raytracing_material_assets,
                    extract_raytracing_environment_map_light,
                )
                    .run_if(raytracing_meshes_in_either_world),
            )
            // Purge: nothing of the scene runs while no `RaytracingMesh3d` exists, and its state
            // is made the first frame one does and dropped when the last one goes.
            .add_systems(
                Render,
                (
                    release_raytracing_scene.run_if(
                        resource_exists::<RaytracingSceneInUse>.and_then(not(scene_in_use)),
                    ),
                    begin_raytracing_scene.run_if(
                        scene_in_use.and_then(not(resource_exists::<RaytracingSceneInUse>)),
                    ),
                )
                    .in_set(RenderSystems::PrepareAssets)
                    .before(prepare_raytracing_blas),
            )
            .add_systems(
                Render,
                (
                    prepare_raytracing_blas
                        .in_set(RenderSystems::PrepareAssets)
                        .before(prepare_assets::<RenderMesh>)
                        .after(allocate_and_free_meshes),
                    compact_raytracing_blas
                        .in_set(RenderSystems::PrepareAssets)
                        .after(prepare_raytracing_blas),
                    prepare_raytracing_scene_resources.in_set(RenderSystems::PrepareResources),
                    prepare_raytracing_scene_bind_group.in_set(RenderSystems::PrepareBindGroups),
                )
                    .run_if(scene_in_use),
            )
            .add_systems(
                RenderGraph,
                (
                    build_raytracing_tlas
                        .after(update_sparse_buffers)
                        .in_set(RenderGraphSystems::Begin),
                    delete_raytracing_blas.in_set(RenderGraphSystems::Finish),
                )
                    .run_if(scene_in_use),
            );
    }
}

/// Purge: present while the scene's state was made for a `RaytracingMesh3d`.
#[derive(Resource)]
struct RaytracingSceneInUse;

/// Purge: whether the render world holds a `RaytracingMesh3d`.
fn scene_in_use(instances: Query<(), With<RaytracingMesh3d>>) -> bool {
    !instances.is_empty()
}

/// Purge: whether either world holds a `RaytracingMesh3d` (the render world's, so that removing
/// the last one is extracted).
fn raytracing_meshes_in_either_world(
    main: Extract<Query<(), With<RaytracingMesh3d>>>,
    render: Query<(), With<RaytracingMesh3d>>,
) -> bool {
    !main.is_empty() || !render.is_empty()
}

/// Purge: the first frame a `RaytracingMesh3d` exists, marks the scene's state as in use.
fn begin_raytracing_scene(world: &mut World) {
    world.insert_resource(RaytracingSceneInUse);
}

/// Purge: the frame the last `RaytracingMesh3d` is gone, drops every acceleration structure,
/// buffer and mirrored material once the GPU is done with them, leaving fresh state for the next
/// use. A removal read after it finds no instance and is skipped.
fn release_raytracing_scene(world: &mut World) {
    world.remove_resource::<RaytracingSceneInUse>();
    let held = (
        world.remove_resource::<RaytracingSceneBindings>(),
        world.remove_resource::<BlasManager>(),
        world.remove_resource::<StandardMaterialAssets>(),
    );
    let fresh = RaytracingSceneBindings::from_world(world);
    world.insert_resource(fresh);
    world.init_resource::<BlasManager>();
    world.init_resource::<StandardMaterialAssets>();
    world
        .resource::<RenderQueue>()
        .on_submitted_work_done(move || drop(held));
}
