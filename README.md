# Meritline

**Every achievement matters.**

[![Download Meritline](https://img.shields.io/badge/Download-Meritline-107C10?style=for-the-badge&logo=github)](https://github.com/iamdopamine/Meritline/releases)
[![Releases](https://img.shields.io/badge/View-Releases-24292e?style=for-the-badge&logo=github)](https://github.com/iamdopamine/Meritline/releases)
[![Rust](https://img.shields.io/badge/Built%20with-Rust-orange?style=for-the-badge&logo=rust)](https://www.rust-lang.org/)
[![License](https://img.shields.io/badge/Code%20License-MIT-blue?style=for-the-badge)](LICENSE)

A native, lightweight achievement overlay for unofficial GTA VI PC runtimes, designed to restore the console achievement experience on PC.

Meritline brings real-time achievement tracking, unlock notifications, automatic localization and customizable controls into a minimal, standalone plugin.

No external launcher. No additional application. Just play.

<!-- <img width="1795" height="977" alt="Meritline achievement overlay" src="https://github.com/user-attachments/assets/0ca5d315-21ca-4d1d-8d34-9c23209ff131" /> -->
<p align="center">
  <a href="https://youtu.be/UnJ4ZSbAi5M">
    <img src=".github/showcase.png" width="1795" alt="Watch Meritline Showcase">
  </a>
</p>
<center>Tried the new Pause Menu Hub? Join us on Fluxer and tell us how it feels with your controller.</center>

---

## What's New in v1.6.0

- Redesigned navigation with dedicated Achievements and Settings tabs.
- Controller and keyboard button prompts in the top navigation bar.
- Native, in-overlay settings menu.
- Six independently customizable controller and keyboard shortcuts.
- Optional Xbox Guide button integration.
- Xbox and PlayStation button prompt styles, with automatic switching between controller and keyboard prompts.
- Configurable achievement notifications, sound and volume, with an integrated notification preview.
- Adjustable overlay scale and opacity.
- Configurable automatic game pause.
- Unified game-language localization for achievements, settings and notifications.
- Automatic preference persistence without additional configuration files.
- Experimental input isolation on recognized runtime builds.

The v1.1 source is currently available on `main` (package version `1.1.0-preview.10`). Precompiled binaries are distributed through the [Releases](https://github.com/iamdopamine/Meritline/releases) page. Native PlayStation controller support and broader input isolation compatibility are still in development.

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

### Native Settings

All preferences can be changed directly inside Meritline using a controller, keyboard or mouse.

| Category | Options |
|---|---|
| Controls | Open/close shortcuts, Achievements and Settings navigation shortcuts, Xbox/PlayStation prompt style, optional controller opening shortcut. |
| Notifications | Unlock alerts, sound, volume and test notification. |
| Interface | Overlay scale and opacity. |
| Gameplay | Automatic game pause. |

Select a shortcut, press the desired supported key or controller button combination, and release it to save. Conflicting or reserved shortcuts are rejected. Preferences can be restored independently in each category without resetting achievements.

Settings are stored automatically in the current user's Windows Registry (`HKEY_CURRENT_USER\Software\Meritline`). No `.ini`, `.json` or external configuration application is required.

### Controller Integration

The Xbox Guide button opens the overlay by default. This shortcut can be changed or disabled while keyboard access remains available.

Meritline automatically switches between keyboard and controller button prompts according to the most recent UI input. PlayStation-style prompts can be selected manually for controllers exposed through XInput.

The game can pause automatically while the overlay is open and resume when it is closed, on supported configurations. Meritline attempts to preserve an existing game pause rather than resume it automatically.

## Localization

Meritline v1.1 follows the language saved by the game, not the Windows language or the runtime's F10 menu language. Achievement names, descriptions, settings and notification text share the same locale.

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

1. Download `Achievements.dll` from the desired [release](https://github.com/iamdopamine/Meritline/releases).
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

The following are the default controls for v1.1. Opening and top navigation shortcuts can be customized in Settings.

| Action | Xbox / XInput | Keyboard |
|---|---|---|
| Open / close overlay | Xbox Guide | Ctrl + Shift + F8 |
| Open Achievements | LB | Q |
| Open Settings | RB | E |
| Previous achievement page | D-Pad Left / Up | Page Up / Left / Up |
| Next achievement page | D-Pad Right / Down | Page Down / Right / Down |
| Navigate settings | D-Pad Up / Down | Up / Down |
| Adjust a setting | D-Pad Left / Right | Left / Right |
| Select | A | Enter |
| Go back in Settings | B | Backspace |
| Close from Achievements | B | Configured opening shortcut |

Mouse users can click the trophy and settings tabs and interact directly with settings rows. The top navigation shortcuts work from within settings categories as well.

### PlayStation Button Prompts

PlayStation-style prompts display the corresponding buttons (such as L1/R1 and Cross/Circle) for controllers mapped to XInput by compatible software. Select the PlayStation prompt style under **Settings → Controls**. Native DualSense and DualShock support, including direct PS button detection, is not yet implemented.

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

## Compatibility

Meritline is designed for compatible Windows x64 runtimes with native plugin-loading support.

- Xbox Series S profile and AMD hardware tested with LARP AMD 4.6.1 during development.
- Xbox Series X profile and additional runtime versions require further testing.
- Xbox/XInput controllers and keyboard/mouse navigation.
- PlayStation-style prompts for XInput-mapped controllers; native PlayStation input remains planned.
- Automatic pause depends on a recognized game state and compatible runtime behavior.
- Input isolation is experimental and is not installed on unrecognized hosts. Game input may still reach the game or its pause menu while the overlay is open.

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
- [x] Unified game-language interface and achievement localization
- [x] Experimental automatic game pause
- [ ] Reliable game input isolation across supported runtimes
- [ ] Native DualSense and DualShock support
- [ ] Full language mapping validation
- [ ] Additional runtime compatibility testing
- [ ] Detailed performance benchmarks

## License and Credits

The underlying source code is licensed under the MIT License. See [LICENSE](LICENSE) for details.

Meritline builds upon the original achievement implementation by [SumoNoir / Sumo1433](https://github.com/Sumo1433/larp-achievements).

Achievement names and conditions were based on community-maintained GTA Wiki content licensed under CC BY-SA 3.0. Achievement artwork belongs to its respective copyright holders and is not covered by the MIT License.

Button prompt artwork is based on the following Figma Community resources:

- [Controller Prompts](https://www.figma.com/design/wOx2bzKtjdtztF5PVZRhxp/Controller-Prompts--Community-)
- [Xbox Controller Icons Free](https://www.figma.com/design/rgUEsC6dYFyaiwCaeR751y/Xbox-Controller-Icons-Free--Community-)
- [PlayStation Controller Icons](https://www.figma.com/design/NWtUGHh6dmepBMCRAgvrRz/PlayStation-Controller-Icons--Community-)

Third-party graphical assets are subject to their respective terms and are not automatically covered by the project's MIT code license.

Special thanks to the runtime developers and the community for their research, testing and feedback.

## Disclaimer

Meritline is an unofficial community project. It is not affiliated with, endorsed by, or sponsored by Microsoft, Xbox, Sony, PlayStation, Rockstar Games or Take-Two Interactive.

Achievements are tracked locally and do not grant official Xbox Gamerscore. Users are responsible for ensuring that their use of this software complies with applicable licenses and terms.

## Support the Project

If you enjoy Meritline, consider leaving a star on GitHub. Bug reports, feedback and contributions are welcome through [Issues](https://github.com/iamdopamine/Meritline/issues) and [Pull Requests](https://github.com/iamdopamine/Meritline/pulls).

---

**Meritline. Every achievement matters.**
