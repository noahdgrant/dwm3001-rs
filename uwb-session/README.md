# uwb-session

The keys and messages of UWB ranging sessions in the style of FiRa. Two devices use them to
measure the distance between them. The aim is to work with FiRa devices of other makers too.

It has no driver, no I/O and no async, and does not allocate. Bring your own radio, for example
with [`dw3110`](https://github.com/noahdgrant/dwm3001c-rs/tree/main/dw3110).

## Status

This is an early version, and not on crates.io.

- It covers one controller and one controlee, double-sided two-way ranging with a deferred
  report, static STS, and no round hopping.
- It has no timing yet: your code has to send and listen at the right moment.
- It was not tested with the devices of other makers yet.
- It is not certified by FiRa, and this project is not affiliated with the FiRa Consortium.

## Security

**Do not use this to open a lock.** Static STS makes no secret of the distance, and does not
protect it:

- Every round uses the same STS and the same encryption again. So anyone can record a session and
  replay it.
- The messages are not confidential. All keys come from a constant that everyone knows and from the
  session's parameters.

## Example

A whole round. The controller and the controlee are two devices, with the same parameters.

```rust
use uwb_session::{
    Action, Addresses, Channel, Intervals, Params, PreambleCode, Session, VUpper, time_of_flight,
};

let addresses = Addresses { controller: 0x1234, controlee: 0x5678 };
let mut params = Params::new(0x89ab_cdef, Channel::Ch9, PreambleCode::Code10, addresses);
params.v_upper = VUpper([1, 2, 3, 4, 5, 6, 7, 8]);
let session = Session::new(params)?;

// Slot 0: the controller tells which slot is for what.
let schedule = session.schedule(0);
let frame = session.write_control(&schedule);

// The controlee follows it.
let control = session.read_control(&frame)?;
let Action::Range(received) = control.action else {
    panic!("nothing to do in this round");
};

// Slots 1 to 3: ranging frames. Load the STS of the slot before each one.
for slot in [received.initiation_slot(), received.response_slot(), received.final_slot()] {
    let sts = session.sts(slot);
    // radio.set_sts(&sts.key, sts.v)
}
// Each side has three timestamps, from its own clock.
let controller = Intervals::of_controller(1_000, 127_797_480, 255_591_400).unwrap();
let controlee = Intervals::of_controlee(5_000, 127_800_200, 255_595_400).unwrap();

// Slot 4: the controller sends its times.
let frame = session.write_report(&schedule, controller);
let report = session.read_report(&received, &frame)?;
let time = time_of_flight(report.controller, controlee);
assert_eq!(time.rctu(), 640);

// Slot 5: the controlee sends the result.
if let Some(frame) = session.write_result(&received, Some(time)) {
    let result = session.read_result(&schedule, &frame)?;
    let distance = result.time_of_flight.unwrap().metres();
    assert!((distance - 3.0).abs() < 0.01);
}
# Ok::<(), Box<dyn std::error::Error>>(())
```

`Session::radio_settings` tells how to set up the radio. Frames are without their checksum (FCS),
which the radio adds and checks.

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
