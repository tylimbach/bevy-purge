# Bevy rendering patch

Source snapshots: crates.io bevy_render 0.20.1, bevy_core_pipeline 0.20.1,
bevy_solari 0.20.1 and bevy_gltf 0.20.1, including their MIT and Apache
licenses. Registry archive checksums:

- bevy_render: 0c74591faf8ff1b84beb59e93f05b233a03c62d1cbc446874bd2231b72dde184
- bevy_core_pipeline: 2463cf477b683bfe8567c43142295d00ed980f8e2a293c0a69e2f9e10e9c0aaf
- bevy_solari: 17e09260dd2001f2aeccc671a27ca71fc78f4da211a128596f1014e44424960b
- bevy_gltf: 704ec362cc84b5e55e894cbf7500926728ae78aa465da576586185b2f1dce76e

Only source changes are render_resource/pipeline_cache.rs and
renderer/render_device.rs in bevy_render, upscaling/mod.rs in
bevy_core_pipeline, and the files each bevy_solari and bevy_gltf section below names. Cargo's normalized manifests are retained; registry
metadata, original per-crate lockfiles and workspace manifests are omitted.
Purge’s Cargo.lock pins application dependencies. No registry cache files are modified.

Changes: enable Bevy's worker task on macOS; stage shader updates with
try_lock instead of blocking extraction; keep the last working pipeline for
the same descriptor during reload; support holding compile admission for
readiness acceptance; allow explicit same-descriptor fragment-shader fallbacks;
trace actual driver pipeline creation boundaries;
remove upscaling's blocking queue drain (its existing Metal node clears
unready output). Render reloads retain their original descriptor; compute reloads retain upstream behavior;
this is not permission to reuse a pipeline across resource-layout changes.

bevy_render has an isolated test workspace: its upstream test dependencies
and tests never enter Purge's default workspace gate. Its own lockfile pins
those development-only dependencies; `just lock` refreshes it explicitly.
`just check` checks native worker dispatch and fallback compatibility
without a GPU. The formatting config retains
upstream's 2021 style edition.
just pipeline-surprise is GPU acceptance and must be supervised on this Mac.
PURGE_GPU=off remains mandatory for agents.

Retire the snapshots when upstream provides these behaviors, after the
readiness tests pass. Follow Bevy #10812, #26151, #26152 and wgpu #3794.
These changes do not establish that driver compilation is free of contention,
that every future variant is warmed, or that the earlier GPU freeze is fixed.

## bevy_solari: no per-frame work until a camera has Solari lighting

Purge adds `SolariPlugins` always (a GPU's features are known only after
plugins are added) and flips `SolariLighting` on a camera at runtime. Upstream,
the plugins run their systems every frame, used or not, and keep the scene's
acceleration structures and buffers forever. Patched, nothing of Solari runs
per frame until it is used. Its pipelines are still made at start, as
upstream makes them: Purge's load cover waits for them, so a flip on draws at
once, and they cost about 0.15 s of a warm start. Every changed block carries
a `// Purge:` or `/// Purge:` comment (imports aside).

1. **Lighting systems only while used** (`realtime/mod.rs`).
   `prepare_solari_lighting_resources` runs only while a render-world view has
   `SolariLighting`; `setup_raytracing_scene_needs_previous_frame_data` also
   while its resource exists, so it removes it once; `manage_prepass_double_buffers`
   only while a main-world camera has it; `extract_solari_lighting` only while
   either world has it (the render world's, so its removal is extracted).
2. **Scene systems only while used, and dropped on last** (`scene/mod.rs`).
   Every scene system (BLAS, TLAS, buffers, bind group) runs only while the
   render world holds a `RaytracingMesh3d`; the five scene extractors only
   while either world holds one. `begin_raytracing_scene` marks the state in
   use the first frame one exists. The frame the last one goes,
   `release_raytracing_scene` replaces `RaytracingSceneBindings`, `BlasManager`
   and `StandardMaterialAssets` with fresh ones (`RaytracingSceneBindings::from_world`
   makes its sampler and dummy buffer again) and drops the old after the GPU's
   submitted work, so no acceleration structure or buffer outlives its use. A
   removal read after the release finds no instance and is skipped.
3. **Materials taken whole on first use** (`scene/extract.rs`).
   `extract_raytracing_material_assets` runs only while the scene is used, so
   fresh state (empty `StandardMaterialAssets`) takes every `StandardMaterial`
   as it is now instead of waiting for asset events it missed.

What it leaves: the pipelines (made at start, by choice);
`RaytracingScenePlugin::finish` still ORs `BLAS_INPUT | STORAGE` into
`MeshAllocatorSettings::extra_buffer_usages` (a mesh's buffers must already
allow building an acceleration structure when one is used, unless every slab
were reallocated on first use); the start-time resources (bind group layouts,
a sampler, a 48-byte dummy buffer); and `SolariLightingPlugin::build`'s
`DefaultOpaqueRendererMethod::deferred()` (Purge puts the default back).

A consequence the user must meet: a mesh gets its BLAS only if it is extracted
while a `RaytracingMesh3d` exists, since BLAS building is driven by mesh asset
events, and a release drops every BLAS, so a mesh kept past a moment with no
`RaytracingMesh3d` is never traced again. Purge makes every mesh it traces
with its first instance and forgets them all whenever none stands
(`world::forget` in Purge). Render recovery (`RenderStartup` running again)
remakes the pipelines but not `RaytracingSceneInUse`: Purge has no recovery
path today; one would remove it first.

**When upstream makes it unnecessary:** a release whose Solari systems are
conditioned on use and whose scene state is released when unused. Then drop
the hunks, keep Purge's off guard (`Docs/systems/renderers.md` in Purge), and
check with its renderer guard tests and `just gpu preparation-check` that no
system of Solari's runs with the setting off.

**Reapplying on a new release:** `just repatch` applies it with the rest. On a
conflict, redo each numbered change against the new source by its intent:
condition each system on the same two tests (a view with `SolariLighting`; a
`RaytracingMesh3d` in the render world, or in either world for extractors);
release the scene's state when the last instance goes; take materials whole
when the state is fresh. Search the old patch for `Purge:` to see every place.

## bevy_gltf: a model's textures load in turn, not in an IO pool scope

`GltfLoader::load_gltf` loaded a glTF's textures, when it had two or more,
in `IoTaskPool::get().scope(..)`. The scope blocks its thread, and an IO
thread waiting there runs the pool's next queued task: often another
glTF's load, which opens its own scope. Loads nest, about 20 KiB each,
until the thread's stack overflows and the process aborts (bevy#15271;
the general case is bevy#21954). The change, upstream's pull request
bevy#26589 as it stands, always takes the loader's serial path: a
model's textures load one after another on its own task, and other
models still load in parallel. Only `src/loader/mod.rs` changes.

**Reapplying on a new release:** drop it if the release has bevy#26589
or another fix for bevy#15271; else remove the texture scope again so
every glTF takes the serial branch.

## Upgrading Bevy

Keep the upstream release pristine and our source delta in `tools/rendering.patch`.
Use Cargo’s cached official release archives (normalized manifests preserve
registry dependencies rather than accidentally pulling the entire Bevy Git workspace).
From this repository, run:

```
just repatch VERSION NEW_DIRECTORY CARGO_REGISTRY_SOURCE_DIRECTORY
```

This refuses an existing destination, checks every version, records registry
checksums in UPSTREAM.json, and requires the complete patch to apply before
creating the candidate. It never modifies the current checkout or registry.
If upstream changes conflict, edit the minimal delta against that release;
do not carry old crate files forward. If upstream implements a behavior,
remove that hunk and retain its regression coverage. Regenerate the source
patch from pristine upstream after any fix so this command stays authoritative.

In the candidate run `just lock` and `just check`. Review the source diff,
manifest/lock changes, upstream pipeline-cache ownership and readiness behavior.
In Purge update every patch revision together and the Bevy family, verify no
unused patches or duplicate Bevy families, and run PURGE_GPU=off just check.
Only Tyler runs pipeline-surprise and cold-start/frame-time acceptance on this
Mac. A clean patch application and CPU checks do not establish GPU correctness.
Publish a reviewed revision and pin its commit; never track a moving branch.
Retire individual hunks as upstream supplies them, then remove the fork entirely.
Patch releases are prompt updates; pre-1.0 minor releases still need plugin/API
migration. The patch is not a reason to stay on an old release.
