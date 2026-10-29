# Reapply only our source delta to official extracted release crates; destination must be new.
repatch version output source:
    python3 tools/repatch.py {{version}} {{output}} --source {{source}}

# Refresh the isolated CPU-test lockfile after reviewing an upstream bump.
lock:
    cargo generate-lockfile --manifest-path bevy_render/Cargo.toml

# CPU checks only. Purge's supervised pipeline-surprise covers rendering acceptance.
check:
    cargo test --manifest-path bevy_render/Cargo.toml --locked --profile fast --features multi_threaded --lib purge_pipeline_tests -- --nocapture
