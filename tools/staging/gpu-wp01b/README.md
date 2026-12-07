WP-01b staging: the MAINE GPU converter port (gpu.rs 1045 lines +
convert.wgsl), moved OUT of crates/app/src because enabling its slint
features (renderer-femtovg-wgpu + unstable-wgpu-30) trips a CARGO
FEATURE-RESOLVER PANIC (resolver/features.rs:325 "did not find features
for proc-macro2") on this toolchain, before any compilation starts.

Also material: MAINE itself ships the GPU path DISABLED (want_gpu =
false, main.rs:2436) because the wgpu-30 backend crashes in fullscreen
(0xC0000005) with the virtual IDDCX adapter on this very host.

Re-activation path: move both files back beside main.rs, register
`#[cfg(feature = "gpu")] mod gpu;`, restore the slint features, and solve
the resolver panic (a newer/older cargo, or the feature-graph tweak).
The vlc-wrapper vmem API (video_gpu.rs) stays grafted and compiled - the
CPU path is unaffected and remains the default.
