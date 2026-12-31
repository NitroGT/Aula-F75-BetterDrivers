# Aula F75 BetterDrivers

An unofficial, lightweight configurator for the AULA F75 (USB cable). Tested and functioning

- Connects by itself and saves as you make changes
- Named effects and color swatches
- Drag to paint keys, click to remap
- Sleep timer and one-step restore

    cargo run --release

Linux needs `libudev-dev` and access to the hidraw device.

Protocol notes: https://github.com/trenbolone1122/aula-f75-linux
and https://github.com/bakiakyol/aula-f75-hub
