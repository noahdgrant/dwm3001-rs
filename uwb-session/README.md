# uwb-session

UWB ranging sessions in the style of FiRa. Two devices use them to measure the distance between
them, several times a second. The aim is to work with FiRa devices of other makers too.

It has no driver, no I/O and no async, and does not allocate. It tells your code what to send and
when to listen, and your code tells it how that went. Bring your own radio, for example with
[`dw3110`](https://github.com/noahdgrant/dwm3001c-rs/tree/main/dw3110).

## Status

This is an early version, and not on crates.io.

- It covers one controller and one controlee, double-sided two-way ranging with a deferred
  report, static STS, and no round hopping.
- It was tested with a simulator, between two DWM3001C boards, and in both roles with a DWM3001CDK
  that runs the CLI firmware of Qorvo's SDK (DW3_QM33_SDK 1.1.0). It was not tested with a phone
  yet, or with the chips of other makers.
- It is not certified by FiRa, and this project is not affiliated with the FiRa Consortium.

## Security

**Do not use this to open a lock.** Static STS makes no secret of the distance, and does not
protect it:

- Every round uses the same STS and the same encryption again. So anyone can record a session and
  replay it.
- The messages are not confidential. All keys come from a constant that everyone knows and from the
  session's parameters.

## Example

The two devices need the same parameters. How they get them is up to your application, for example
over Bluetooth LE. Then each of them does one step after the other. `Radio` stands for your driver
here:

```rust
use std::num::NonZeroU32;

use uwb_session::{
    Addresses, Channel, Controlee, Controller, End, Frame, FrameStart, Instant, Limits, Outcome,
    Params, ParamsError, PreambleCode, Rmarker, Session, Step, Sts, VUpper, Window,
};

fn session() -> Result<Session, ParamsError> {
    let addresses = Addresses { controller: 0x1234, controlee: 0x5678 };
    let mut params = Params::new(0x89ab_cdef, Channel::Ch9, PreambleCode::Code10, addresses);
    params.v_upper = VUpper([1, 2, 3, 4, 5, 6, 7, 8]);
    Session::new(params)
}

/// Set it up with `Session::radio_settings`.
trait Radio {
    fn now(&mut self) -> Instant;
    fn sleep_until(&mut self, time: Instant);
    // These four return `Nothing`, `Damaged` or `TooLate` if they fail.
    fn send(&mut self, frame: &Frame, at: Rmarker) -> Outcome<'static>;
    fn send_sts(&mut self, sts: Sts, at: Rmarker) -> Outcome<'static>;
    fn receive_sts(&mut self, sts: Sts, window: Window) -> Outcome<'static>;
    fn receive<'a>(&mut self, buffer: &'a mut [u8], window: Window) -> Outcome<'a>;
    /// Starts at once, and listens until a frame comes, or until this time.
    fn listen<'a>(&mut self, buffer: &'a mut [u8], until: Option<Instant>) -> Outcome<'a>;
}

fn run_controller(radio: &mut impl Radio) -> Result<End, ParamsError> {
    // Leave the radio 1 ms for the first frame: 63,897,600 RCTU.
    let start = FrameStart(Instant::from_rctu(radio.now().rctu() + 63_897_600));
    let mut controller = Controller::new(session()?, Limits::default(), start);
    let mut buffer = [0; 125];
    loop {
        let step = controller.step();
        if let Step::Finished(end) = step {
            return Ok(end);
        }
        if let Some(round) = controller.report(take(radio, step, &mut buffer)) {
            match round.result {
                Ok(result) => match result.time_of_flight {
                    Some(time) => println!("block {}: {} m", round.block, time.metres()),
                    None => println!("block {}: the controlee did not tell", round.block),
                },
                Err(failure) => println!("block {}: {failure}", round.block),
            }
        }
        // To end the session on both sides: controller.stop();
    }
}

fn run_controlee(radio: &mut impl Radio) -> Result<End, ParamsError> {
    // It can start at any time. It ends when the controller says so, or if it did not hear
    // the controller for 50 rounds.
    let mut controlee = Controlee::new(session()?, NonZeroU32::new(50));
    let mut buffer = [0; 125];
    loop {
        let step = controlee.step();
        if let Step::Finished(end) = step {
            return Ok(end);
        }
        if let Some(round) = controlee.report(take(radio, step, &mut buffer)) {
            println!("{round:?}");
        }
    }
}

fn take<'a>(radio: &mut impl Radio, step: Step, buffer: &'a mut [u8]) -> Outcome<'a> {
    match step {
        Step::Send { frame, at } => radio.send(&frame, at),
        Step::SendSts { sts, at } => radio.send_sts(sts, at),
        Step::Receive { window } => radio.receive(buffer, window),
        Step::ReceiveSts { sts, window } => radio.receive_sts(sts, window),
        Step::Search { until } => radio.listen(buffer, until),
        Step::Wait { until } => {
            radio.sleep_until(until);
            Outcome::Waited
        }
        Step::Finished(_) => Outcome::Nothing,
    }
}
```

Things to know for your driver:

- Times are those of the radio's own clock, a 40-bit counter of 1/63.8976 GHz. It must not stop
  during a session, so do not put the radio to sleep.
- Send times are those of the ranging marker (`Rmarker`), the end of the SFD, at the antenna.
  Report when the frame really was sent: many radios round the time.
- Data frames have no STS (SP0), ranging frames nothing but an STS (SP3). A round switches twice.
- There is about 1.8 ms for each step with slots of 2 ms. Log a result after the next step has
  started, or keep it short.
- Most of that time can go into AES: see below.
- Frames are without their checksum (FCS), which the radio adds and checks.

## AES

A session encrypts or decrypts a message with 6 or 8 blocks of AES-128. The controlee has to do that
twice between two slots: it reads the report of the controller, and then writes its own. By default
that happens in software (`SoftwareAes`), which is slow on a small processor. On a Cortex-M4 at
64 MHz (nRF52833), a message takes about 0.7 ms with `opt-level = "s"`, so two do not fit into a slot
of 2 ms next to the rest of the work. With `opt-level = 3` it is 0.5 ms, and they only just fit.

Most microcontrollers can do AES in hardware. Implement `Aes128` for that, a single function that
encrypts one block, and create the session with `Session::with_aes`. The nRF52833 takes about 7 µs
for a block, so less than 0.1 ms for a message. The `session_controller` and `session_controlee`
examples of the `dwm3001c` crate do this, with a real radio.

Without such hardware, choose longer slots with `Params::slot_rstu` on both devices, and build with
`opt-level = 3`.

## Logs

With the `defmt` feature, the types can be logged with `defmt`. Logs never show the keys.

## Where the code comes from

This crate is a clean-room implementation, so that it can have the MIT license. A separate reader
studied Qorvo's published source, which is under the GPL, and described the protocol in
[`PROTOCOL.md`](https://github.com/noahdgrant/dwm3001c-rs/blob/main/uwb-session/PROTOCOL.md).
The code was written from that description only.

If you have read Qorvo's MAC source, please do not write code for this crate. Reports of what goes
wrong are welcome. See
[issue #62](https://github.com/noahdgrant/dwm3001c-rs/issues/62).

## License

[MIT](https://github.com/noahdgrant/dwm3001c-rs/blob/main/LICENSE)
