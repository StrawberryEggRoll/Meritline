<div align="center">

# Meritline

**Every achievement matters.**

A native, console-inspired achievement experience for compatible GTA VI PC runtimes.

[![Download](https://img.shields.io/badge/Download-Meritline-107C10?style=for-the-badge&logo=github)](https://github.com/iamdopamine/Meritline/releases)
[![Community](https://img.shields.io/badge/Join_our_community-Fluxer-5865F2?style=for-the-badge)](https://fluxer.gg/rHJRWvaw)
[![Rust](https://img.shields.io/badge/Built_with-Rust-orange?style=for-the-badge&logo=rust)](https://www.rust-lang.org/)
[![Follow on X](https://img.shields.io/badge/Follow_on-X-000000?style=for-the-badge&logo=x)](https://x.com/IamDopamine_)

**54 achievements · 1,000 Gamerscore · 14 languages**

[What's new](#whats-new-in-v150) · [Installation](#installation) · [Features](#features) · [Build from source](#building-from-source) · [Community](#community)

</div>

Meritline brings real-time achievement tracking, console-inspired notifications, native playtime and dedicated achievement interfaces into a standalone plugin. Browse the original live overlay or open the new Achievement Hub directly from the game's pause menu on verified compatible builds.

**One DLL. No external launcher. No ScriptHook VI dependency.**

<img width="1795" height="977" alt="Meritline achievement overlay" src="https://github.com/user-attachments/assets/0ca5d315-21ca-4d1d-8d34-9c23209ff131" />
<p align="center">
  <a href="https://youtu.be/UnJ4ZSbAi5M">
    <img src=".github/showcase.png" width="1795" alt="Watch Meritline Showcase">
  </a>
</p>
<center>Tried the new Pause Menu Hub? Join us on Fluxer and tell us how it feels with your controller.</center>

## Built with the community

Help shape the future of Meritline. Join our Fluxer community to follow development, discover upcoming features, share suggestions, report bugs and connect with players, testers and contributors.

[![Join Fluxer](https://img.shields.io/badge/Join_the_community-Fluxer-5865F2?style=for-the-badge)](https://fluxer.gg/rHJRWvaw)

## What's New in v1.5.0

### A new home for your achievements

- **Native Pause Hub:** a dedicated full-screen achievement interface accessible from the game's pause menu on verified compatible builds, with custom trophy artwork.
- **Console-inspired presentation:** Xbox Gamerscore or PlayStation trophy counters, localized categories and platform-specific button prompts.
- **Built-in updater:** GitHub stable-release checks, update notifications, integrity verification and installation designed to take place after the game closes.
- **About:** community QR code, contributor credits and manual update checks.
- **Refined navigation:** selection audio, improved focus recovery and persistent pause-menu entry across repeated openings.
- **Existing experience preserved:** original sidebar, expanded Hub, search, filters, pins, keyboards, native playtime and all four notification styles.

The updater's real-world download and installation flow still requires validation with published release assets. Extended native pause lifecycle and memory testing is also pending.

[Release notes](docs/RELEASE-1.5.0.md) · [Available downloads](https://github.com/iamdopamine/Meritline/releases)

## Features

### Native Pause Hub

Open the game's pause menu and select the dedicated Achievements entry on supported builds. Browse achievement progress in a full-screen interface and use the displayed Back prompt to return to the pause menu. The original live overlay and expanded Hub remain independently available.


### Native Achievement Tracking

- Real-time achievement detection and partial progress tracking.
- Automatic recovery of previously unlocked achievements when the game resends their progress.
- 54 original tracked achievements and 1,000 local Gamerscore.
- An additional local Platinum trophy in the PlayStation-style presentation, awarded after completing all original achievements.
- Persistent local achievement storage and offline functionality.

### Achievement Hub

Open the overlay and select the Hub tab in the top navigation, or press Enter / A / Cross from the achievement sidebar.

| Feature | Description |
|---|---|
| Overview | Achievement completion and local Gamerscore or trophy progress. |
| Playtime | Previously accumulated game time and ongoing updates, when verified. |
| Filters | All, Unlocked, Locked and Pinned. |
| Sorting | Game order, Name (A-Z), Gamerscore or trophy type. |
| Search | Search achievements using a physical or on-screen keyboard. |
| Pins | Keep selected achievements in a dedicated list. |
| Presentation | Xbox-style achievements and PlayStation-style trophies. |

The Hub is rendered natively. Its search keyboard does not require the Windows on-screen keyboard, an external browser or an additional plugin.

### Native Playtime

Meritline reads the total playtime statistic directly from the verified game image. This is a read-only operation: it does not modify the statistic, game saves or achievement data.

- Previously accumulated playtime can be displayed on the first successful read.
- The statistic is sampled every five seconds and displayed in hours and minutes.
- The total comes from the game's own counter, rather than a sum of character times or a local session timer.
- If the statistic or game build cannot be verified, the entire playtime section is hidden. Achievement tracking remains available independently.

Playtime has been validated on the development setup and a separate community tester's setup. Support for future or different game builds is not guaranteed.

### Minimalist Interface

- Clean, full-height sidebar with compact achievement entries.
- Expanded Achievement Hub with artwork, descriptions and progress indicators.
- Shared outline trophy artwork and subtle transitions.
- Three-tab navigation: Achievements, Achievement Hub and Settings.
- Button prompts reflecting the active input device and configured shortcuts.
- Themes as plain-text files that you can edit and share.

### Unlock Notifications

Four selectable notification styles are available: **Meritline, Xbox Series X|S, PlayStation 5 and PlayStation 4**.

Console styles include dedicated unlock and rarity animations, Xbox rare and mythic achievements, PlayStation platinum trophies and adjustable notification audio. A preloaded, isolated WebView2 helper renders console notifications outside the game process.

Automatic positioning uses the following style-specific defaults:

| Style | Automatic position |
|---|---|
| Meritline | Top right |
| Xbox Series X\|S | Bottom center |
| PlayStation 5 | Top right |
| PlayStation 4 | Top left |

Manual placement offers top left, top center, top right, bottom left, bottom center and bottom right. Notifications are positioned relative to the game client area; the v1.4.0 improvements have also been tested at 3840 × 2160.

### Native Settings

All preferences can be changed directly inside Meritline using a controller, keyboard or mouse.

| Category | Options |
|---|---|
| Controls | Open/close shortcuts, navigation shortcuts, Xbox/PlayStation prompt style, optional controller opening shortcut. |
| Notifications | Unlock alerts, notification style, sound, volume, automatic or manual position, duration and test notification. |
| Interface | Overlay scale and opacity, panel side, theme and a shortcut to the themes folder. |

Select a shortcut, press the desired supported key or controller button combination, and release it to save. Conflicting or reserved shortcuts are rejected. Preferences can be restored independently in each category without resetting achievements.

Settings are stored automatically in the current user's Windows Registry (`HKEY_CURRENT_USER\Software\Meritline`). No external configuration application or manual configuration file is required. Optional theme files can be edited or shared separately.

**Panel side** docks the achievement sidebar to the left or right edge of the game window. The expanded Hub is centered.

### Controller Integration

The Xbox Guide or PlayStation PS button opens the overlay by default when detected. This shortcut can be changed or disabled while keyboard access remains available.

Meritline automatically switches between keyboard and controller button prompts according to the most recent UI input. Xbox and PlayStation button artwork can be selected under **Settings → Controls**. Native PlayStation digital input is read directly through Windows HID.

### Live Overlay and Input Isolation

Opening the original live overlay does not trigger the game's pause menu. On supported runtimes, the overlay isolates game input while the panel is open, so you can browse achievements and settings without moving your character or navigating the game's own menus. The game continues running in real time, and controls are released when the panel closes.

Input isolation is adaptive and only activates on verified runtime input paths. Some runtime builds or controller configurations may still allow input to reach the game. The original live overlay does not pause or resume the game on your behalf. If input isolation is incomplete on your setup, please report your runtime version and `achievements.log`.

## Localization

Meritline follows the language saved by the game, not the Windows language or the runtime's F10 menu language.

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

The existing achievement and interface catalogs are retained in v1.5.0. Some newly introduced Hub and keyboard labels may use an English fallback where translations are unavailable.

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

When upgrading from an older version, keep your existing saves and local achievement data. There is no need to start a new game.

### Linux (PengVIn `pengvin_mod_v2` ABI 2.5)

Meritline also builds as a native Linux `x86_64` `.so` plugin (`pengvin_mod_v2` ABI 2.5) for [PengVIn](https://iris.radicle.network/z2K8fticzSEZb5PF9YDFk2GHY3V3b) (`unstable` branch), rendering natively through PengVIn's `Overlay` and `AudioV25` interfaces without WebView2 or Wine GDI.

1. Place `libachievements.so` (or rename it, e.g. `meritline.so`) in your PengVIn ASI folder (`<asi-root>/meritline.so` or `<asi-root>/plugins/meritline.so`).
2. Configure `~/.config/PengVIn/config.toml`:
   ```toml
   [dev]
   asi = "/path/to/asi"
   ```
3. Launch the game normally.
   - Settings and theme selection are stored in `<mod>.ini` next to the `.so` (e.g. `meritline.ini`).
   - Progress (`progress.txt`), pinned achievements, custom themes (`themes/`), custom icons (`icons/`), and logs (`achievements.log`) are stored in PengVIn's `data_dir` for the plugin.
   - The default Linux controller toggle is **LS + Y** (or **L3 + △** on PlayStation controllers, avoiding `LB` items wheel, `View + Menu` pause, and `BTN_MODE` which is not exposed in PengVIn's `Pad::buttons` ABI), and the default keyboard toggle is **Ctrl + Shift + F8**.

## Building from Source

The source code is publicly available for transparency, community contributions, security review and independent compilation with compatible renderer inputs.

### Requirements

- Windows 10 or Windows 11 (64-bit).
- [Git](https://git-scm.com/downloads).
- [Rust](https://rustup.rs/) stable toolchain.
- [Visual Studio C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the **Desktop development with C++** workload and Windows SDK.
- [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/).
- Internet access for build downloads unless already available locally.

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

The compatible notification renderer HTML inputs are included in `private-assets/web/`. No separate renderer setup is required for the included inputs.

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

The native Hub and keyboard resources are included in the source tree. The two console renderer HTML inputs are included in the repository. Users of a precompiled DLL do not need these files.

### Compile

From the repository root, run:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\Build.ps1
```

The build script automatically downloads the pinned WebView2 SDK (1.0.2849.39) if needed, compiles the separate C++ notification host and bundled MinHook source, embeds the host and all six notification sounds into the Rust library, runs the automated tests and builds the release DLL.

Once compilation completes successfully, the DLL will be available at:

```text
dist\Achievements.dll
```

The script prints `Build OK` and the SHA-256 hash of the resulting DLL. Copy the DLL into your runtime's `mods` directory with the game closed.

If you keep the inputs in a different directory, specify their paths:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\Build.ps1 -RendererDir "D:\MeritlineAssets\web" -AudioDir "D:\MeritlineAssets\audio"
```

Use `-WebViewSdk` with the extracted local SDK directory to build without downloading the SDK again. See [the detailed build guide](docs/BUILD.md) for additional information.

Verify redistribution rights for all embedded resources before distributing your own compiled DLL.

### Running Tests

The build script runs the tests automatically. After running it to generate the embedded assets, you can run the Rust tests independently:

```powershell
cargo test --locked --target x86_64-pc-windows-msvc --lib
```

The integrated v1.5.0 build passed **106 automated tests** before the final persistent pause-entry fix, which was subsequently tested in game. Coverage includes achievement storage, localization, interface layout, Hub filters and search, console keyboards, native playtime validation, responsive notification geometry, audio processing and simulated PlayStation USB/Bluetooth reports. Automated tests do not replace in-game or physical-controller compatibility testing.

### Source Code Transparency

Users are encouraged to inspect the implementation, report issues and compile their own binaries. Independent builds may differ from the published DLL due to compiler versions, source revisions, build inputs and build environments.

## Controls

Opening and top navigation shortcuts can be customized in Settings. Follow the active on-screen button prompts when navigating the Hub.

| Action | Xbox / XInput | PlayStation | Keyboard |
|---|---|---|---|
| Open / close overlay | Xbox Guide | PS button | Ctrl + Shift + F8 |
| Previous navigation tab | LB | L1 | Q |
| Next navigation tab | RB | R1 | E |
| Open Hub from sidebar | A | Cross | Enter |
| Navigate | D-Pad | D-Pad | Arrow keys |
| Previous / next achievement page | D-Pad in sidebar | D-Pad in sidebar | Page Up / Page Down |
| Select | A | Cross | Enter |
| Back | B | Circle | Backspace in Settings; Escape in Hub when available |

Mouse users can click the three navigation tabs and interact with settings, Hub filters, search and pin controls directly.

### Achievement Hub Controls

| Action | Xbox / XInput | PlayStation |
|---|---|---|
| Navigate Hub / keyboard | D-Pad | D-Pad |
| Select / pin achievement | A | Cross |
| Change filter | X | Square |
| Change sorting | Y | Triangle |
| Back / cancel | B | Circle |
| Move text cursor (while editing) | LB / RB | L1 / R1 |

Press **F3** to open search with a physical keyboard. The on-screen keyboard also provides controls for uppercase letters, symbols and accents. Trigger shortcuts are available when supported by the active controller input path.

### Native PlayStation Controller Support

DualSense and DualSense Edge controllers can provide digital overlay input directly through Windows HID, including PS, D-Pad, face and shoulder buttons. Experimental support for DualShock 4 report formats and DS4Windows configurations is retained.

Connect your controller and press the PS button to open Meritline using the default shortcut when the button is detected. Select the PlayStation icon style under **Settings → Controls** for the corresponding button artwork.

USB is recommended for troubleshooting. Basic and extended Bluetooth report handling is supported, but additional physical-controller testing is needed. DS4Windows profiles and HidHide may affect PS/Guide button detection; use the keyboard shortcut if the opening button is unavailable. Input isolation also depends on the runtime and controller input path.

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

Pinned achievements are also stored in this directory (`pinned-achievements.txt`). Playtime is read directly from the game and is not reconstructed from this directory or from installation dates.

When switching between compatible runtime builds, preserve your existing saves and local achievement data and place the DLL inside the new runtime's `mods` folder. There is no need to start a new game. Native playtime availability may vary with the game build.

## Themes

A theme sets the colors, gradients, fonts and corner radii of the native interface and the original Meritline unlock notification. The original expanded Achievement Hub follows the native theme palette; the native Pause Hub uses its own game-inspired appearance. The console notification styles use their own visual layouts.

Each theme is a plain-text `.ini` file, so you can share a theme as one file.

Meritline includes three themes:

| Theme | File | Description |
|---|---|---|
| **Classic (Default)** | [`themes/classic.ini`](themes/classic.ini) | Built into the DLL. The original dark gray and green Meritline visual identity. |
| Dusk | [`themes/dusk.ini`](themes/dusk.ini) | Purple-to-magenta gradient, pink accents, condensed uppercase headings and light selected rows. |
| Midnight | [`themes/midnight.ini`](themes/midnight.ini) | A console-style look: charcoal surfaces, white text and progress, rounded white selection and a rounded notification. |

Dusk uses the Bahnschrift Condensed font for headings. If that font is not installed, Meritline uses Roboto Condensed or Liberation Sans Narrow, then Segoe UI.

### Opening the Themes Folder

Select **Settings → Interface → Open themes folder**. Meritline opens `%LOCALAPPDATA%\victory\Achievements\themes` in File Explorer, creating it if necessary.

Meritline prepares the themes folder at startup and when it is opened, adding missing `dusk.ini` and `midnight.ini` presets. Existing theme files are never overwritten. Classic is embedded in the DLL and does not need a separate file.

If the folder does not open, the row shows **Could not open the themes folder**, and `achievements.log` records the cause. Under Wine or Proton, the folder opens in the Wine file browser.

### Importing a Theme

1. Copy the theme file into the themes folder.
2. In game, open **Settings → Interface → Theme**.
3. Press Left or Right until the theme shows.

**Theme** steps through the built-in Classic theme, then each file in the `themes` folder in name order. Meritline saves the selection with the other preferences. **Restore defaults** on the Interface page selects the built-in theme again.

### Editing a Theme

To start a new theme, copy `dusk.ini` or `midnight.ini` in the themes folder to a new file name, then select the new file. Edit the active theme file and save it. Meritline reloads the file about 1 second later, while the game runs.

A theme file does not need to contain all keys. Each key that is not in the file keeps its value from the built-in theme:

```ini
[theme]
name = Blue Dusk

[panel]
accent = #3a7bd5
```

Meritline ignores unknown keys and values that are not valid. For each one, it writes a warning with the line number to `%LOCALAPPDATA%\victory\Achievements\achievements.log`.

All keys, each with a comment, are in [`themes/dusk.ini`](themes/dusk.ini). The `dusk.ini` and `midnight.ini` files that Meritline adds to the themes folder also contain all keys and comments.

| Value | Format |
|---|---|
| Color | `#RRGGBB`, or `#RRGGBBAA` where `AA` is the opacity (`ff` is solid). `#RGB` and `#RGBA` also work. `none` hides the element. |
| `background`, `selection` | One color, or two colors separated by a comma for a gradient. |
| `gradient_angle`, `selection_angle` | Degrees, as in CSS: `0` is bottom to top, `90` is left to right, `180` is top to bottom. |
| Font `face` | Up to 4 font names, separated by commas. Meritline uses the first installed font. If none is installed, it tries Segoe UI, Noto Sans, Selawik, Open Sans, Arial, Liberation Sans and DejaVu Sans. Wine and Proton do not include Segoe UI, and Proton replaces it with Times New Roman. Meritline reads the name in the font file, so it skips that replacement. |
| Font `weight`, `scale`, `uppercase` | `100` to `900` (`400` is regular, `700` is bold), a size multiplier from `0.5` to `2`, and `yes` or `no`. |
| Radius | Pixels at 1080p, from `0` to `64`. A `selection_radius` of half the row height or more gives a pill shape. |

A comment starts with `#` or `;` at the start of a line, or with `;` after a value. Meritline does not read theme files that are larger than 64 KiB.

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
- Native playtime on verified game builds; unsupported or unverified reads are hidden rather than estimated.
- No ScriptHook VI dependency for achievement tracking or playtime.
- Xbox/XInput controllers and keyboard/mouse navigation.
- Native Windows HID input for DualSense and DualSense Edge digital overlay navigation, with experimental DualShock 4 and DS4Windows support. USB is recommended; Bluetooth and virtual controller configurations need further testing.
- Wine/Proton font fallback improvements; native PlayStation HID support and input isolation under Wine/Proton require further validation.
- Adaptive input isolation checks the host and supported input paths before installing hooks. Game input may still reach the game on unsupported or partially supported configurations.
- The original live overlay does not send automatic pause or resume commands.

The plugin includes compatibility checks intended to prevent unsupported hooks and playtime reads. Future runtime and game updates may require additional compatibility changes.

## Performance

Meritline is designed to minimize its impact on gameplay.

- Native Rust implementation for achievement tracking, the sidebar, Hub, keyboards, settings and the original Meritline notification style.
- Console notifications use an isolated, preloaded WebView2 helper bundled in the DLL, rather than loading WebView2 into the game process.
- Embedded controller and keyboard prompt resources.
- Cached prompt rendering and event-driven achievement tracking.
- Periodic, read-only native playtime sampling.

Detailed performance benchmarks are pending. Meritline does not change graphics presets, shader caches, FSR settings or game save files.

## Privacy

Achievement progress, pins and preferences are stored locally. Meritline does not require an external account or cloud service and does not synchronize achievements with Xbox Live or PlayStation Network. Update checks contact GitHub for release information. The source code is available for independent security review.

## Roadmap

- [x] Native pause-menu integration on verified builds
- [x] Integrated GitHub update checks and About page
- [x] Community QR code and contributor credits
- [ ] End-to-end published-release update validation
- [ ] Extended native pause lifecycle and memory testing

- [x] Native achievement tracking and persistent offline progress
- [x] Previous achievement recovery
- [x] Minimalist sidebar and unlock notifications
- [x] Public source code and standalone DLL distribution
- [x] Xbox Guide integration and customizable shortcuts
- [x] Integrated settings menu and three-tab navigation
- [x] Xbox, PlayStation-style and keyboard button prompts
- [x] Notification preview and interface customization
- [x] Theme files
- [x] Unified game-language interface and achievement localization
- [x] Native DualSense and DualSense Edge digital input
- [x] Adaptive input isolation and live overlay without automatic pause
- [x] Custom panel position, notification position and duration
- [x] Four selectable notification styles and embedded console audio
- [x] Experimental DualShock 4 report handling and DS4Windows input improvements
- [x] Native Achievement Hub with search, filters, sorting and pins
- [x] Xbox and PlayStation-style on-screen keyboards
- [x] Local PlayStation-style trophy presentation and Platinum trophy
- [x] Historical and live native playtime on verified game builds
- [x] Responsive notification placement and 4K validation
- [ ] Wider input isolation compatibility across runtime builds
- [x] Physical DualShock 4 and DS4Windows compatibility validation
- [ ] Extended Bluetooth and Wine/Proton controller validation
- [x] Full language mapping and new Hub translation validation
- [ ] Additional runtime and native playtime compatibility testing
- [ ] Detailed performance benchmarks

## Disclaimer

Meritline is an unofficial community project. It is not affiliated with, endorsed by, or sponsored by Microsoft, Xbox, Sony, PlayStation, Rockstar Games or Take-Two Interactive.

Achievements and trophies are tracked locally and do not grant official Xbox Gamerscore or PlayStation trophies.

## Community

**Built for players. Shaped by the community.**

Our Fluxer server is the place to discuss Meritline and future projects, share feedback, follow development previews and help test new features. You can also join from the About tab in the native Pause Hub.

[![Join our community](https://img.shields.io/badge/Join_our_community-Fluxer-5865F2?style=for-the-badge)](https://fluxer.gg/rHJRWvaw)

### Credits

Thank you to SardineCat, Stebulous, anth_iv, Zote1181, jiggs and Kuro, and everyone who contributes feedback, testing and development.

Special thanks to SardineCat for testing v1.4.0 and reporting notification positioning and native playtime compatibility issues.

## Support the Project

If you enjoy Meritline, consider leaving a star on GitHub. Bug reports, feedback and contributions are welcome through [Issues](https://github.com/iamdopamine/Meritline/issues) and [Pull Requests](https://github.com/iamdopamine/Meritline/pulls).

[![Star Meritline](https://img.shields.io/github/stars/iamdopamine/Meritline?style=for-the-badge&logo=github&label=Star%20Meritline)](https://github.com/iamdopamine/Meritline)

---

**Meritline. Every achievement matters.**
