# Tracked derived overrides

These patches are manual overrides for the port templates, not replacements for
original Add-On content. They are generated from the exact Git versions named
in `tools/test_derived_overrides.py` and are applied only to those versions.

- `gamemode_slayer-on_tick.patch`: the Slayer running-state victory-check gate
  from `09a6c3931^` to `09a6c3931`.
- `gamemode_slayer_ctf-last-known-drop.patch`: the CTF last-known carrier
  transform and drop path from `03034fecfcca03cdaa04cf8b3766d6f2718e2983`
  to the current template override.

The full import pipeline remains blocked by the missing Slayer source/core and
by the grouped-content layout divergence. These patches make the surgical
changes reproducible without committing generated original content. Apply them
to the matching template revision, then render/package through the normal
importer when that pipeline is available. Do not apply them to a different
source revision without reviewing the patch.
