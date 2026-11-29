# Keyboard shortcuts — pointer

The full, verified shortcut reference now lives in **[`KEYBOARD_SHORTCUTS.md`](KEYBOARD_SHORTCUTS.md)**.

That file is generated from `crates/core/src/hotkeys.rs` by `tools/gen_shortcut_docs.py`, so it
cannot drift from the shipped bindings. Do not edit it by hand — edit the binding table and
re-run the generator:

```text
python tools/gen_shortcut_docs.py            # regenerate
python tools/gen_shortcut_docs.py --check    # fail if it is stale
```
