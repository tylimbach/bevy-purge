# Bevy rendering patch

Source snapshots: crates.io bevy_render 0.20.1, bevy_core_pipeline 0.20.1 and
bevy_solari 0.20.1, including their MIT and Apache licenses. Registry archive
checksums:

- bevy_render: 0c74591faf8ff1b84beb59e93f05b233a03c62d1cbc446874bd2231b72dde184
- bevy_core_pipeline: 2463cf477b683bfe8567c43142295d00ed980f8e2a293c0a69e2f9e10e9c0aaf
- bevy_solari: 17e09260dd2001f2aeccc671a27ca71fc78f4da211a128596f1014e44424960b

Only source changes are render_resource/pipeline_cache.rs and
renderer/render_device.rs in bevy_render, and upscaling/mod.rs in
bevy_core_pipeline. Cargo's normalized manifests are retained; registry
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
