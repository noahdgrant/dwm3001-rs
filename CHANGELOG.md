# Changelog

## [0.2.0](https://github.com/noahdgrant/dwm3001c-rs/compare/v0.1.0...v0.2.0) (2026-12-24)


### ⚠ BREAKING CHANGES

* **dw3110:** let the error types grow without breaking users ([#40](https://github.com/noahdgrant/dwm3001c-rs/issues/40))
* **dw3110:** ignore frames for other boards ([#23](https://github.com/noahdgrant/dwm3001c-rs/issues/23))
* **dw3110:** wake up faster and listen with less power ([#21](https://github.com/noahdgrant/dwm3001c-rs/issues/21))
* **dw3110:** report the signal strength of each received frame ([#19](https://github.com/noahdgrant/dwm3001c-rs/issues/19))
* **dw3110:** secure receive times with a scrambled timestamp sequence ([#12](https://github.com/noahdgrant/dwm3001c-rs/issues/12))

### Features

* **dw3110:** help measure the antenna delay ([#20](https://github.com/noahdgrant/dwm3001c-rs/issues/20)) ([8488163](https://github.com/noahdgrant/dwm3001c-rs/commit/8488163b7e8c9b817cbe3e709be12b448bbf52e1))
* **dw3110:** ignore frames for other boards ([#23](https://github.com/noahdgrant/dwm3001c-rs/issues/23)) ([bbd4a97](https://github.com/noahdgrant/dwm3001c-rs/commit/bbd4a97d3a7ed69fc606a020f31a87092ea4b8e5))
* **dw3110:** let the error types grow without breaking users ([#40](https://github.com/noahdgrant/dwm3001c-rs/issues/40)) ([a090018](https://github.com/noahdgrant/dwm3001c-rs/commit/a090018a9448b7cf49488300d17c32ffba03f638))
* **dw3110:** recalibrate after a temperature change without sleeping ([#35](https://github.com/noahdgrant/dwm3001c-rs/issues/35)) ([4e85156](https://github.com/noahdgrant/dwm3001c-rs/commit/4e85156e5682f0b75318e8a77402fa2c0cacc552))
* **dw3110:** report the signal strength of each received frame ([#19](https://github.com/noahdgrant/dwm3001c-rs/issues/19)) ([0af3658](https://github.com/noahdgrant/dwm3001c-rs/commit/0af365889789157f64f1d6d8a06fda2cf4bddd78))
* **dw3110:** secure receive times with a scrambled timestamp sequence ([#12](https://github.com/noahdgrant/dwm3001c-rs/issues/12)) ([614973e](https://github.com/noahdgrant/dwm3001c-rs/commit/614973e5fce0f794cb3ebf507fc1f404e2b77fa5))
* **dw3110:** stop listening early when no frame starts ([#34](https://github.com/noahdgrant/dwm3001c-rs/issues/34)) ([e1bb653](https://github.com/noahdgrant/dwm3001c-rs/commit/e1bb6532cda726fd7ca6a1697692327360700f62))
* **dw3110:** wake up faster and listen with less power ([#21](https://github.com/noahdgrant/dwm3001c-rs/issues/21)) ([02279a1](https://github.com/noahdgrant/dwm3001c-rs/commit/02279a1bb0001e6828dd6f6c16efa6e32fd58e47))
* **dw3110:** work out how long a frame takes ([#33](https://github.com/noahdgrant/dwm3001c-rs/issues/33)) ([289520c](https://github.com/noahdgrant/dwm3001c-rs/commit/289520c561ae73d8d66450c0a312698fc031ab99))
* **dwm3001cdk:** example that shares a key over Bluetooth LE, then measures securely ([#22](https://github.com/noahdgrant/dwm3001c-rs/issues/22)) ([b68c09a](https://github.com/noahdgrant/dwm3001c-rs/commit/b68c09a8726bad92ec095a1736fa641717eb8d04))
* share a key over Bluetooth LE, then measure securely with it ([b68c09a](https://github.com/noahdgrant/dwm3001c-rs/commit/b68c09a8726bad92ec095a1736fa641717eb8d04))

## 0.1.0 (2026-12-23)


### ⚠ BREAKING CHANGES

* the crates dwm3001 and dwm3001-dk are now dwm3001c and dwm3001cdk, and their API is new.

### Features

* add an async DW3110 UWB driver ([#2](https://github.com/noahdgrant/dwm3001c-rs/issues/2)) ([47bc846](https://github.com/noahdgrant/dwm3001c-rs/commit/47bc8467a8e4f5066ffe1c0300dd5f1290b1a018))
* add working DWM3001C and DWM3001CDK board support ([#1](https://github.com/noahdgrant/dwm3001c-rs/issues/1)) ([f97e540](https://github.com/noahdgrant/dwm3001c-rs/commit/f97e540520b0893dafbf825db8f4e6d6374b3d51))
