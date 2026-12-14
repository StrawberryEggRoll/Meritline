# Meritline

**Every achievement matters.**

[![Download Meritline](https://img.shields.io/badge/Download-Meritline-107C10?style=for-the-badge&logo=github)](https://github.com/iamdopamine/Meritline/releases)
[![Releases](https://img.shields.io/badge/View-Releases-24292e?style=for-the-badge&logo=github)](https://github.com/iamdopamine/Meritline/releases)
[![Rust](https://img.shields.io/badge/Built%20with-Rust-orange?style=for-the-badge&logo=rust)](https://www.rust-lang.org/)
[![License](https://img.shields.io/badge/Code%20License-MIT-blue?style=for-the-badge)](LICENSE)
[![Follow on X](https://img.shields.io/badge/Follow-@IamDopamine__-000000?style=for-the-badge&logo=x&logoColor=white)](https://x.com/IamDopamine_)

A native, lightweight achievement overlay for unofficial GTA VI PC runtimes, designed to restore the console achievement experience on PC.

Meritline brings real-time achievement tracking, native controller navigation, unlock notifications, automatic localization and customizable themes into a minimal, standalone plugin. Browse your achievements while the game continues running in the background, without opening its pause menu.

No external launcher. No additional application. Just play.

<img width="1600" height="866" alt="image" src="https://github.com/user-attachments/assets/c6b2cf89-bc74-4233-a7cb-840d66875708" />


---

## What's New in v1.2.0

A more seamless achievement experience, built with the community.

- **Live overlay:** the game continues running while the achievements panel is open. Automatic game pause has been removed.
- **Adaptive input isolation:** on compatible runtime builds, game input is blocked while navigating Meritline and restored when the panel closes.
- **Native PlayStation input:** direct DualSense and DualSense Edge digital button detection, including the PS button, without requiring XInput emulation for the overlay.
- **Theme system:** Classic, Dusk, Midnight and shareable custom themes. Classic remains the default, preserving Meritline's original visual identity.
- **Layout customization:** dock the achievements panel on either side of the game window.
- **Notification customization:** choose a screen corner and notification duration, in addition to sound and volume.
- **Wine and Proton improvements:** improved font selection and fallback for the native interface.
- **Internal improvements:** reworked local achievement storage and expanded input-isolation diagnostics.

Existing achievement progress and settings are retained. All core functionality is still delivered in a single DLL.

See [Releases](https://github.com/iamdopamine/Meritline/releases) for available precompiled builds. The v1.2.0 source is being prepared for the stable release; controller and runtime compatibility may vary.

## Community Contributions

Special thanks to the community members who helped make v1.2.0 possible:

- **SardineCat** for testing and validating native DualSense Edge support, sharing diagnostic logs and reporting controller input conflicts.
- **[Stebulous](https://github.com/Stebulous)** for the theme system, customizable panel and notification layouts, and Wine/Proton font compatibility improvements ([PR #2](https://github.com/iamdopamine/Meritline/pull/2)).

As a UI/UX designer, my goal is to deliver a consistent, intuitive and enjoyable experience. Your contributions and feedback help shape Meritline's development.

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
- Minimal unlock notifications and achievement notification sound.
- Smooth, subtle transitions.
- Top navigation bar with trophy and settings icons.
- Button prompts that reflect the configured navigation shortcuts.
- Themes as plain-text files that you can edit and share.

### Native Settings

All preferences can be changed directly inside Meritline using a controller, keyboard or mouse.

| Category | Options |
|---|---|
| Controls | Open/close shortcuts, Achievements and Settings navigation shortcuts, Xbox/PlayStation prompt style, optional controller opening shortcut. |
| Notifications | Unlock alerts, sound, volume, position, duration and test notification. |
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

1. Download `Achievements.dll` from the desired [release](https://github.com/iamdopamine/Meritline/releases). Keep the accompanying MIT license notice with the distribution.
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

No additional installer, compilation or external application is required when using a precompiled release. The plugin is loaded automatically by the runtime.

## Building from Source

The source code is publicly available for transparency, community contributions, security review and independent compilation.

### Requirements

- Windows 10 or Windows 11 (64-bit).
- [Git](https://git-scm.com/downloads).
- [Rust](https://rustup.rs/) stable toolchain.
- [Visual Studio C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the Desktop development with C++ workload and Windows SDK.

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

### Compile

```powershell
cargo build --locked --release --target x86_64-pc-windows-msvc --lib
```

Once compilation completes successfully, the DLL will be available at:

```text
target\x86_64-pc-windows-msvc\release\achievements.dll
```

Copy the generated DLL into your runtime's `mods` directory as `Achievements.dll`. Make sure the game is closed before replacing an existing DLL.

No custom build script is required. Achievement artwork, localization catalogs and button prompt resources are embedded in the DLL at build time.

### Running Tests

```powershell
cargo test --locked --target x86_64-pc-windows-msvc --lib
```

### Source Code Transparency

Users are encouraged to inspect the implementation, report issues and compile their own binaries. Independent builds may differ from the published DLL due to compiler versions, source revisions and build environments.

## Controls

The following are the default controls for v1.2.0. Opening and top navigation shortcuts can be customized in Settings.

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

DualSense and DualSense Edge controllers can now provide digital overlay input directly through Windows HID, including PS, D-Pad, face and shoulder buttons. Native DualSense Edge support was validated with community testing by SardineCat.

Connect your controller and press the PS button to open Meritline using the default shortcut. Select the PlayStation icon style under **Settings → Controls** for the corresponding button artwork.

USB is the recommended connection for testing. Extended Bluetooth reports are implemented, but Bluetooth compatibility still requires further in-game validation. Basic Bluetooth reports are not supported by the current native reader. DualShock 4 and other controllers without an XInput mapping are not yet supported natively. This feature provides overlay navigation; it does not add game-wide controller support, adaptive triggers or haptics.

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

A theme sets the colors, gradients, fonts and corner radii of the panel, the settings pages and the unlock notification.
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

Without a theme file, the example uses the built-in theme.

## Compatibility

Meritline is designed for compatible Windows x64 runtimes with native plugin-loading support.

- Xbox Series S profile and AMD hardware tested with LARP AMD 4.6.1 during development.
- Xbox Series X profile and additional runtime versions require further testing.
- Xbox/XInput controllers and keyboard/mouse navigation.
- Native Windows HID input for DualSense and DualSense Edge digital overlay navigation; DualSense Edge validated by community testing. USB is recommended; extended Bluetooth compatibility needs more testing.
- Wine/Proton font fallback improvements; native PlayStation HID support and input isolation under Wine/Proton require further validation.
- Adaptive input isolation checks the host and supported input paths before installing hooks. Game input may still reach the game on unsupported or partially supported configurations.
- The overlay no longer sends automatic pause or resume commands.

The plugin includes compatibility checks intended to prevent unsupported hooks from being installed. Future runtime and game updates may require additional compatibility changes.

## Performance

Meritline is designed to minimize its impact on gameplay.

- Native Rust implementation with no embedded browser or WebView.
- No external overlay application.
- Embedded, compressed controller and keyboard prompt resources.
- Cached prompt rendering and event-driven achievement tracking.
- Lightweight native rendering.

No significant performance impact was observed during initial testing; detailed benchmarks are pending. Meritline does not change graphics presets, shader caches, FSR settings or game save files.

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
- [ ] Additional native controller support, including DualShock 4
- [ ] Extended Bluetooth and Wine/Proton controller validation
- [ ] Full language mapping validation
- [ ] Additional runtime compatibility testing
- [ ] Detailed performance benchmarks

## License and Credits

The underlying source code is licensed under the MIT License. See [LICENSE](LICENSE) for the full license and existing copyright notices. Preserve these notices when redistributing the source or binaries.

Achievement names and conditions were based on community-maintained GTA Wiki content licensed under CC BY-SA 3.0. Achievement artwork belongs to its respective copyright holders and is not covered by the MIT License.

Button prompt artwork is based on the following Figma Community resources:

- [Controller Prompts](https://www.figma.com/design/wOx2bzKtjdtztF5PVZRhxp/Controller-Prompts--Community-)
- [Xbox Controller Icons Free](https://www.figma.com/design/rgUEsC6dYFyaiwCaeR751y/Xbox-Controller-Icons-Free--Community-)
- [PlayStation Controller Icons](https://www.figma.com/design/NWtUGHh6dmepBMCRAgvrRz/PlayStation-Controller-Icons--Community-)

Third-party graphical assets are subject to their respective terms and are not automatically covered by the project's MIT code license.

## Disclaimer

Meritline is an unofficial community project. It is not affiliated with, endorsed by, or sponsored by Microsoft, Xbox, Sony, PlayStation, Rockstar Games or Take-Two Interactive.

Achievements are tracked locally and do not grant official Xbox Gamerscore. Users are responsible for ensuring that their use of this software complies with applicable licenses and terms.

## Support the Project

If you enjoy Meritline, consider leaving a star on GitHub. Bug reports, feedback and contributions are welcome through [Issues](https://github.com/iamdopamine/Meritline/issues) and [Pull Requests](https://github.com/iamdopamine/Meritline/pulls).

---

**Meritline. Every achievement matters.**


## v1.3.0

See [release notes](docs/RELEASE-1.3.0.md), [build instructions](docs/BUILD.md) and [third-party notices](THIRD_PARTY_NOTICES.md). Includes experimental PlayStation controller and DS4Windows input fixes; hardware validation is pending.
