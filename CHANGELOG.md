# Changelog

Notable changes to Open Headphones Connect, newest first.

## 0.4.0 (2026-12-05)

- Mac: the Sennheiser MOMENTUM 4: battery, noise cancelling with its strength (high, mid, low,
  adaptive), transparent hearing, the five-band equalizer with Sennheiser's presets, Bass Boost,
  Podcast mode, pausing when taken off, on-head detection, answering calls when put on, Comfort
  Call, the touch panel and automatic power-off. Written from other projects' recordings of real
  headphones; not yet tried on a pair by this app, so reports are welcome. The card and the panel
  show a 3D model of them ("Sennheiser Momentum 4 Headphones" by Virtuon, and for a black pair "Sennheiser
  Momentum 4 headphones (edited)" by V0ID_01; both CC BY 4.0).
- Mac: Nothing and CMF earbuds and headphones (Ear, Headphone (1), CMF Buds and others): battery
  for each earbud and the case, noise cancelling with its strength (high, mid, low, adaptive),
  transparency, EQ presets, in-ear detection and low-latency mode. Not yet tried on real
  hardware; reports welcome.
- Mac: the connect card and the panel show each model's own picture where the app has one: 3D
  models of the CMF Buds Pro 2 (lid open, buds out) and the Nothing Headphone (1), and a clip of
  the CMF Headphone Pro.
- Mac: a card offers to pair supported headphones that are in pairing mode nearby and not yet
  paired with the Mac. Pair finds them, pairs and connects; "Offer to Pair New Headphones" in the
  menu turns it off. Tried with a WH-1000XM3.
- Windows: the same card, for Sony headphones in pairing mode nearby that are not yet paired
  with the PC. "Offer to pair new headphones" in the settings turns it off. Tried with a
  WH-1000XM3: seven seconds from the card appearing to paired and connected.

## 0.3.0 (2026-11-29)

- Windows: the NC Optimizer of the WH-1000XM3 and XM4, under noise control. It asks before a
  run, since a run plays test tones.
- Windows: choosing what the custom button, or a tap on an earbud, does, in the headphone
  settings.
- Windows: the devices the headphones are paired with, where they say: connect or disconnect
  one, and pick which one the sound comes from.
- Windows: Ctrl+Alt+A switches between noise cancelling and ambient sound from anywhere. Off
  until you turn it on in the settings.
- Windows: the connect card shows the battery of each earbud and of the case.
- Windows: Power off asks first, and the settings have a problem report to copy, which leaves
  out names and addresses.

## 0.2.2 (2026-11-29)

- Windows on ARM: the app now comes as a native build for ARM PCs, as an installer (`arm64`) and
  in the Microsoft Store. It starts and shows the connect card on an ARM machine, but has not
  been tried there with real headphones yet.
- Windows: the app now shares its headphone logic with the Mac app. What it does is unchanged.

## 0.2.1 (2026-11-21)

- ULT WEAR: the equalizer now works. Its messages carry an ULT mode that the app did not read, so
  it showed a single band and could not be changed ([#1](https://github.com/yaay/open-headphones-connect/issues/1)).
- ULT WEAR and other newer models: the touch panel switch now takes effect. The headphones ask
  for confirmation before changing it, and the app used to answer no.

## 0.2.0 (2026-11-21)

- The connect card shows a model of the headphones that are connected: the WH-1000XM5 and
  WH-1000XM6 get a realistic one ("Sony Wh-1000xm5" by Zalaneke, CC BY 4.0).
- Your own 3D models can be per headphone model: a file named after the headphones in a
  `models` folder wins over the general `model.glb`.
- Demo mode: `--demo WH-1000XM5` shows made-up headphones of any model, without Bluetooth.

## 0.1.0 (2026-11-21)

The first public release.

- Connect card with a 3D model, battery level and the active noise mode, shown every time the
  headphones connect.
- Battery percentage in the tray icon, with a notification at 20%.
- Noise control: noise cancelling, wind noise reduction, ambient sound with level and focus on
  voice, and off, for every noise-control layout in Sony's message tables.
- Playback: volume, play / pause and skipping tracks.
- Equalizer with the presets, bands and range each headset describes.
- Headphone settings: DSEE upscaling, Speak-to-Chat, pause when taken off, touch panel,
  connecting to two devices, voice guidance and automatic power-off.
- One-click connect / disconnect of the headphones' audio.
- Your own 3D model on the connect card, loaded from your settings folder.
- Start with Windows.

Tested on a WH-1000XM3 only. Second-generation models (WH-1000XM5 and later, WF-1000XM4 and
later, LinkBuds) are implemented from Sony's message tables and checked against recordings of
real WF-1000XM5 and LinkBuds Clip earbuds, but have never been connected to this app.
