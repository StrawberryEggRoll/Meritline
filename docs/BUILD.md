# Building Meritline 1.3.0 on Windows x64

Install Git, Rust (MSVC x64 target), Visual Studio Build Tools with Desktop development with C++, and the Microsoft Edge WebView2 Runtime. `Build.ps1` downloads the pinned WebView2 SDK 1.0.2849.39 from NuGet if needed; pass `-WebViewSdk` to use a local SDK.

The console renderers are intentionally not distributed with this source preparation kit. Provide authorized compatible `playstation-renderer.html` and `xbox-renderer.html` in `private-assets/web/` (or pass `-RendererDir`). These must expose `meritlinePlay`, `meritlineClear` and the Xbox positioning API used by `renderer/web/host.html`. For personal development, the working FIX11 renderer inputs are in that package's `payload/web_assets/` directory. Do not publish them until their licensing and bundled assets have been reviewed.

The six PCM16 WAVs are included in `assets/audio/`: `xbox-normal.wav`, `xbox-rare.wav`, `xbox-mythic.wav`, `ps4.wav`, `ps5.wav`, `ps5-platinum.wav`. Missing or invalid audio stops the build. Pass `-AudioDir` to use authorized replacements. No audio is downloaded automatically.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\Build.ps1
```

The build compiles the helper, embeds it into the Rust DLL, runs Rust tests, then outputs `dist/Achievements.dll`. No WebView2 initialization inside LARP. The generated helper and copied embedding resources in `src/isolated_assets/` are ignored by Git; the WAV inputs in `assets/audio/` are tracked. The release DLL embeds the supplied assets; **do not redistribute it until you have verified redistribution rights for every embedded asset**.

Windows compilation and in-game testing are required for this consolidated build. Keep your known-good DLL outside the mods folder. Close the game before replacing the DLL.

---

# Building Meritline for Linux (`x86_64-unknown-linux-gnu` / PengVIn ABI v1.6)

No external crate dependencies or WebView2 SDK are required on Linux.

```sh
cargo build --release --target x86_64-unknown-linux-gnu
```

Verify the `pengvin_mod_entry` symbol is exported:

```sh
nm -D target/x86_64-unknown-linux-gnu/release/libachievements.so | grep pengvin_mod_entry
```

Drop `target/x86_64-unknown-linux-gnu/release/libachievements.so` into PengVIn's `asi` folder (`config.toml`: `[dev] asi = "/path/to/asi"`).
