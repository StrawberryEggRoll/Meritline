# Meritline 1.6.0 — The Native Hub

**One hub. Every achievement.**

### The Native Hub

- **Unified Achievement Hub:** the full-screen Hub is now the primary interface, replacing the original sidebar as the default entry point.
- **Six-tab navigation:** All, Unlocked, Locked, Pinned, Settings and About, with configurable previous and next tab shortcuts.
- **Integrated settings:** game-inspired controls, notification and interface settings, with contextual descriptions and interactive shortcut remapping.
- **Adaptive themes:** theme colors, gradients, selection states and controls now extend to the native Hub.
- **Expanded localization:** 29 new interface entries translated across all 14 supported languages.
- **Runtime compatibility:** improved native trophy integration for verified LARP, Clancy and VODKA builds.
- **Input fixes:** tab shortcuts no longer open Meritline while navigating the game's own settings.
- **Smaller DLL:** lossless compression of embedded background and QR resources; the release build is approximately 21.07 MiB, down from 32.80 MiB in the development build (35.8% reduction).
- **Validation:** all 109 automated tests passed.

The updater's real-world download and installation flow still requires validation with published release assets. Extended native pause lifecycle and memory testing is also pending.

## Updating

Close the game and replace `Achievements.dll` in your runtime's `mods` directory, or use the integrated updater once the stable release is available. Keep existing saves and local achievement data, as well as the supplied third-party notices.

## Build validation

- 109 automated tests passed; zero failures.
- Nine compiler warnings remain.
- Source commit: `677bfbb`.
- SHA-256: `7835657778bcb8a937870736f707af32d21a57dd2bceff053882e760b8f5ccf3`.

Every achievement matters.
