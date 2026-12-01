# Open Headphones Connect

An unofficial, open-source companion for Sony headphones on Windows 11 and macOS, and on the Mac
for Nothing and CMF earbuds and headphones and the Sennheiser MOMENTUM 4 too. Not made by or
affiliated with Sony, Nothing or Sennheiser.

[![Build](https://github.com/yaay/open-headphones-connect/actions/workflows/ci.yml/badge.svg)](https://github.com/yaay/open-headphones-connect/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/yaay/open-headphones-connect)](https://github.com/yaay/open-headphones-connect/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

<p align="center">
  <a href="docs/connect-card.mp4"><img src="docs/connect-card.webp" alt="The connect card: the headphones spin into view, then the battery level and noise mode appear" width="300"></a>
  &nbsp;&nbsp;
  <img src="docs/panel.png" alt="The tray panel: noise control, playback, equalizer and headphone settings" width="300">
</p>

## Download

### Windows

<a href="https://apps.microsoft.com/detail/9NXQ80TSQD95?mode=direct"><img src="https://get.microsoft.com/images/en-us%20dark.svg" alt="Get it from Microsoft" width="200"></a>

Windows 11, on PCs with Intel, AMD or ARM processors. The Microsoft Store version installs
without warnings and keeps itself up to date.

Or get the installer from the [latest release](https://github.com/yaay/open-headphones-connect/releases/latest):
`x64` for Intel and AMD processors, `arm64` for ARM. No administrator rights needed. It is not
code-signed, so Windows shows "Windows protected your PC" the first time: choose *More info*,
then *Run anyway*.

Pair the headphones in Windows first. The app then lives in the notification area: left-click
its icon for the panel, right-click to quit.

### Mac

Coming to the Mac App Store, where it is in Apple's review. Until then you can build it
yourself: macOS 15 or later, with Rust and Xcode's command-line tools, run `macos/run.sh app`.
[The Mac app's notes](macos/README.md) have the details.

Pair the headphones in System Settings first. The app then lives in the menu bar: click its
icon for the panel.

<p align="center">
  <img src="macos/store/screenshot-4.jpg" alt="The Mac app's panel, opened from the menu bar: noise control, the NC Optimizer, the paired devices and the headphone settings" width="640">
</p>

## What it does

- **Connect card** with a 3D model of your headphones, their battery and the noise mode,
  whenever they connect. Earbuds show the battery of each bud and of the case
- **Battery** in the tray icon or the menu bar, with a warning when it runs low (Windows)
- **Noise control**: noise cancelling, wind noise reduction and ambient sound with its level;
  on Nothing, CMF and the MOMENTUM 4, how strong the cancelling is
- **NC Optimizer** on the WH-1000XM3 and WH-1000XM4, which tunes noise cancelling to how you
  wear them
- **Equalizer**: presets, your own curve and Clear Bass
- **Headphone settings**: DSEE, Speak-to-Chat, touch panel, what the custom button or a tap on
  an earbud does, connecting to two devices, voice guidance, automatic power-off
- **Devices** your headphones are paired with: connect or disconnect one, and pick which one
  the sound comes from
- **Playback**: volume, play / pause, skip (Windows)
- **A keyboard shortcut** that switches the noise mode from anywhere: Ctrl+Alt+A on Windows,
  ⌥⌘A on the Mac
- **One-click connect / disconnect**, power off, and starting at login
- **Pairing from a card**: supported headphones in pairing mode nearby, not yet paired with
  your computer, get a card with a Pair button, as AirPods do (on Windows from the version
  after 0.3.0)

## Supported headphones

| Headphones | Status | Notes |
| --- | --- | --- |
| **WH-1000XM6** | ✅ Works | |
| **WH-1000XM4** | ✅ Works | |
| **WH-1000XM3** | ✅ Works | |
| **ULT WEAR** | ⚠️ Mostly works | The equalizer and the touch panel switch are fixed in 0.2.1, not yet confirmed ([a user's report](https://github.com/yaay/open-headphones-connect/issues/1)) |
| WH-1000XM5 | ❔ Untested | |
| WH-1000XM2 | ❔ Untested | |
| **WF-C510** | ⚠️ Mostly works | Tried on Windows: connects, shows the card and reads every setting; changing settings is not yet confirmed |
| WF-1000XM5, WF-1000XM4, WF-1000XM3 | ❔ Untested | |
| LinkBuds, LinkBuds S, Fit, Open, Clip | ❔ Untested | |
| WH-CH720N, WH-XB900N | ❔ Untested | |
| Nothing Ear (1), (2), (3), (a), Ear; Headphone (1) | ❔ Untested | Mac only: battery, noise control with its strength, EQ presets, in-ear detection, low latency |
| **CMF Buds Pro 2** | ⚠️ Mostly works | Mac only. Tried on real earbuds: battery for each bud, noise control and its strength, pausing when taken off, their colour on the card; the EQ presets and the two switches are not yet confirmed |
| CMF Buds 2, Buds, Buds Pro, Headphone Pro | ❔ Untested | Mac only, as above |
| Sennheiser MOMENTUM 4 | ❔ Untested | Mac only: battery, noise cancelling with its strength, transparent hearing, the five-band equalizer with Sennheiser's presets, Bass Boost, Podcast mode, pausing when taken off, on-head detection, the call settings, the touch panel and automatic power-off. Written from other projects' recordings of real headphones (firmware 3.37.3 and 3.38.3); this app has not been tried on a pair yet |
| Headphones from other brands | ❌ Not supported | Sony, Nothing, CMF and the Sennheiser MOMENTUM 4 only |

The Sony rows are for Windows and the Mac alike. "Works" means everything in the list above
that the model has: the connect card, battery, noise control, the equalizer and the
headphones' settings.

Is yours untested? Try it anyway, then [tell us how it went](https://github.com/yaay/open-headphones-connect/issues/new?template=headphones-report.yml).
That is how headphones move up this table.

## More

- [Supported headphones and reporting](docs/headphones.md)
- [Your own 3D model on the connect card](docs/custom-model.md)
- [Building and how it works](docs/development.md)
- [The Mac app: building, packaging and how it works](macos/README.md)
- [Changelog](CHANGELOG.md)

## Credits

Built on the protocol work of [SonyHeadphonesClient](https://github.com/Plutoberth/SonyHeadphonesClient)
by Plutoberth, [Sony Tray](https://github.com/abhiinhii/sony-tray) by abhiinhii, and
[SonyHeadphonesClient](https://github.com/mos9527/SonyHeadphonesClient) by mos9527, Amr Satrio
and contributors. The WH-1000XM5 on the connect card is the 3D model
[Sony Wh-1000xm5](https://sketchfab.com/3d-models/sony-wh-1000xm5-5d8aea0a780b49fa89c9c205912414e3) by Zalaneke, used under
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The MOMENTUM 4 on the Mac's connect card is
[Sennheiser Momentum 4 Headphones](https://sketchfab.com/3d-models/sennheiser-momentum-4-headphones-e2c062c5040843a7b73ae39d14a780b5)
by Virtuon, and a black pair is
[Sennheiser Momentum 4 headphones (edited)](https://sketchfab.com/3d-models/sennheiser-momentum-4-headphones-edited-feba2f8590d54700b24bd68d78848e6e)
by V0ID_01; both made smaller and used under the same licence.

Nothing and CMF support is written from what these MIT-licensed projects found on real
hardware: [something-x](https://github.com/SoaOaoS/something-x),
[nothinx](https://github.com/faustyu1/nothinx),
[omarchy-headphones](https://github.com/ncr/omarchy-headphones),
[nothing-toolbox](https://github.com/marc-alexis-com/nothing-toolbox),
[nothing-headphone-cli](https://github.com/LikelyLucid/nothing-headphone-cli) and
[nothing_helper](https://github.com/Kuksenok-i-s/nothing_helper).

Sennheiser MOMENTUM 4 support is written from what these projects found on real headphones:
[momentum-control](https://github.com/Ariazonaa/momentum-control), whose published recordings
the tests are made of, [momentum-menu](https://github.com/agrmohit/momentum-menu),
[m4-companion](https://github.com/Zhengyang-Liu/m4-companion),
[momentum4-control](https://github.com/f3Y0/momentum4-control) and
[momentum-control-macos](https://github.com/arjun1194/momentum-control-macos) (all MIT), and
[omarchy-momentumctl](https://github.com/timmo001/omarchy-momentumctl) (Apache-2.0).

The Nothing Headphone (1) model on the Mac's connect card is by
[Mehdi](https://www.instagram.com/mhdy.3d6/), used with his permission.

MIT licensed, apart from that model; see [LICENSE](LICENSE). Sony and its product names are trademarks of Sony Group
Corporation, and Nothing's, CMF's and Sennheiser's are their owners', used here only to say what
this software works with.
