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

### Community / native build

No private renderer inputs or WebView2 SDK are needed for this build. Install Rust stable and a native C toolchain/linker. The plugin uses Pango/Cairo for consistent text rendering across ASCII and Unicode, honoring theme font families and weights when installed. Debian/Ubuntu: `sudo apt install libpangocairo-1.0-0 fonts-dejavu-core fonts-noto-cjk fonts-liberation`. Other distributions use equivalent packages. If Pango is unavailable, it falls back to the original HUD font. Missing glyph fonts may still affect some languages.

```sh
rustup target add x86_64-unknown-linux-gnu
cargo test --locked --target x86_64-unknown-linux-gnu --lib
cargo build --locked --release --target x86_64-unknown-linux-gnu --lib
nm -D target/x86_64-unknown-linux-gnu/release/libachievements.so | grep pengvin_mod_entry
sha256sum target/x86_64-unknown-linux-gnu/release/libachievements.so
```

Copy the resulting `libachievements.so` into the PengVIn ASI directory (`config.toml`: `[dev] asi = "/path/to/asi"`).


### Experimental Full Linux build (authorized renderer inputs)

The Full build embeds the same authorized renderer HTML inputs as Windows.
Place those two files under `private-assets/web/`, then build:

```sh
cargo build --locked --release --target x86_64-unknown-linux-gnu --lib --features linux-web-toasts
```

The release workflow retrieves the HTML via the existing repository secrets.
Neither a GitHub token nor a copy of the source HTML is required on the client.
The compiled library includes the HTML bytes, so they are recoverable from it;
only distribute the Full build to recipients authorized to receive these resources.

On Debian/Ubuntu, install the optional runtime for styled notifications:

```sh
sudo apt install python3-gi python3-gi-cairo gir1.2-gtk-3.0 gir1.2-webkit2-4.1
```

On Arch Linux (or an Arch-based distribution), the equivalent packages are
`gtk3`, `webkit2gtk-4.1`, `python-gobject` and `python-cairo`.
Check the distribution's package names before installing. Use the following
runtime check on any distribution:

```sh
/usr/bin/python3 -c "import gi; gi.require_version('Gtk','3.0'); gi.require_version('WebKit2','4.1'); gi.require_foreign('cairo'); from gi.repository import Gtk, WebKit2; print('WebKitGTK OK')"
```

If styled notifications fail, check `achievements.log` for `WEB183`:
missing runtime libraries, no GTK display and no usable renderer frame
are distinguished in the helper exit diagnostics.

The isolated browser draws offscreen and sends RGBA frames into the PengVIn
canvas; the game's existing audio path remains responsible for sounds. This
experimental renderer needs a working graphical session and system
`/usr/bin/python3`. It falls back to the native notification when startup or
the first frame fails. The first preview can take several seconds. No WebView2
or separate Meritline executable is installed. Wayland/Xwayland and real-game
behavior still require validation on target systems.

The workflow publishes separate `linux-community-test` and
`linux-release-assets` artifacts. Only the latter has the optional renderer
feature. The CI smoke checks exercise the frame protocol using synthetic and
authorized HTML, but do not replace in-game validation.


## Steam Guide button compatibility

Meritline can read the Guide button through the native Windows
XInput runtime independently of the game's local XInput library.

If pressing Guide opens both Meritline and the Steam Overlay:

1. Open Steam Settings > Controller > Advanced Settings.
2. Disable Guide Button Chord Shortcuts.
3. Keep Steam Input enabled if desired.
4. Keep the Steam Overlay enabled for Shift+Tab.

Meritline does not modify Steam settings automatically.

The native Guide reader is optional and does not replace the
host's XInput, Sony HID or SDL3 controller support.

## Linux controller and notification troubleshooting (TEST05)

The PengVIn path polls pad state before Guide extras, even at startup. It can
also read Guide from an already loaded, dynamically linked SDL3 library and
existing opened gamepads. No SDL initialization, device opening, input grabbing,
or Steam configuration changes are performed by Meritline. A host that does not
expose/open a controller yet, or Steam that consumes Guide before the host/SDL
receives it, can still prevent Guide from being observed. Disable Steam's Guide
Button Chord Shortcuts and retest; if Steam still consumes Guide, use an alternate
controller binding or the native pause-menu row.

The left analog stick uses the existing navigation dead zone and vertical
repeat rules. Return it to neutral after opening the Hub before moving it.
Only the full Hub is affected. Digital bindings remain unchanged.

For testing, close and restart the game after replacing the library and capture
the first Guide press before touching other buttons. In the plugin data directory:

```sh
grep -E 'LIN183|WEB183' achievements.log | tail -80
```

`LIN183 Guide` shows the host connection mask, Guide mask and optional SDL
Guide state (None means no already-open SDL gamepad was readable). `LIN183 Hub
render` reports drawn frames versus software rebuilds on close. Compare frame
times with the same save, graphics settings, scene and mods across repeated
runs. This is a caching change, not a guaranteed FPS improvement.

For Xbox/PS4/PS5 notifications, test the **Full** artifact in-game after the
WebKitGTK runtime check above succeeds. Community artifacts deliberately use
native notifications. A missing system renderer still falls back to Meritline.
