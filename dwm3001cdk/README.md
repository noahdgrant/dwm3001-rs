# dwm3001cdk

Board support crate for the
[Qorvo DWM3001CDK](https://www.qorvo.com/products/p/DWM3001CDK) development kit, built on
the `dwm3001c` crate for the module and on [Embassy](https://embassy.dev).

```rust,ignore
let board = Dwm3001cdk::new(dwm3001cdk::config());
let mut led = board.leds.d9;
let mut button = board.sw2;

button.wait_for_press().await;
led.on();
```

| Board part        | nRF52833                                                     |
| ----------------- | ------------------------------------------------------------ |
| D9, green LED     | P0.04                                                        |
| D10, blue LED     | P0.05                                                        |
| D11, red LED      | P0.22                                                        |
| D12, red LED      | P0.14                                                        |
| SW1               | Reset                                                        |
| SW2               | P0.02                                                        |
| J-Link UART       | TX P0.19, RX P0.15 (also J10 pins 10 and 8)                  |
| J10 I2C           | SDA P0.26, SCL P0.23                                         |
| J10 SPI           | MOSI P0.27, MISO P0.07, SCK P0.31, CS P0.30                  |
| J10 pin 15        | P0.28                                                        |

This comes from the DWM3001CDK quick start guide (Rev B) and the board's Zephyr port.

The features are those of the `dwm3001c` crate.
