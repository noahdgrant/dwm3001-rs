# Changelog

## [0.3.0](https://github.com/noahdgrant/dwm3001c-rs/compare/v0.2.0...v0.3.0) (2026-12-26)


### Features

* **dw3110:** acknowledge frames automatically ([#81](https://github.com/noahdgrant/dwm3001c-rs/issues/81)) ([601d178](https://github.com/noahdgrant/dwm3001c-rs/commit/601d17862e705955791c0b2550ba9fc3d4ad432d))
* **dw3110:** change the settings without a reset ([#71](https://github.com/noahdgrant/dwm3001c-rs/issues/71)) ([8ddafc6](https://github.com/noahdgrant/dwm3001c-rs/commit/8ddafc6615fc97925030e81353c8fc5c422ab9fd))
* **dw3110:** encrypt and decrypt frames ([#83](https://github.com/noahdgrant/dwm3001c-rs/issues/83)) ([772d8b0](https://github.com/noahdgrant/dwm3001c-rs/commit/772d8b0517f656e057776291c38b9e2631bec9f5))
* **dw3110:** keep transmitting, for tests in a lab ([#70](https://github.com/noahdgrant/dwm3001c-rs/issues/70)) ([965d0ae](https://github.com/noahdgrant/dwm3001c-rs/commit/965d0ae1d8bfc8696c09789678ffd9749f257e47))
* **dw3110:** protect the SPI bus with a checksum ([#78](https://github.com/noahdgrant/dwm3001c-rs/issues/78)) ([9edc1a3](https://github.com/noahdgrant/dwm3001c-rs/commit/9edc1a3663314ef241204d0b65357524decc07b2))
* **dw3110:** read and write any register ([#68](https://github.com/noahdgrant/dwm3001c-rs/issues/68)) ([dff039d](https://github.com/noahdgrant/dwm3001c-rs/commit/dff039d0bd13ab6fa6e72931d1dc0940f63b7c51))
* **dw3110:** read the channel impulse response ([#69](https://github.com/noahdgrant/dwm3001c-rs/issues/69)) ([664c863](https://github.com/noahdgrant/dwm3001c-rs/commit/664c863b1d00f6cb981a1d14f9c340592faafc57))
* **dw3110:** read the supply voltage ([#73](https://github.com/noahdgrant/dwm3001c-rs/issues/73)) ([46a1f59](https://github.com/noahdgrant/dwm3001c-rs/commit/46a1f594034d192fd8a741c0098c87c5a7c79e98))
* **dw3110:** receive into two buffers ([#82](https://github.com/noahdgrant/dwm3001c-rs/issues/82)) ([24b410b](https://github.com/noahdgrant/dwm3001c-rs/commit/24b410b239786df37dd428659994720f6de09661))
* **dw3110:** send and receive STS frames without data ([#67](https://github.com/noahdgrant/dwm3001c-rs/issues/67)) ([24ddedc](https://github.com/noahdgrant/dwm3001c-rs/commit/24ddedc863710b55f67a6fda4feb143e8f3cd659))
* **dw3110:** send data without the STS while it is on ([#93](https://github.com/noahdgrant/dwm3001c-rs/issues/93)) ([6cc4149](https://github.com/noahdgrant/dwm3001c-rs/commit/6cc4149e6b21002d0da86bb08ff2f7273b977c55))
* **dw3110:** send only if the channel is clear ([#79](https://github.com/noahdgrant/dwm3001c-rs/issues/79)) ([bc61d59](https://github.com/noahdgrant/dwm3001c-rs/commit/bc61d59197215af3d0961f13235fdb533a98d3ef))
* **dw3110:** sleep for a set time or after a frame ([#74](https://github.com/noahdgrant/dwm3001c-rs/issues/74)) ([c31c1aa](https://github.com/noahdgrant/dwm3001c-rs/commit/c31c1aa8af30db9769576cf80d5dcc1107372dd7))
* **dw3110:** support 64-bit addresses and other frame types ([#80](https://github.com/noahdgrant/dwm3001c-rs/issues/80)) ([b60820f](https://github.com/noahdgrant/dwm3001c-rs/commit/b60820fcffda1a65e2fba93fe52a8e07429ec7e6))
* **dw3110:** trim the crystal ([#72](https://github.com/noahdgrant/dwm3001c-rs/issues/72)) ([023e490](https://github.com/noahdgrant/dwm3001c-rs/commit/023e4903d5bc948f97095f6ba6b97831f40a79d5))
* **dw3110:** use the chip's GPIO pins ([#77](https://github.com/noahdgrant/dwm3001c-rs/issues/77)) ([90e100a](https://github.com/noahdgrant/dwm3001c-rs/commit/90e100a3912c844272bb4b55b7f3d778216f4b22))
* **dwm3001cdk:** let the Bluetooth examples use NimBLE's controller ([#101](https://github.com/noahdgrant/dwm3001c-rs/issues/101)) ([3660102](https://github.com/noahdgrant/dwm3001c-rs/commit/3660102f239ea6644cf87ee6c8ce52bf0e084b41))
* **dwm3001c:** range between two boards with uwb-session ([#95](https://github.com/noahdgrant/dwm3001c-rs/issues/95)) ([acc5f16](https://github.com/noahdgrant/dwm3001c-rs/commit/acc5f16a84614d10657bf578aa948be406c67aff))
* **dwm3001c:** use the default session of Qorvo's CLI in the session examples ([#97](https://github.com/noahdgrant/dwm3001c-rs/issues/97)) ([a828a3f](https://github.com/noahdgrant/dwm3001c-rs/commit/a828a3f3bd417b0597cb10a68b3321e8d8144628))
* **uwb-session:** derive the keys and read and write the messages ([#88](https://github.com/noahdgrant/dwm3001c-rs/issues/88)) ([f55c648](https://github.com/noahdgrant/dwm3001c-rs/commit/f55c64894050c1b0fc9fdceaf1f3958f069d6864))
* **uwb-session:** let the application supply AES ([#94](https://github.com/noahdgrant/dwm3001c-rs/issues/94)) ([18377d0](https://github.com/noahdgrant/dwm3001c-rs/commit/18377d093dec7c99c836ab11eb5336de32dc0a21))
* **uwb-session:** run ranging rounds on time ([#90](https://github.com/noahdgrant/dwm3001c-rs/issues/90)) ([1719e0b](https://github.com/noahdgrant/dwm3001c-rs/commit/1719e0b04ec1275c2470d0159c185fff0966a55a))


### Bug Fixes

* **dw3110:** stop rejecting good STS frames ([#64](https://github.com/noahdgrant/dwm3001c-rs/issues/64)) ([ceedeef](https://github.com/noahdgrant/dwm3001c-rs/commit/ceedeef4f15326da4bf989e5813f55d75720431d))
* **dw3110:** try again if the PLL does not lock ([#65](https://github.com/noahdgrant/dwm3001c-rs/issues/65)) ([403a285](https://github.com/noahdgrant/dwm3001c-rs/commit/403a285b660c4b7630e985b9a6eeec2835f45d2a))
* **dw3110:** wake a chip that is still falling asleep ([#76](https://github.com/noahdgrant/dwm3001c-rs/issues/76)) ([4b232aa](https://github.com/noahdgrant/dwm3001c-rs/commit/4b232aa9ab29014956ebb70364d07e8b3f25f33f))
* **dwm3001c:** make the UWB chip answer after a power-up ([#85](https://github.com/noahdgrant/dwm3001c-rs/issues/85)) ([befab66](https://github.com/noahdgrant/dwm3001c-rs/commit/befab669bd9379a20c0ad3f1ddfb23db083eb973))
* **dwm3001c:** stop misreading the DW3110 while Bluetooth is on ([#105](https://github.com/noahdgrant/dwm3001c-rs/issues/105)) ([d7a7722](https://github.com/noahdgrant/dwm3001c-rs/commit/d7a77220a89f3d4be19763fb1fe1682b167bea78))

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
