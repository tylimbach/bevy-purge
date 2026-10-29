# Bevy rendering patch

Source snapshots: crates.io bevy_render 0.20.1 and bevy_core_pipeline 0.20.1,
including their MIT and Apache licenses. Registry archive checksums:

- bevy_render: 0c74591faf8ff1b84beb59e93f05b233a03c62d1cbc446874bd2231b72dde184
- bevy_core_pipeline: 2463cf477b683bfe8567c43142295d00ed980f8e2a293c0a69e2f9e10e9c0aaf

Only source changes are render_resource/pipeline_cache.rs and
renderer/render_device.rs in bevy_render, and upscaling/mod.rs in
bevy_core_pipeline. Cargo's normalized manifests are retained; registry
metadata, original per-crate lockfiles and workspace manifests are omitted.
The root Cargo.lock pins dependencies. No registry cache files are modified.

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
those development-only dependencies; just pipeline-deps refreshes it explicitly.
just pipeline-unit checks native worker dispatch and fallback compatibility
without a GPU, sharing target/ build artifacts. The formatting config retains
upstream's 2021 style edition.
just pipeline-surprise is GPU acceptance and must be supervised on this Mac.
PURGE_GPU=off remains mandatory for agents.

Retire the snapshots when upstream provides these behaviors, after the
readiness tests pass. Follow Bevy #10812, #26151, #26152 and wgpu #3794.
These changes do not establish that driver compilation is free of contention,
that every future variant is warmed, or that the earlier GPU freeze is fixed.
