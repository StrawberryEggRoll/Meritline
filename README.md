# Meritline

**Every achievement matters.**

[![Download Meritline](https://img.shields.io/badge/Download-Meritline-107C10?style=for-the-badge&logo=github)](https://github.com/iamdopamine/Meritline/releases)
[![Releases](https://img.shields.io/badge/View-Releases-24292e?style=for-the-badge&logo=github)](https://github.com/iamdopamine/Meritline/releases)
[![Rust](https://img.shields.io/badge/Built%20with-Rust-orange?style=for-the-badge&logo=rust)](https://www.rust-lang.org/)
[![Follow on X](https://img.shields.io/badge/Follow-@IamDopamine__-000000?style=for-the-badge&logo=x&logoColor=white)](https://x.com/IamDopamine_)
[![Join our Fluxer](https://img.shields.io/badge/Join%20our%20Community-Fluxer-5865F2?style=for-the-badge)](https://fluxer.gg/l3UV92ZY)

A native, lightweight achievement overlay for unofficial GTA VI PC runtimes, designed to restore the console achievement experience on PC.

Meritline brings real-time achievement tracking, native controller navigation, unlock notifications, automatic localization and customizable themes into a minimal, standalone plugin. Browse your achievements while the game continues running in the background, without opening its pause menu.

No external launcher. No separate overlay installation. Just play.

<img width="1795" height="977" alt="image" src="https://github.com/user-attachments/assets/0ca5d315-21ca-4d1d-8d34-9c23209ff131" />




---

## What's New in v1.3.0

A more authentic console achievement experience, with greater control over how every unlock is celebrated.

- **Four notification styles:** Meritline, Xbox Series X|S, PlayStation 5 and PlayStation 4.
- **Console-style animations:** distinct unlock and rarity animations, including Xbox rare and mythic achievements and PlayStation platinum trophies.
- **Notification audio:** dedicated Xbox, PS4 and PS5 sounds embedded in the release DLL, with adjustable volume.
- **Isolated notification renderer:** a preloaded WebView2 helper runs outside the game process to improve responsiveness and avoid initializing WebView2 inside the game.
- **PlayStation input improvements:** expanded native HID report handling and PS button detection for DualSense, DualSense Edge and DualShock 4.
- **Experimental DS4Windows support:** improved handling of controller input paths; physical device and virtual controller compatibility still require community testing.
- **Adaptive input isolation:** improved blocking of recognized controller input paths while the overlay is open.
- **Interface customization:** existing themes, panel positioning, notification positioning, duration and configurable shortcuts are retained.

Existing achievement progress and settings are retained. The release is still distributed as a single `Achievements.dll`.

See [Releases](https://github.com/iamdopamine/Meritline/releases) for available precompiled builds.

## Features

### Native Achievement Tracking

- Real-time achievement detection.
- Automatic recovery of previously unlocked achievements when the game resends their progress.
- Partial achievement progress tracking.
- 54 tracked achievements and 1,000 local Gamerscore.
- Persistent local achievement storage.
- Offline functionality.

### Minimalist Interface

- Clean, full-height sidebar with compact achievement entries.
- Achievement artwork, descriptions and progress indicators.
- Four selectable notification styles with dedicated unlock animations and sounds.
- Smooth, subtle transitions.
- Top navigation bar with trophy and settings icons.
- Button prompts that reflect the configured navigation shortcuts.
- Themes as plain-text files that you can edit and share.

### Native Settings

All preferences can be changed directly inside Meritline using a controller, keyboard or mouse.

| Category | Options |
|---|---|
| Controls | Open/close shortcuts, Achievements and Settings navigation shortcuts, Xbox/PlayStation prompt style, optional controller opening shortcut. |
| Notifications | Unlock alerts, notification style, sound, volume, position, duration and test notification. |
| Interface | Overlay scale and opacity, panel side, theme and a shortcut to the themes folder. |

Select a shortcut, press the desired supported key or controller button combination, and release it to save. Conflicting or reserved shortcuts are rejected. Preferences can be restored independently in each category without resetting achievements.

Settings are stored automatically in the current user's Windows Registry (`HKEY_CURRENT_USER\Software\Meritline`). No external configuration application or manual configuration file is required. Optional theme files can be edited or shared separately.

**Notification position** puts unlock notifications in one of the four corners of the game window. If the panel is open on the same side, the notification shows next to the panel. **Panel side** docks the panel to the left or right edge of the game window.

### Controller Integration

The Xbox Guide or PlayStation PS button opens the overlay by default when detected. This shortcut can be changed or disabled while keyboard access remains available.

Meritline automatically switches between keyboard and controller button prompts according to the most recent UI input. Xbox and PlayStation button artwork can be selected under **Settings → Controls**. Native PlayStation digital input is read directly through Windows HID.

### Live Overlay and Input Isolation

Opening Meritline no longer triggers the game's pause menu. On supported runtimes, the overlay isolates game input while the panel is open, so you can browse achievements and settings without moving your character or navigating the game's own menus. The game continues running in real time, and controls are released when the panel closes.

Input isolation is adaptive and only activates on verified runtime input paths. It has been tested on the development setup, but some runtime builds or controller configurations may still allow input to reach the game. The plugin does not pause or resume the game on your behalf. If input isolation is incomplete on your setup, please report your runtime version and `achievements.log`.

## Localization

Meritline follows the language saved by the game, not the Windows language or the runtime's F10 menu language. Achievement names, descriptions, settings and notification text share the same locale.

| Language | Achievement catalog | Interface catalog |
|---|---|---|
| English | Included | Included |
| Portuguese (Brazil) | Included | Included |
| Portuguese (Portugal) | Included | Included |
| Spanish | Included | Included |
| French | Included | Included |
| German | Included | Included |
| Italian | Included | Included |
| Russian | Included | Included |
| Polish | Included | Included |
| Korean | Included | Included |
| Simplified Chinese | Included | Included |
| Traditional Chinese | Included | Included |
| Japanese | Included | Included |
| Turkish | Included | Included |

To change the overlay language, select your preferred language in the game's settings and apply the changes. Meritline periodically checks the saved game profile. If the game has not saved the preference, restart the game. English is used until a supported language is detected.

Unlocked achievements, Gamerscore and progress remain unchanged when switching languages.

Automatic game-language detection has been validated for English and Brazilian Portuguese. Other language mappings and translations require further in-game validation.

## Installation

### Precompiled Release

[![Download Achievements.dll](https://img.shields.io/badge/Download-Achievements.dll-107C10?style=for-the-badge&logo=github)](https://github.com/iamdopamine/Meritline/releases)

1. Download `Achievements.dll` from the desired [release](https://github.com/iamdopamine/Meritline/releases). Keep any notices supplied with the release.
2. Make sure your compatible runtime is installed and configured.
3. Close the game and place the DLL inside the runtime's `mods` directory, replacing any previous Meritline DLL.
4. Launch the game normally.

```text
Runtime/
├── bin/
├── cache/
├── data/
└── mods/
    └── Achievements.dll
```

No additional overlay installer or compilation is required when using a precompiled release. The plugin is loaded automatically by the runtime. Console notification sounds and the notification helper are embedded in the DLL. Console notification styles require the Microsoft Edge WebView2 Runtime on Windows.

## Building from Source

The source code is publicly available for transparency, community contributions, security review and independent compilation.

### Requirements

- Windows 10 or Windows 11 (64-bit).
- [Git](https://git-scm.com/downloads).
- [Rust](https://rustup.rs/) stable toolchain.
- [Visual Studio C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the **Desktop development with C++** workload and Windows SDK.
- [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/).
- Internet access for Rust dependencies and the WebView2 SDK, unless already available locally.
- Compatible notification renderer HTML inputs (see below).

### Clone the Repository

Open PowerShell and run:

```powershell
git clone https://github.com/iamdopamine/Meritline.git
cd Meritline
```

### Configure the Rust Toolchain

```powershell
rustup update stable
rustup default stable
rustup target add x86_64-pc-windows-msvc
```

### Prepare the Notification Resources

All six notification WAV files are included in `assets/audio/`. The build validates and embeds them automatically. No separate audio setup is required.

Create the local renderer directory:

```powershell
New-Item -ItemType Directory -Force private-assets/web | Out-Null
```

Place authorized, Meritline-compatible `playstation-renderer.html` and `xbox-renderer.html` in `private-assets/web/`. The renderers must implement the `meritlinePlay`, `meritlineClear` and Xbox positioning interfaces used by `renderer/web/host.html`.

```text
Meritline/
  Build.ps1
  Cargo.toml
  Cargo.lock
  src/
  renderer/
  assets/audio/
    xbox-normal.wav
    xbox-rare.wav
    xbox-mythic.wav
    ps4.wav
    ps5.wav
    ps5-platinum.wav
  private-assets/web/
    playstation-renderer.html
    xbox-renderer.html
```

Only the renderer inputs still need to be supplied separately. Users of the precompiled DLL do not need any additional files.


### Compile

From the repository root, run:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\Build.ps1
```

The build script automatically downloads the pinned WebView2 SDK (1.0.2849.39) if needed, compiles the separate C++ notification host, embeds the host and all six notification sounds into the Rust library, runs the automated tests and builds the release DLL.

Once compilation completes successfully, the DLL will be available at:

```text
dist\Achievements.dll
```

The script prints `Build OK` and the SHA-256 hash of the resulting DLL. Copy the DLL into your runtime's `mods` directory. Make sure the game is closed before replacing an existing DLL.

If you keep the inputs in a different directory, specify their paths:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\Build.ps1 -RendererDir "D:\MeritlineAssets\web" -AudioDir "D:\MeritlineAssets\audio"
```

Use `-WebViewSdk` with the extracted local SDK directory to build without downloading the SDK again. See [the detailed build guide](docs/BUILD.md) for additional information.

### Running Tests

The build script runs the tests automatically. After running it to generate the embedded assets, you can run the Rust tests independently:

```powershell
cargo test --locked --target x86_64-pc-windows-msvc --lib
```

The v1.3.0 release build passed all 59 automated tests, including achievement storage, localization, layout, audio processing and simulated PlayStation USB/Bluetooth reports. Automated tests do not replace real-controller compatibility testing.

### Source Code Transparency

Users are encouraged to inspect the implementation, report issues and compile their own binaries. Independent builds may differ from the published DLL due to compiler versions, source revisions, build inputs and build environments.

## Controls

The following are the default controls for v1.3.0. Opening and top navigation shortcuts can be customized in Settings.

| Action | Xbox / XInput | PlayStation | Keyboard |
|---|---|---|---|
| Open / close overlay | Xbox Guide | PS button | Ctrl + Shift + F8 |
| Open Achievements | LB | L1 | Q |
| Open Settings | RB | R1 | E |
| Previous achievement page | D-Pad Left / Up | D-Pad Left / Up | Page Up / Left / Up |
| Next achievement page | D-Pad Right / Down | D-Pad Right / Down | Page Down / Right / Down |
| Navigate settings | D-Pad Up / Down | D-Pad Up / Down | Up / Down |
| Adjust a setting | D-Pad Left / Right | D-Pad Left / Right | Left / Right |
| Select | A | Cross | Enter |
| Go back in Settings | B | Circle | Backspace |
| Close from Achievements | B | Circle | Configured opening shortcut |

Mouse users can click the trophy and settings tabs and interact directly with settings rows. The top navigation shortcuts work from within settings categories as well.

### Native PlayStation Controller Support

DualSense and DualSense Edge controllers can provide digital overlay input directly through Windows HID, including PS, D-Pad, face and shoulder buttons. Version 1.3.0 adds experimental support for DualShock 4 report formats and DS4Windows configurations.

Connect your controller and press the PS button to open Meritline using the default shortcut when the button is detected. Select the PlayStation icon style under **Settings → Controls** for the corresponding button artwork.

USB is recommended for troubleshooting. Basic and extended Bluetooth report handling has been expanded, but additional physical-controller testing is needed. DS4Windows profiles and HidHide may affect PS/Guide button detection; use the keyboard shortcut if the opening button is unavailable. Input isolation also depends on the runtime and controller input path.

This feature provides overlay navigation; it does not add game-wide controller support, adaptive triggers or haptics.

### Notification Preview and Recovery

| Shortcut | Action |
|---|---|
| Ctrl + Shift + Alt + T | Preview unlock notification |
| Ctrl + Shift + Alt + F8 | Open Settings using the reserved recovery shortcut |

A notification can also be previewed under **Settings → Notifications → Test notification**. Preview notifications do not modify achievement progress or Gamerscore.

## Xbox Game Bar

Windows may open Xbox Game Bar when the Xbox Guide button is pressed. To avoid this conflict, disable the controller shortcut under **Windows Settings → Gaming → Game Bar**, or change/disable the controller opening shortcut in Meritline.

Meritline does not require Xbox Game Bar to be uninstalled.

## Save Data and Runtime Updates

Meritline captures achievement events directly from the game. Previously unlocked achievements can be recovered when loading an existing save if the game resends their progress.

Achievement progress is stored locally, outside the runtime installation directory:

```text
%LOCALAPPDATA%\victory\Achievements
```

When switching between compatible runtime builds, preserve your existing saves and local achievement data and place the DLL inside the new runtime's `mods` folder. There is no need to start a new game.

## Themes

A theme sets the colors, gradients, fonts and corner radii of the panel, the settings pages and the original Meritline unlock notification. The console notification styles use their own visual layouts.
Each theme is a plain-text `.ini` file, so you can share a theme as one file.

Meritline includes three themes:

| Theme | File | Description |
|---|---|---|
| **Classic (Default)** | [`themes/classic.ini`](themes/classic.ini) | Built into the DLL. The original dark gray and green Meritline visual identity. |
| Dusk | [`themes/dusk.ini`](themes/dusk.ini) | Purple-to-magenta gradient, pink accents, condensed uppercase headings and light selected rows. |
| Midnight | [`themes/midnight.ini`](themes/midnight.ini) | A console-style look: charcoal surfaces, white text and progress, rounded white selection and a rounded notification. |

Dusk uses the Bahnschrift Condensed font for headings.
If that font is not installed, Meritline uses Roboto Condensed or Liberation Sans Narrow, then Segoe UI.

### Opening the Themes Folder

Select **Settings → Interface → Open themes folder**.
Meritline opens `%LOCALAPPDATA%\victory\Achievements\themes` in File Explorer.
If the folder does not exist, Meritline creates it.
Meritline prepares the themes folder at startup and when it is opened, adding missing `dusk.ini` and `midnight.ini` presets. Existing theme files are never overwritten. Classic is embedded in the DLL and does not need a separate file.

If the folder does not open, the row shows **Could not open the themes folder**, and `achievements.log` records the cause.
Under Wine or Proton, the folder opens in the Wine file browser.

### Importing a Theme

1. Copy the theme file into the themes folder.
2. In game, open **Settings → Interface → Theme**.
3. Press Left or Right until the theme shows.

**Theme** steps through the built-in Classic theme, then each file in the `themes` folder in name order.
Meritline saves the selection with the other preferences.
**Restore defaults** on the Interface page selects the built-in theme again.

### Editing a Theme

To start a new theme, copy `dusk.ini` or `midnight.ini` in the themes folder to a new file name, then select the new file.
Edit the active theme file and save it.
Meritline reloads the file about 1 second later, while the game runs.

A theme file does not need to contain all keys.
Each key that is not in the file keeps its value from the built-in theme:

```ini
[theme]
name = Blue Dusk

[panel]
accent = #3a7bd5
```

Meritline ignores unknown keys and values that are not valid.
For each one, it writes a warning with the line number to `%LOCALAPPDATA%\victory\Achievements\achievements.log`.

All keys, each with a comment, are in [`themes/dusk.ini`](themes/dusk.ini).
The `dusk.ini` and `midnight.ini` files that Meritline adds to the themes folder also contain all keys and comments.
The values use these formats:

| Value | Format |
|---|---|
| Color | `#RRGGBB`, or `#RRGGBBAA` where `AA` is the opacity (`ff` is solid). `#RGB` and `#RGBA` also work. `none` hides the element. |
| `background`, `selection` | One color, or two colors separated by a comma for a gradient. |
| `gradient_angle`, `selection_angle` | Degrees, as in CSS: `0` is bottom to top, `90` is left to right, `180` is top to bottom. |
| Font `face` | Up to 4 font names, separated by commas. Meritline uses the first installed font. If none is installed, Meritline uses the first installed font of Segoe UI, Noto Sans, Selawik, Open Sans, Arial, Liberation Sans and DejaVu Sans. Wine and Proton do not include Segoe UI, and Proton replaces it with Times New Roman. Meritline reads the name in the font file, so it skips that replacement. |
| Font `weight`, `scale`, `uppercase` | `100` to `900` (`400` is regular, `700` is bold), a size multiplier from `0.5` to `2`, and `yes` or `no`. |
| Radius | Pixels at 1080p, from `0` to `64`. A `selection_radius` of half the row height or more gives a pill shape. |

A comment starts with `#` or `;` at the start of a line, or with `;` after a value.
Meritline does not read theme files that are larger than 64 KiB.

### Previewing a Theme Outside the Game

If you build from source, the `render` example draws the panel pages, the settings pages and the notification as BMP files:

```powershell
cargo run --locked --target x86_64-pc-windows-msvc --example render -- "$env:TEMP\meritline-preview" themes\classic.ini
```

Without a theme file, the example uses the built-in theme. This previews the native interface, not the separate console notification renderer. Run the build script first to prepare embedded assets.

## Compatibility

Meritline is designed for compatible Windows x64 runtimes with native plugin-loading support.

- Xbox Series S profile and AMD hardware tested with LARP AMD 4.6.1 during development.
- Xbox Series X profile and additional runtime versions require further testing.
- Xbox/XInput controllers and keyboard/mouse navigation.
- Native Windows HID input for DualSense and DualSense Edge digital overlay navigation, with experimental DualShock 4 and DS4Windows support. USB is recommended; Bluetooth and virtual controller configurations need further testing.
- Wine/Proton font fallback improvements; native PlayStation HID support and input isolation under Wine/Proton require further validation.
- Adaptive input isolation checks the host and supported input paths before installing hooks. Game input may still reach the game on unsupported or partially supported configurations.
- The overlay no longer sends automatic pause or resume commands.

The plugin includes compatibility checks intended to prevent unsupported hooks from being installed. Future runtime and game updates may require additional compatibility changes.

## Performance

Meritline is designed to minimize its impact on gameplay.

- Native Rust implementation for tracking, the sidebar, settings and the original Meritline notification style.
- Console notifications use an isolated, preloaded WebView2 helper bundled in the DLL, rather than loading WebView2 into the game process.
- Embedded, compressed controller and keyboard prompt resources.
- Cached prompt rendering and event-driven achievement tracking.
- Lightweight native rendering.

Meritline is designed to minimize gameplay overhead; detailed benchmarks for the new console renderer are pending. Meritline does not change graphics presets, shader caches, FSR settings or game save files.

## Privacy

Achievement progress and preferences are stored locally. Meritline does not require an external account or cloud service and does not synchronize achievements with Xbox Live. The source code is available for independent security review.

## Roadmap

- [x] Native achievement tracking and persistent offline progress
- [x] Previous achievement recovery
- [x] Minimalist sidebar and unlock notifications
- [x] Public source code and standalone DLL distribution
- [x] Xbox Guide integration and customizable shortcuts
- [x] Integrated settings menu and two-tab navigation
- [x] Xbox, PlayStation-style and keyboard button prompts
- [x] Notification preview and interface customization
- [x] Theme files
- [x] Unified game-language interface and achievement localization
- [x] Native DualSense and DualSense Edge digital input
- [x] Adaptive input isolation and live overlay without automatic pause
- [x] Custom panel position, notification position and duration
- [ ] Wider input isolation compatibility across runtime builds
- [x] Four selectable notification styles and embedded console audio
- [x] Experimental DualShock 4 report handling and DS4Windows input improvements
- [ ] Physical DualShock 4 and DS4Windows compatibility validation
- [ ] Extended Bluetooth and Wine/Proton controller validation
- [ ] Full language mapping validation
- [ ] Additional runtime compatibility testing
- [ ] Detailed performance benchmarks

## Disclaimer

Meritline is an unofficial community project. It is not affiliated with, endorsed by, or sponsored by Microsoft, Xbox, Sony, PlayStation, Rockstar Games or Take-Two Interactive.

Achievements are tracked locally and do not grant official Xbox Gamerscore.

## Community

Join our Fluxer community to share feedback, report bugs,
discuss new features and follow Meritline's development.

[Join our Fluxer community](https://fluxer.gg/l3UV92ZY)

## Support the Project

If you enjoy Meritline, consider leaving a star on GitHub. Bug reports, feedback and contributions are welcome through [Issues](https://github.com/iamdopamine/Meritline/issues) and [Pull Requests](https://github.com/iamdopamine/Meritline/pulls).


---

**Meritline. Every achievement matters.**
