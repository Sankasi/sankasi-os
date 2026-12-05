# Window opacity (BL547)

Set exact application IDs in `~/.config/sankasi/desktop.json`:

```json
{"window_opacity_per_app": {"org.gimp.GIMP": 0.85, "foot": 0.6}}
```

The compositor reloads this map for existing windows. Removing an entry restores
full opacity, or the matching `opacity` in `window-rules.toml`. Values are bounded
to 0–1. Only client content is affected; compositor title bars remain readable.
Explicit opacity uses source-over blending instead of the automatic glass effect.
Snapshots and overview thumbnails use the same opacity. Unconfigured windows
keep their existing rendering path.
Client content keeps its premultiplied source alpha: the effective pixel alpha
is source alpha × app policy × committed surface multiplier. Restoring policy
and multiplier to 1 preserves translucent source pixels, including when rendering
onto a transparent target.

`SANKASI_WINDOW_ALPHA_MODIFIER=1` additionally advertises the experimental
`wp_alpha_modifier_v1` global. Root window surface multipliers are double buffered
and multiply the per-app policy; committing without a new buffer updates opacity,
and destroying the modifier restores its default on the next commit. This is
window-root support, not general layer/subsurface protocol conformance. The global
is off by default pending coordinator validation. The GPU scales RGB and alpha when drawing existing client textures (including
imported DMA buffers), keeping those textures original so repeated changes never
compound alpha; no new GPU allocation or scanout path is introduced.

Headless checks (no the test machine access):

```sh
cargo test -p sankasi-compositor --test bl547_window_opacity --test bl547_alpha_modifier
cargo test -p sankasi-compositor --lib bl547 -- --nocapture
```

These measure source-over pixels, snapshot alpha, real Wayland commit/destroy
requests and EGL readback, including an original buffer released to GPU residency
before a live policy change.
