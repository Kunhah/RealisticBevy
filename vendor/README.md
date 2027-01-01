`bevy_render` is version 0.20.1 from crates.io with one change, marked "RealisticBevy" in `src/view/mod.rs`:
the multisampled picture can be read by shaders. `engine/src/resolve.rs` uses that to blend samples better.

When updating Bevy: copy the matching `bevy_render` here and make the same change. To do without it, remove the
`[patch.crates-io]` section from `Cargo.toml`. The engine notices and leaves out that step.
