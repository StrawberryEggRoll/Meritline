# Release checklist

- [ ] Review staged diff; ensure no private files or generated assets are tracked.
- [ ] Verify rights to redistribute HTML, JS bundles, fonts, icons, sounds and other embedded third-party resources; retain required notices and license texts.
- [ ] Build from a clean clone with authorized assets; verify SHA-256 and Rust tests.
- [ ] Test game startup, default Meritline notifications, all 11 console variants, sounds and volume, six positions, repeated notifications and progress persistence.
- [ ] Test FIX13 controller changes; publish only as pre-release and do not advertise DS4Windows support as confirmed.
- [ ] Publish release notes and `Achievements.dll` only after rights and validation checks pass. GitHub auto-generates source archives.
- [ ] Do not publish test logs, personal settings, backup folders or intermediate builds.
