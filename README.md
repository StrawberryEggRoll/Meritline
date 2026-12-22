<div align="center">

# Meritline

**Every achievement matters.**

A native, console-inspired achievement experience for compatible GTA VI PC runtimes.

[![Download](https://img.shields.io/badge/Download-Meritline-107C10?style=for-the-badge&logo=github)](https://github.com/iamdopamine/Meritline/releases)
[![Community](https://img.shields.io/badge/Join_our_community-Fluxer-5865F2?style=for-the-badge)](https://fluxer.gg/rHJRWvaw)
[![Rust](https://img.shields.io/badge/Built_with-Rust-orange?style=for-the-badge&logo=rust)](https://www.rust-lang.org/)
[![Follow on X](https://img.shields.io/badge/Follow_on-X-000000?style=for-the-badge&logo=x)](https://x.com/IamDopamine_)

**54 achievements · 1,000 Gamerscore · 14 languages**

[What's new](#whats-new-in-v181) · [Installation](#installation) · [Features](#features) · [Build from source](#building-from-source) · [Community](#community)

</div>

Meritline brings real-time achievement tracking, console-inspired notifications, native playtime and a dedicated Achievement Hub directly into your game.

**One native plugin. Windows and Linux. No external Meritline launcher. No ScriptHook VI dependency on Windows.**

<p align="center">
  <a href="https://youtu.be/sxliLSdaMH4">
    <img src=".github/showcase.png" width="1795" alt="Watch Meritline Showcase">
  </a>
</p>
<p align="center">Built for players. Shaped by the community.</p>

## What's New in v1.8.1

### Stability Update

- Fixed an issue where the Achievement Hub could appear behind the game window.
- Introduced adaptive window Z-order recovery.
- Improved reliability after Alt+Tab and switching between monitors.
- Preserved native pause-menu integration without permanent always-on-top behavior.
- Removed temporary diagnostic logging.

## What's New in v1.8.0

### Beyond Platforms

**More platforms. Better integration. A smoother experience.**

- Native Linux x86_64 support through PengVIn ABI v1.6.
- Improved Achievement Hub tabs and unified list styling.
- Left analog stick navigation and wrapping lists.
- Complete French localization.
- Improved automatic game-language detection, including a fix confirmed on Victory-Bogdy.
- Improved mouse input, Alt+Tab and multi-monitor focus handling on Windows.

### Pause-menu trophy icon — Beta

The new Windows trophy icon implementation is experimental. We are exploring a better, more native approach and hope the current solution resolves compatibility issues across all ports. Universal compatibility is not yet guaranteed. Please report any issues.

### Contributors

- [@TN-1](https://github.com/TN-1) — Native Linux and PengVIn integration.
- [@JGtm](https://github.com/JGtm) — French localization, controller navigation and Achievement Hub improvements.

Additional Linux and runtime-specific regression testing remains ongoing.

## Previous Release — v1.7.0

### Beyond Signatures

**Built to adapt. Designed to last.**

Version 1.7.0 introduces **MAR 2.0**, an evolution of the Meritline Adaptive Runtime designed to reduce reliance on rigid binary signatures while preserving native integration safeguards.

- Dynamic discovery of native graphics functions and their executable boundaries.
- Structural validation of graphics function entry contracts and body evidence.
- Automatic authorization of newly verified graphics function bodies.
- Restored native trophy artwork on the latest tested Clancy build.
- Existing compatibility guards and capability diagnostics preserved.
- No new external dependencies or configuration files.

The final versioned build passed **113 automated tests**, including three new MAR 2.0 tests covering verified function bodies, single-bit mutations, truncation and extension.

## Meritline Adaptive Runtime — MAR 2.0

MAR identifies supported runtime structures and validates native integration paths before using them. Rather than relying exclusively on executable names, image sizes or fixed host addresses, it recognizes verified graphics families and resolves supported paths at runtime.

MAR 2.0 adds function-boundary discovery and structural analysis to the graphics validation pipeline. In normal operation, newly recognized function bodies must match verified evidence and pass the remaining compatibility guards before native graphics integration is authorized.

| Capability | Purpose |
|---|---|
| Native trophy | Validate and create custom trophy textures. |
| Native bank | Observe private texture-bank registration. |
| Pause lifecycle | Observe installation of native pause-menu hooks. |
| Text resolver | Observe verification of the native text resolution path. |
| Menu insertion | Observe insertion of the Achievements entry. |
| Hub activation | Observe successful Hub opening. |

Capability reporting distinguishes initialization from successful availability. Unsupported paths remain subject to validation, and future runtime updates may still require compatibility changes.

### Looking Ahead — MAR 3.0

The next development goal is the **Universal Runtime Engine**, with deeper instruction decoding, semantic analysis and runtime capability discovery. The aim is to progressively reduce dependence on port-specific signatures and profiles without compromising stability.

Universal compatibility is a development goal, not a feature guaranteed by v1.7.0.

## Features

### Native Achievement Hub

Open Achievements directly from the game's pause menu on compatible builds, or use your configured opening shortcut. The full-screen Hub brings progress, search, filters, pins, settings and community information into one dedicated interface.

- All, Unlocked, Locked and Pinned achievement categories.
- Achievement artwork, descriptions and progress indicators.
- Xbox-style Gamerscore and PlayStation-style trophy presentation.
- Native Xbox and PlayStation-inspired on-screen keyboards.
- Customizable themes and integrated settings.

### Achievement Tracking

- Real-time achievement detection and partial progress tracking.
- Recovery of previously unlocked achievements when the game resends progress.
- 54 original achievements and 1,000 local Gamerscore.
- An additional local Platinum trophy in PlayStation presentation after completing all original achievements.
- Persistent local storage and offline functionality.

### Native Playtime

Meritline reads the game's own playtime statistic on verified builds, without modifying it or reconstructing it from local session timers. The playtime section is hidden when the statistic cannot be verified.

### Unlock Notifications

Choose between Meritline, Xbox Series X|S, PlayStation 5 and PlayStation 4 notification styles, with dedicated sounds, rarity animations and configurable position, duration and volume.

<p align="center">
  <img src=".github/meritline-notifications-animated.svg" alt="Meritline notification styles" width="1795">
</p>

Console notification styles use an isolated WebView2 helper embedded in the DLL. The Hub itself is rendered natively.

### Integrated Settings

Customize controller and keyboard shortcuts, button prompts, notification behavior, sound and interface themes directly inside the Hub. Preferences are saved automatically without a required external configuration file.

### Built-in Updater

On Windows, open the Meritline interface directly in the game and check for updates using the built-in updater. You can also download updates manually from [GitHub Releases](https://github.com/iamdopamine/Meritline/releases). The updater is designed to verify release integrity and install updates after the game closes. End-to-end validation with published release assets remains pending.

## Compatibility

| Runtime | R49F regression tests | R50 native trophy validation |
|---|---|---|
| LARP | Passed | Passed |
| VODKA | Passed | Passed |
| Clancy | Passed | Passed |
| Goldkuste | Passed | Passed |

Adaptive runtime development completed **35/35 regression checks** across five tested runtime builds, including two Clancy versions. Native trophy artwork was subsequently confirmed across all four runtime families using R50.

The final v1.7.0 build passed **113/113 automated tests**. The runtime checks above refer to the development builds, rather than a separate full regression run of the final release binary.

Meritline targets compatible Windows x64 runtimes with native plugin loading and Linux x86_64 through PengVIn. The table above documents earlier Windows development builds, not a complete v1.8.0 regression run. These results apply to the tested builds, not every historical or future version. Controller support and native playtime availability may vary with runtime and device configuration.

## Localization

Meritline follows the game's language through the saved profile and supported native pause-menu detection paths and includes achievement and interface catalogs for 14 languages:

English · Portuguese (Brazil) · Portuguese (Portugal) · Spanish · French · German · Italian · Russian · Polish · Korean · Simplified Chinese · Traditional Chinese · Japanese · Turkish.

Changing language does not reset achievement progress. English is used until a supported language is detected. Full in-game validation of every language remains ongoing.

## Installation

### Windows

[![Download Achievements.dll](https://img.shields.io/badge/Download-Achievements.dll-107C10?style=for-the-badge&logo=github)](https://github.com/iamdopamine/Meritline/releases)

1. Download `Achievements.dll` from the [Releases](https://github.com/iamdopamine/Meritline/releases) page.
2. Close the game.
3. Place the DLL in your compatible runtime's `mods` folder, replacing the previous Meritline DLL if present.
4. Launch the game normally.

```text
Runtime/
└── mods/
    └── Achievements.dll
```

Keep the notices supplied with the release. Console notification styles require Microsoft Edge WebView2 Runtime on Windows. No separate Meritline installer is required.

### Linux (PengVIn `pengvin_mod_entry` ABI v1.6)

Meritline also builds as a native Linux `x86_64` `.so` plugin (`pengvin_mod_entry` ABI v1.6) for [PengVIn](https://iris.radicle.network/z2K8fticzSEZb5PF9YDFk2GHY3V3b) (`unstable` branch), rendering natively through PengVIn's `Overlay` and `AudioApi` interfaces without WebView2 or Wine GDI.

1. Place `libachievements.so` (or rename it, e.g. `meritline.so`) in your PengVIn ASI folder (`<asi-root>/meritline.so` or `<asi-root>/plugins/meritline.so`).
2. Configure `~/.config/PengVIn/config.toml`:
   ```toml
   [dev]
   asi = "/path/to/asi"
   ```
3. Launch the game normally.
   - Settings (`achievements.ini`), progress (`progress.txt`), pinned achievements, custom themes (`themes/`), custom icons (`icons/`), and logs (`achievements.log`) are stored in PengVIn's `data_dir` for the plugin.
   - Open Meritline from the native **Achievements** entry in the pause menu (with its own native trophy icon), by pressing the **Xbox Guide / PS / Home** button (`PAD_EXTRA_GUIDE` via ABI v1.6 `input_more.pad_extras`), or with **Ctrl + Shift + F8** on keyboard.
   - Additional controller combos are optional and configurable in settings (the legacy `LS + Y` default is disabled).
   - Pressing **B** / **Back** inside the Achievement Hub closes the overlay directly back to the game or pause menu.
   - Toast and sound toggles are also exposed in PengVIn's Mod Menu via `config`, and the toggle hotkey is registered under `toggle_hub` via `actions`.

## Controls

| Action | Xbox | PlayStation | Keyboard |
|---|---|---|---|
| Open / close Hub | Guide | PS | Ctrl + Shift + F8 |
| Previous tab | LB | L1 | Q |
| Next tab | RB | R1 | E |
| Navigate | D-Pad / Left Stick | D-Pad / Left Stick | Arrow keys |
| Select | A | Cross | Enter |
| Back | B | Circle | Follow on-screen prompt |

Opening and tab navigation shortcuts can be customized. Guide and PS button availability depends on the detected input path. If Windows Xbox Game Bar intercepts Guide, disable its controller shortcut or choose another opening shortcut in Meritline.

## Save Data and Runtime Updates

Achievement progress is stored locally outside the runtime installation:

```text
%LOCALAPPDATA%\victory\Achievements
```

Keep your game saves and local achievement data when switching compatible runtimes. There is no need to start a new game. Preferences are stored in the current user's Windows Registry under `HKEY_CURRENT_USER\Software\Meritline`.

## Building from Source

### Windows Requirements

- Windows 10 or 11 (64-bit).
- [Git](https://git-scm.com/downloads) and [Rust](https://rustup.rs/) stable.
- [Visual Studio C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with Desktop development with C++ and Windows SDK.
- [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/).

### Windows Build

```powershell
git clone https://github.com/iamdopamine/Meritline.git
cd Meritline
rustup target add x86_64-pc-windows-msvc
powershell -NoProfile -ExecutionPolicy Bypass -File .\Build.ps1
```

The build script prepares native dependencies, validates embedded notification resources, runs automated tests and builds the release DLL. It may download the pinned WebView2 SDK if needed.

```text
dist\Achievements.dll
```

The script reports the SHA-256 hash of the compiled DLL. See [the build guide](docs/BUILD.md) for additional details. Independent builds may differ due to compiler versions, inputs and build environments.

### Linux Build

See the [build guide](docs/BUILD.md) for PengVIn build instructions.

## Performance and Privacy

Meritline uses native Rust rendering for the Hub, event-driven achievement tracking, cached interface resources and read-only native playtime sampling. Detailed performance benchmarks remain pending.

Achievement progress, pins and preferences are stored locally. No external account or cloud synchronization is required. Update checks contact GitHub for release information. Achievements and trophies are local and are not synchronized with Xbox Live or PlayStation Network.

## Community

**Built for players. Shaped by the community.**

Join our Fluxer community to follow development, share feedback, suggest features and help test upcoming updates.

[![Join our community](https://img.shields.io/badge/Join_our_community-Fluxer-5865F2?style=for-the-badge)](https://fluxer.gg/rHJRWvaw)

Thank you to SardineCat, Stebulous, anth_iv, Zote1181, jiggs, Kuro and everyone contributing feedback, testing and development.

## Support the Project

If you enjoy Meritline, consider leaving a star on GitHub. Feedback and contributions are welcome through [Issues](https://github.com/iamdopamine/Meritline/issues) and [Pull Requests](https://github.com/iamdopamine/Meritline/pulls). If you would like to support ongoing development, you can contribute through Ko-fi or LivePix. Donations are optional.

[![Ko-fi](https://img.shields.io/badge/Ko--fi-Support-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white)](https://ko-fi.com/iamdopamine)
[![LivePix](https://img.shields.io/badge/LivePix-Support-00BFA5?style=for-the-badge)](https://livepix.gg/iamdopamine)

Ko-fi — from $1 · LivePix — from R$1 (Brazil).

[![Star Meritline](https://img.shields.io/github/stars/iamdopamine/Meritline?style=for-the-badge&logo=github&label=Star%20Meritline)](https://github.com/iamdopamine/Meritline)

## Disclaimer

Meritline is an unofficial community project. It is not affiliated with or endorsed by Rockstar Games, Take-Two Interactive, Microsoft, Xbox, Sony or PlayStation. Local achievements do not grant official Xbox Gamerscore or PlayStation trophies. Third-party resources remain subject to their respective terms and notices.

---

<div align="center">

**Meritline. Every achievement matters.**

</div>
