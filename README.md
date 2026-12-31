# Aula F75 BetterDrivers

An unofficial, lightweight configurator for the AULA F75 (USB cable or 2.4G dongle). Untested on hardware.

## Download (Windows)

**[Download the installer](https://github.com/NitroGT/Aula-F75-BetterDrivers/releases/latest/download/Aula-F75-BetterDrivers-Setup.exe)**

## Features

- Connects by itself and saves as you make changes
- Named effects and color swatches
- Drag to paint keys, click to remap
- Color wheel, live keyboard preview, saved designs
- Music sync and custom effect colors (dongle only)
- AI Studio: describe a design in chat (needs your own API key)
- Sleep timer and one-step restore

    cargo run --release

Linux needs `libudev-dev` and access to the hidraw device.

Protocol notes: https://github.com/trenbolone1122/aula-f75-linux
and https://github.com/bakiakyol/aula-f75-hub
