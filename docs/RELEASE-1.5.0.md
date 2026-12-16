# Meritline v1.5.0

- Pause-menu achievement hub, separate from the existing sidebar.
- Xbox and PlayStation achievement presentation, pinned achievements, 14 supported languages, community QR and credits.
- Pause-hub navigation feedback and focus recovery.
- Stable release checks, explicit download confirmation and SHA-256 verification; replacement only after the running host exits, with backup and rollback on replacement failure.
- Retains adaptive achievement capture and cross-port storage from the main branch.

## Build and release

Follow the Windows prerequisites in BUILD.md. Run powershell -NoProfile -ExecutionPolicy Bypass -File .\Build.ps1.
Build.ps1 compiles vendored MinHook C sources with MSVC x64 and the existing WebView2 host, runs the offline updater tests and the Rust test suite, then produces dist/Achievements.dll, its SHA-256 file, the release tag and third-party notices.

Cargo.toml and Cargo.lock are the version source. For a future stable release update the Cargo package version and regenerate the lockfile, then build. Use the matching tag (v1.5.0 for this release). Publish a stable, non-draft GitHub release with the raw asset named exactly Achievements.dll and verify its API digest; include the checksum and third-party notices. Do not publish until the clean build and in-game regression tests pass, and redistribution rights for embedded assets have been verified.

Check both sidebar and pause hub, keyboard/controller navigation, Xbox and PlayStation themes, background/focus recovery, the community page, all languages, and the updater with no newer stable release. A later version is required to exercise a real update from 1.5.0.
