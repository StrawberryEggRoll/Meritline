# Building Meritline

## Windows x64

Install Git, Rust (MSVC x64 target) and Visual Studio Build Tools with Desktop development with C++. All builds run Rust tests and produce a SHA-256 checksum. Close the game before replacing any installed DLL, and keep a backup outside the mods directory.

### Community Build (public sources)

```powershell
rustup target add x86_64-pc-windows-msvc
powershell -NoProfile -ExecutionPolicy Bypass -File .\Build.ps1 -Community
```

Output: `dist-community/Achievements.dll`. Native achievement tracking, Hub, default notifications and existing input paths are included. Private HTML renderers and the separate WebView2 helper are not built or embedded. Console notification preferences are not overwritten; the effective notification style is Meritline. The build does not need a token or WebView2 SDK. Do not publish this artifact as the official Full Build.

### Full Build (authorized renderer inputs)

Provide compatible, authorized `playstation-renderer.html` and `xbox-renderer.html` under `private-assets/web/` or pass `-RendererDir`. The Full Build requires Edge WebView2 Runtime to play console notifications. The build script downloads the pinned WebView2 SDK 1.0.2849.39 from NuGet if needed; use `-WebViewSdk` for a local SDK.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\Build.ps1
```

Output: `dist/Achievements.dll`, checksum, release tag and notices. The official workflow uses repository secrets to retrieve authorized renderer inputs; never put tokens into source or logs. Verify redistribution rights for every embedded resource before publishing.

Both modes compile MinHook, use the repository PCM16 inputs, run tests, and build a native DLL. No installation occurs by default. `-SkipInstall` is retained for CI. To opt in to installation, specify a real, existing mods directory (after closing the game):

```powershell
.\Build.ps1 -InstallDir 'D:\Games\YourPort\mods'
```

The helper is cached under `%LOCALAPPDATA%\Meritline\ToastHost\slot-0` through `slot-7`. Slots are reused and protected by game/host leases; files from earlier releases in TEMP are not automatically deleted. Do not manually delete an active cache.

## Linux x86_64 (PengVIn ABI v1.6)

No private Windows renderer inputs or WebView2 SDK are needed. Install Rust stable and a native C toolchain/linker. For non-ASCII text outside the PengVIn HUD atlas, the plugin optionally uses the system Pango/Cairo runtime and installed fonts (Debian/Ubuntu example: `sudo apt install libpangocairo-1.0-0 fonts-dejavu-core fonts-noto-cjk`). Other distributions use their equivalent packages. If the library is unavailable, the existing HUD text path remains available; missing fonts may still affect some languages.

```sh
rustup target add x86_64-unknown-linux-gnu
cargo test --locked --target x86_64-unknown-linux-gnu --lib
cargo build --locked --release --target x86_64-unknown-linux-gnu --lib
nm -D target/x86_64-unknown-linux-gnu/release/libachievements.so | grep pengvin_mod_entry
sha256sum target/x86_64-unknown-linux-gnu/release/libachievements.so
```

Copy the resulting `libachievements.so` into the PengVIn ASI directory (`config.toml`: `[dev] asi = "/path/to/asi"`).
