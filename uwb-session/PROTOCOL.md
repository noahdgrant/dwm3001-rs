# FiRa ranging over the air: functional description

What this is: a description of the air protocol spoken by one existing implementation ("the studied implementation"), written so that a new implementation can interoperate with it. It contains no source text. Terms are those of IEEE 802.15.4/4z and general FiRa vocabulary; other names are made up for this document.

## 0. Conventions

**Evidence marks**

| Mark | Meaning |
|---|---|
| [S] | seen directly in the studied implementation |
| [V] | reproduced with an independent script against the test vectors in section 11 |
| [I] | inferred, with the reason given |
| [P] | from public non-GPL material, listed in section 13 |
| [choice] | probably a choice of the studied implementation, not needed to interoperate |
| [R] | recommendation of this document, for a case that the studied implementation handles badly or not at all. Not a FiRa rule |

A section heading with a mark applies to the whole section unless a line says otherwise.

**Numbers.** Byte strings are written in the order in which they are fed to the crypto or sent. "LE" is least significant byte first, "BE" most significant byte first. `||` is concatenation. Bit 0 is the least significant bit. All 32-bit index arithmetic is modulo 2^32, also when a receiver goes back from an index to a block number (8.5).

**Roles.** The controller is always the initiator, and the controlee always the responder [S]. The controller sends the measurement report and the controlee computes the distance first.

**Message names and type numbers** [S][V for 0 to 5]

| Type | Message | Short | Sender | Radio frame |
|---|---|---|---|---|
| 0 | ranging initiation | RIM | controller | ranging frame (SP3) |
| 1 | ranging response | RRM | controlee | ranging frame (SP3) |
| 2 | ranging final (DS-TWR only) | RFM | controller | ranging frame (SP3) |
| 3 | control | CM | controller | data frame (SP0) |
| 4 | measurement report | MRM | controller | data frame (SP0) |
| 5 | result report | RRRM | controlee | data frame (SP0) |
| 6 | control update | CUM | – | reserved here; never sent, content not interpreted |

7 to 15 are unassigned.

**Time units** [S]

| Unit | Definition | Value |
|---|---|---|
| chip | 1 / 499.2 MHz | 2.0032 ns |
| RCTU | 1/128 chip; 63.8976 GHz | about 15.65 ps |
| tick | 32 chips = 4096 RCTU; 15.6 MHz. Schedule resolution of the studied implementation [choice] | about 64.1 ns |
| RSTU | 416 chips = 13 ticks = 53248 RCTU | about 833.33 ns; 1200 RSTU = 1 ms |

## 1. Overview of one session

1. Both sides obtain the same session parameters out of band (section 2). Nothing in the air protocol negotiates them.
2. Both derive the same keys (section 4).
3. Time is divided into blocks. Each block is divided into rounds, and each round into slots. One session uses one round in a block. Without hopping that is round 0.
4. In the round the controller sends a CM in slot 0. It tells which message is in which slot.
5. The three SP3 frames follow, one per slot, then the MRM, then the RRRM.
6. The controlee computes the time of flight from the MRM and its own timestamps, and returns it in the RRRM.

Base sequence, one controlee, deferred, result report on [S][V: identical slot plan in the control vector]:

| Slot | DS-TWR | Direction | SS-TWR | Direction |
|---|---|---|---|---|
| 0 | CM | controller to controlee | CM | controller to controlee |
| 1 | RIM | controller to controlee | RIM | controller to controlee |
| 2 | RRM | controlee to controller | RRM | controlee to controller |
| 3 | RFM | controller to controlee | MRM | controller to controlee |
| 4 | MRM | controller to controlee | RRRM | controlee to controller |
| 5 | RRRM | controlee to controller | | |

A round must therefore have at least 6 slots (DS) or 5 (SS), one fewer without the result report [I: from the slot plan].

## 2. Session parameters

### 2.1 Table [S]

"Same" means that both sides must have the same value. "Digest" means that the value also goes into the key schedule (section 4.1), so that a difference makes every STS and every encrypted payload wrong.

| Parameter | Values; unit | Default | Same | Digest |
|---|---|---|---|---|
| Session ID | 32 bits | none | yes | yes |
| Device type | 0 controlee, 1 controller | 0 | opposite | no |
| Ranging round usage | 1 SS-TWR deferred, 2 DS-TWR deferred. (0 is defined as one-way, unused) | 2 | yes | yes |
| STS configuration | 0 static, 1 dynamic, 2 dynamic with a key per controlee, 3 provisioned, 4 provisioned with a key per controlee | 0 | yes | yes |
| Multi-node mode | 0 unicast, 1 one-to-many, 2 many-to-many (no implementation) | 0 | yes | yes |
| Channel | 5 or 9 with this radio | radio setting; no protocol default | yes | yes |
| Preamble code | use 9 to 12 (3.1) | radio setting; no protocol default | yes | yes |
| Slot duration | RSTU; limits in 2.2 and 8.7 | 2400 (2 ms) | yes | yes, in µs |
| Block duration | ms | 200 | yes | no |
| Round duration | slots | 30 | yes when hopping; otherwise needed for the STS index of rounds above 0 and for range checks | no |
| Ranging frame layout | 0 SP0, 1 SP1, 3 SP3 (2 reserved) | 3 | yes | yes |
| SFD number | BPRF: 0 or 2 | 2 | yes | yes |
| Payload bit rate | 0 = 6.81, 1 = 7.80, 2 = 27.2, 3 = 31.2 Mbit/s | 0 | yes | yes |
| Preamble length | 0 = 32, 1 = 64 symbols (BPRF: only 1) | 1 | yes | yes |
| PRF mode | 0 BPRF, 1 HPRF, 2 HPRF with high data rate | 0 | yes | no |
| PHR bit rate | 0 = 850 kbit/s, 1 = 6.81 Mbit/s | 0 | yes | no |
| STS segments | 0 to 4; BPRF with SP3: 1 | 1 | yes | no |
| STS segment length | 0 = 32, 1 = 64, 2 = 128 (units of 512 chips); use 1 with BPRF (3.1) | 1 | yes | no |
| FCS type | 0 CRC-16, 1 CRC-32 | 0 | yes | yes |
| Static STS upper half | 8 bytes, called V-upper here (4.5) | zeros | yes, static STS | no |
| Controller address | 16 bits; configured on the controlee as its peer | FFFF | yes | no |
| Controlee address | 16 bits; a list on the controller | none | yes | no |
| Block stride | 0 to 255: number of blocks skipped after each used block | 0 | no: sent in the CM | no |
| Round hopping | 0 or 1 | 0 | no: sent in the MRM | no |
| Result report phase | 0 or 1 | 1 | no: sent in the CM | no |
| Contents of result report | ToF, azimuth, elevation, figure of merit: each on or off | only ToF on | no: sent in the RRRM | no |
| Initiation time | ms from start of session to block 0 | 0 | no | no |
| Maximum consecutive failed rounds | count, see 8.6; 0 = no limit | 0 | no | no |
| Maximum number of measurements | count of rounds, with or without a result, see 8.6; 0 = no limit | 0 | no | no |
| Key rotation and exponent n | on/off; 2^n blocks | off | yes; not for static STS | no |

The parameters for "measurement report at the initiator", for non-deferred mode and for the number of in-band termination attempts exist in name only. They have no effect in the studied implementation [S]. Do not use them with this peer.

### 2.2 Consistency rules [S]

- Slot, block and round durations are not zero. Round duration (slots) × slot duration ≤ block duration.
- Slots per block = floor(block duration / slot duration). With defaults: 200 ms / 2 ms = 100.
- Rounds per block = floor(slots per block / slots per round). With defaults: 3.
- BPRF: SFD 0 or 2, rate 0, preamble 64, at most one STS segment, code 9 to 24 (but see 3.1 for 13 to 24).
- SP0 as the ranging frame needs 0 segments; the others need at least 1.

**Slot duration limits.** Apart from the first rule there is no minimum and no maximum in the studied implementation [S]. Practical limits:

- Maximum: 65535 µs, because the digest holds only the low 16 bits of the value in µs, and because the 32-bit time fields end at 67.2 ms [I]. In one-to-many a reply time spans several slots, and all of them together must stay below 67.2 ms [I].
- Minimum: given by frame length and processing time, see 8.7. No FiRa minimum was found.

## 3. Radio settings

### 3.1 The default profile for scope 1 [S]

| Item | Value |
|---|---|
| PHY | HRP UWB, 64 MHz mean PRF, BPRF |
| Channel, code | 9 or 5; one of codes 9 to 12, equal for sending and receiving |
| Preamble | 64 symbols |
| SFD | number 2: the 8-symbol sequence −1 −1 −1 +1 −1 −1 +1 −1 |
| Data frames (CM, MRM, RRRM) | SP0: preamble, SFD, PHR, payload. No STS |
| Ranging frames (RIM, RRM, RFM) | SP3: preamble, SFD, STS. No PHR, no payload, no FCS, hence no MAC content |
| PHR | the standard one, 850 kbit/s (or 6.81 if configured). Not the vendor's long-frame mode |
| Payload | 6.81 Mbit/s |
| STS | 1 segment of 64 units (length code 1) |
| FCS | CRC-16, made and checked by the radio |

SFD number 0 is the older 8-symbol sequence 0 +1 0 −1 +1 0 0 −1. Preamble plus SFD take 72 symbols × 508 chips = 36576 chips = 1143 ticks = 73.27 µs [S].

The radio must switch between SP0 and SP3 inside a round, once before slot 1 and once after the RFM.

CRC-32 can be selected and then changes the digest, but the DW3000 driver still uses CRC-16. Use type 0 [S].

**Preamble codes 13 to 24.** Not usable with this peer. Its parameter check lets 9 to 24 pass for BPRF, but its radio driver refuses everything except 9 to 12 at 64 MHz PRF, so a session with another code does not run [S]. They are not codes for a 128 MHz PRF, though: public documentation describes 9 to 24 as 127-symbol codes for the 62.4 MHz mean PRF, and 25 to 32 as 91-symbol codes [P: MathWorks]. Android offers only 9 to 12 and 25 to 32 [P]. Accept only 9 to 12 for BPRF [R].

**STS segment length.** The studied implementation accepts 32, 64 and 128 with BPRF, without a restriction, and its radio driver can send all three [S]. Public documentation of the standard gives 64 as the only BPRF length [P: MathWorks]. So a peer may be *configured* otherwise, but only out of band: the length is not in the digest and not in any message, and a difference shows only as rejected SP3 frames [S]. Use 64; support for other lengths is optional [R].

### 3.2 Preset numbers

The studied implementation has **no numbered presets**. It sets every item one by one [S]. Public Android code only shows that FiRa numbers six BPRF sets (1 to 6) as capability bits. It does not define them [P]. This document gives no mapping from number to settings: do not guess one.

### 3.3 Reference point of a frame [S]

Two different points in a frame are used:

- **Frame start**: the first preamble symbol. The slot grid refers to it.
- **RMARKER**: the end of the SFD, 73.27 µs after the frame start with the default profile. All ranging timestamps refer to it. In SP3 the RMARKER is also the reference of the first STS segment.

## 4. Key schedule for static STS [S][V]

All ciphers are AES-128. CMAC is AES-CMAC (RFC 4493) with a full 16-byte output.

### 4.1 Parameter string and digest

The parameter string has 17 bytes:

| Offset | Bytes | Content |
|---|---|---|
| 0 | 1 | ranging round usage (2 for DS-TWR deferred, 1 for SS-TWR deferred) |
| 1 | 1 | STS configuration (0 for static) |
| 2 | 1 | multi-node mode (0 for unicast) |
| 3 | 1 | channel number |
| 4 | 2 | slot duration in **µs**, BE (2400 RSTU = 2000 µs = `07 d0`) |
| 6 | 1 | FCS type |
| 7 | 1 | ranging frame layout (3 for SP3) |
| 8 | 1 | preamble code |
| 9 | 1 | SFD number |
| 10 | 1 | payload bit rate code |
| 11 | 1 | preamble length code (1 for 64) |
| 12 | 1 | constant `03`. The meaning is not stated |
| 13 | 4 | session ID, **BE** |

Slot duration: µs = floor(RSTU × 13 × 1000 / 15600), or RSTU × 5/6 rounded down. The low 16 bits are used.

Digest = CMAC(key = 16 zero bytes, message = parameter string).

### 4.2 Key derivation function

KDF(K, label, context) = CMAC(K, `00 00 00 01` || label || context || `00 00 00 80`)

The message always has 32 bytes: a BE counter with the value 1, an 8-byte ASCII label without a terminator, a 16-byte context, and the output length in bits (128) in BE. One CMAC block is the whole output.

### 4.3 Derivation tree

The root key for static STS is the 16 ASCII bytes `StaticTSStaticTS`, which are `53 74 61 74 69 63 54 53` twice.

Rotation context R(c) = digest bytes 4 to 15 (12 bytes) || c as 32 bits BE. For static STS c = 0 for the whole session, and the keys never rotate.

| Name here | Input key | Label (ASCII) | Context | Use |
|---|---|---|---|---|
| data protection key | root key | `DataPrtK` | digest | input for the rows below |
| STS-index seed | data protection key | `StsIndIn` | digest | start of the STS index |
| authentication IV | data protection key | `DerAuthI` | R(c) | low part of STS V; for other STS types also the high part |
| authentication key | data protection key | `DerAuthK` | R(c) | the AES key of the STS |
| payload key | data protection key | `DerPaylK` | R(c) | payload encryption |
| privacy key (not for static STS) | root key | `PrivacyK` | digest | header encryption, section 10.3 |

### 4.4 STS index

Initial index = (last 4 bytes of the STS-index seed, read as BE) AND 7FFFFFFF.

Running index of a slot:

index = initial index + block × (slots per block) + round × (slots per round) + slot

Block, round and slot count from 0. Block 0 is the first block of the session. The index therefore counts every slot of time, also unused ones and those in skipped blocks. Slots per block is the rounded-down quotient of 2.2. If the division is not exact, the time and index still restart together at each block.

This running index is sent in clear in each data frame with static STS. It is **not** what the STS or the encryption use in static mode, see next.

**Crypto index**: static STS uses only the slot number inside the round (0, 1, 2, ...). Provisioned and dynamic STS use the running index.

### 4.5 STS key and V of a slot

STS key = authentication key. It is the same for all slots.

STS V (16 bytes, most significant byte first):

| Offset | Bytes | Content |
|---|---|---|
| 0 | 8 | V-upper: the 8 configured bytes, in the configured order |
| 8 | 4 | crypto index, BE (static: slot number in the round) |
| 12 | 4 | bytes 12 to 15 of the authentication IV with the top bit of byte 12 cleared |

The last 4 bytes are the starting value of the generator's 32-bit counter, which the radio increments once for each 128 STS pulses. Set key and V again before **every** SP3 frame, for sending and for receiving [S]. Do not rely on where the counter stopped.

With static STS, slot n has the same STS in every round. This is how the mode works, and it does not protect against replay.

**Byte order towards the radio** [S]. Key and V are both 128-bit numbers written most significant byte first. The DW3000 registers are little-endian: the last byte of V (and of the key) goes to the lowest register address. In terms of a driver interface that takes the key as a 16-byte array in the usual AES order and V as a 128-bit integer, pass the authentication key unchanged and V read as a BE integer. The `dw3110` driver of this project has this interface; its code was checked for this statement. An all-zero key is no special case in the protocol (the studied driver selects a vendor-specific fixed code for it).

**Where V-upper comes from.** The studied implementation takes the 8 bytes as they are. Its interface notes only say that they are the static STS IV and the vendor ID together, and do not show an unambiguous byte order [S]. Everything known:

- Vendor ID has 2 bytes and the static STS IV 6 bytes [P: Android].
- An older Qorvo microcontroller example, quoted on a public forum, fills the 8 bytes from the end: byte 7 and 6 = vendor ID byte 0 and 1, bytes 5 to 0 = IV byte 0 to 5. In other words IV reversed, then vendor ID reversed [P]. It is not known if that library reverses all 8 bytes again before it uses them. If it does, the order on air is vendor ID bytes 0, 1 and then IV bytes 0 to 5.
- Android versions before 14 reverse the vendor ID (but not the IV) before they give it to the radio firmware [P].

- Tried with a board that runs the prebuilt CLI firmware of Qorvo's SDK (DW3_QM33_SDK 1.1.0), in both roles: its option `-VUPPER=01:02:03:04:05:06:07:08` matches V-upper `01 02 03 04 05 06 07 08`. The firmware shows this as static STS IV `01:02:03:04:05:06` and vendor ID `07:08`. That is candidate (d) below. It does not show if a host that sets the two parts one by one, such as a phone, gives their bytes in the same order.

So make V-upper an 8-byte parameter, and find the order of the parts with a real peer. Candidates to try: (a) vendor ID || IV, (b) IV reversed || vendor ID reversed, (c) vendor ID reversed || IV, (d) IV || vendor ID. A wrong V-upper has one clear symptom: the CM decrypts, since its key does not depend on V-upper, but no SP3 frame is accepted.

## 5. Payload protection [S][V]

| Item | Value |
|---|---|
| Algorithm | AES-CCM* with a 64-bit MIC (802.15.4 security level 6); equal to CCM with M = 8, L = 2 |
| Key | payload key |
| Nonce | 13 bytes, below |
| Associated data | every byte of the frame from the first frame control byte through the header termination IE. For the normal header: 28 bytes, with the security control byte at its final value `26` |
| Encrypted | everything after the header termination IE: the payload IEs with their 2-byte IE headers |
| MIC | 8 bytes: the normal CCM output tag (already masked with the counter-0 keystream block, as every CCM library returns it), directly after the ciphertext and before the FCS |
| Header | authenticated, not encrypted (static STS) |

Nonce:

| Offset | Bytes | Content |
|---|---|---|
| 0 | 6 | zero |
| 6 | 2 | short address of the **sender**, BE |
| 8 | 4 | crypto index of the slot, BE (static: slot number in the round) |
| 12 | 1 | `06` (the security level) |

The sender's address is not in the frame. The receiver takes it from the configuration (controller address on the controlee) or from the slot plan (controlee address on the controller).

Security note [I: follows from the nonce, and visible in 11.3]: with static STS the nonce of a slot repeats in every round under the same key. CCM keystream is therefore reused. An observer can compare payloads between rounds, and forgery protection is weakened. Interoperability requires it; treat static STS as not confidential.

## 6. MAC frame format

### 6.1 Common layout of a data frame [S][V]

| Offset | Bytes | Field | Value |
|---|---|---|---|
| 0 | 2 | frame control | `49 2b` (LE of 2B49) |
| 2 | 2 | destination short address, LE | peer; `ff ff` if the controller has more than one controlee |
| 4 | 1 | security control | `26` |
| 5 | 2 | header IE descriptor | `13 00` |
| 7 | 3 | vendor OUI | `ff 18 5a` (LE of 5A18FF) |
| 10 | 8 | padding | `08` × 8 |
| 18 | 4 | session ID, **LE** | |
| 22 | 4 | running STS index of this slot, **LE** | section 4.4 |
| 26 | 2 | header termination 1 | `00 3f` |
| 28 | 2 | payload IE descriptor | encrypted from here |
| 30 | 3 | vendor OUI | `ff 18 5a` |
| 33 | 1 | message type | `03`, `04` or `05` |
| 34 | n | message body | section 7 |
| 34+n | 8 | MIC | |
| 42+n | 2 | FCS | CRC-16 |

There is no sequence number, no PAN ID, no source address, no frame counter, no key identifier, and no payload termination IE.

**Frame control 2B49**

| Bits | Field | Value |
|---|---|---|
| 0–2 | frame type | 1, data |
| 3 | security enabled | 1 |
| 4 | frame pending | 0 |
| 5 | acknowledgement request | 0 |
| 6 | PAN ID compression | 1. With this address combination: no PAN ID |
| 7 | reserved | 0 |
| 8 | sequence number suppression | 1 |
| 9 | IE present | 1 |
| 10–11 | destination addressing | 2, short |
| 12–13 | frame version | 2 |
| 14–15 | source addressing | 0, none |

**Security control 26**: bits 0–2 = 6 (encryption and 64-bit MIC), bits 3–4 = 0 (no key identifier), bit 5 = 1 (frame counter suppressed), others 0.

**Header IE descriptor** (16 bits, LE): bits 0–6 length of the content, bits 7–14 element ID, bit 15 = 0. The vendor header IE has ID 0 and length 19, hence 0013. Termination 1 has ID 7E and length 0, hence 3F00.

**Payload IE descriptor** (16 bits, LE): bits 0–10 length of the content (OUI included, descriptor excluded), bits 11–14 group ID, bit 15 = 1. The vendor group is 2, hence 9000 + length.

**FCS** [I: made by the radio; standard 802.15.4]: CRC-16 with the polynomial x^16 + x^12 + x^5 + 1, initial value 0, bits processed least significant first, no final inversion, sent low byte first. It covers every byte before it. In reflected form the polynomial is 8408.

Total length on air = 40 + (content length of the payload IE), FCS included, where 40 already includes the IE descriptor. The limit is 127 bytes.

### 6.2 Addresses

Only 16-bit addresses are used [S]. An address on air is LE in the destination field and in message bodies, and BE in the nonce. Broadcast FFFF as a configured own address means "not set" [S].

### 6.3 Ranging frames

With SP3 no bits are sent, so there is nothing to parse. The slot number and the STS identify the frame [S].

With the SP1 layout (not in scope 1) each ranging frame also has a data part with the header of 6.1, encrypted the same way. It is either without a payload IE or with one vendor-group payload IE that has a user-chosen OUI and up to 84 data bytes [S].

## 7. Message bodies

All multi-byte integers in this section are LE. Offsets count from the start of the payload IE **content**, so offset 0 to 2 is the OUI and offset 3 the message type byte. When reading, only bits 0–3 of the type byte are compared; the upper four are ignored. Send them as 0 [S].

### 7.1 Control message (type 3) [S][V]

| Offset | Bytes | Field |
|---|---|---|
| 4 | 1 | N, number of entries |
| 5 | 1 | reserved: send 0, ignore on receipt |
| 6 | 1 | block stride (0 to 255) |
| 7 | 4 × N | entries |

Content length 7 + 4N. The CM itself has no entry, so N = 5 for the DS plan and 4 for the SS plan of section 1.

An entry is 32 bits, LE:

| Bits | Field | Meaning |
|---|---|---|
| 0 | role | 1: the controller (initiator) sends in this slot. 0: a controlee (responder) sends |
| 1–8 | slot number | in this round |
| 9–24 | short address | of the device that sends in this slot |
| 25–28 | message type | table in section 0 |
| 29 | stop | 1: the device with this address must stop ranging. Role, slot and type are then 0 |
| 30–31 | reserved | send 0, ignore on receipt |

Entries are in order of slot number. Stop entries come after all slot entries.

Reading rules [S]:

1. The content must hold at least 7 + 4N bytes. Longer is accepted.
2. A stop entry applies if its address is mine. Other stop entries are skipped. The remaining rules do not apply to stop entries.
3. The slot number must be higher than that of the previous slot entry (the first must be above 0) and lower than the configured slots per round. This is checked for entries of other devices too.
4. An entry with role 1 and my own address is an error.
5. Entries with type 7 or higher, and role-0 entries with another address, are not for me: skip them. The slot stays reserved.
6. The types of the entries relevant to me must be strictly increasing (0, 1, 2, 4, 5), each at most once.
7. An error in any entry makes the whole message invalid.

The controlee does not assume the slot plan of section 1. It uses the entries.

**Unusual control messages.** The left column is what the studied controlee does. Its own controller sends none of these except where stated, so the right column is free of interoperability risk with this peer [I].

| Case | Studied controlee [S] | Recommended [R] |
|---|---|---|
| Entry of type 3 for me | not filtered; the slot would be used for another CM | reject the CM |
| Entry of type 6 for me | not filtered. Role 1: listens for a data frame in that slot and ignores its content. Role 0: would send a data frame without a payload IE | do not use the slot, neither send nor listen; keep the rest of the CM. Never send such an entry |
| Role and type disagree (type 0, 2, 3 or 4 with role 0; type 1 or 5 with role 1) | not checked. The role decides who sends, the type decides the kind of frame. It would thus send an RIM itself | reject the CM if the entry is relevant to me |
| Role 1 with an address that is neither mine nor the configured controller's | accepted; the address has no effect. The nonce uses the configured controller address | same, or reject. No evidence that a peer needs either |
| N = 0, or no entry for me | valid. Takes over timing and stride, does nothing else in this round. The round counts as successful and as a measurement (8.6) | same, but do not count it as a measurement |
| Some of RIM, RRM, RFM (DS only) and MRM missing for me | not checked. Runs the slots that are listed and may compute a distance from times that were never taken: a defect | take over timing and stride, send nothing, report no distance in this round |
| No RRRM entry for me | valid: the result report is off | same |
| Stop entries before or between slot entries | order does not matter | same |
| Stop entry and slot entries both for me | stop wins: no further slot of this round is used | same |
| Stop entry for me, but an error in any slot entry | the whole CM is invalid, the stop included | same |
| More than six relevant slot entries (possible only with types 3 or 6) | the CM is invalid | same |

"Relevant to me" means: role 1 with any address but mine, or role 0 with my address, and a type from 0 to 6. In rule 6 the type order also covers 3 and 6; an exception is that the studied implementation allows type 6 twice, once with role 1 and then once with role 0 [S].

A CM that is invalid because of its entries has still passed the MIC check. The studied controlee does not use its plan, but it does keep the stride of such a message if the entry count fits the length [S]. Take over neither plan nor stride from an invalid CM [R].

**Stride in a stop CM**: the normally configured stride, as in every other CM [S]. It has a meaning only for controlees that are not stopped by it. A stopped controlee ignores it.

### 7.2 Measurement report for DS-TWR (type 4) [S]

| Offset | Bytes | Field |
|---|---|---|
| 4 | 1 | control: bit 0 = hopping on, bit 1 = round index present, bits 2–7 = number K of reply entries |
| 5 | 0 or 2 | next round index, if control bit 1 is set |
| next | 4 | round-trip time of the initiator for the **first** responder: receive time of RRM − send time of RIM |
| next | 6 × K | per responder: short address (2), reply time of the initiator (4): send time of RFM − receive time of that RRM |

Times are unsigned RCTU. Content length = 9 + 2 (if index present) + 6K. The studied controller always includes the round index: 0 without hopping. With one controlee K = 1, control = `06`, length 17.

The round index is that of the next block to be used: current block + stride + 1.

If K > 1 the round trip of responder k is found from the first one: Round_k = Round_1 + Reply_1 − Reply_k.

- **My address twice**: the first entry with my address counts, later ones are ignored [S]. The studied controller never sends duplicates [S].
- **K = 0 or no entry for me**: the MRM is invalid [S].
- The **first reply entry** must be that of the responder to which the round-trip field belongs. Otherwise the formula for the others is wrong [I].
- **Range of the derived value**: the studied controlee calculates Round_k modulo 2^32 and does not check it, so a true value that is negative or too large gives a meaningless distance [S]. Calculate it with more than 32 bits and treat the MRM as invalid if the result is below 0 or above 2^32 − 1 [R].

### 7.3 Measurement report for SS-TWR (type 4) [S]

| Offset | Bytes | Field |
|---|---|---|
| 4 | 1 | control: as for DS-TWR |
| 5 | 1 | second control: bit 0 = a 4-byte reply time of the initiator is present (non-deferred mode). Send 0. Others reserved |
| 6 | 0 or 2 | next round index, if present |
| next | 0 or 4 | initiator reply time if that bit is set |
| next | 6 × K | per responder: short address (2), **round-trip** time (4): receive time of that RRM − send time of RIM |

Content length = 6 + 2 (if present) + 4 (if present) + 6K. The studied controlee rejects the message if bit 0 of the second control byte is set.

Whether a type 4 message has the DS or the SS form cannot be seen in it. The session parameter decides.

### 7.4 Result report (type 5) [S]

| Offset | Bytes | Field |
|---|---|---|
| 4 | 1 | control: bit 0 ToF present, bit 1 azimuth present, bit 2 elevation present, bit 3 figures of merit present, bit 4 negative-ToF magnitude present, others 0 |
| then | 4 | time of flight, unsigned RCTU, one way. 0 if the result is negative |
| then | 2 | azimuth, signed: angle in rad × 32767 / π |
| then | 1 | figure of merit of the azimuth, 0 to 255, if bits 1 and 3 |
| then | 2 | elevation, signed: angle in rad × 65534 / π (full scale is ±π/2) |
| then | 1 | figure of merit of the elevation, if bits 2 and 3 |
| then | 4 | magnitude of a negative time of flight, unsigned RCTU, if bit 4 |

A field is absent if its bit is 0. Normal scope 1 message: control `01` and the ToF; content length 9. A control byte of 0 without fields is valid.

**Order problem**: the table is what the studied implementation *sends*. Its own *reader* expects the figures of merit after all other fields. The two agree when no figure of merit is present, or when there is only one angle and no negative magnitude [S]. So do not send figures of merit with this peer. Read them in the order of the table [I: which one FiRa specifies was not checked].

Bit 4 with its field may be a vendor extension [I: it uses a bit that other stacks may treat as reserved]. For a negative result, sending bit 0 with ToF = 0 and no bit 4 is the safe form.

The studied sender sets bit 4 only together with bit 0 and a ToF field of 0 [S]. Other combinations on receipt:

| Case | Studied reader [S] | Recommended [R] |
|---|---|---|
| Bit 4 set, bit 0 clear | reads the 4 bytes, reports no ToF | same |
| Bit 4 set, bit 0 set, ToF not 0 | the negative value replaces the ToF | treat the ToF as absent, since the two contradict each other |

## 8. Timing

### 8.1 Grid [S]

- Block b starts at T0 + b × block duration. T0 is chosen by the controller.
- Round r of the block starts at block start + r × slots per round × slot duration.
- Slot s starts at round start + s × slot duration.
- The controller starts to send the CM (first preamble symbol) exactly at the start of slot 0.
- **Every other frame**, from both sides, is sent 2 µs after the start of its slot. (The studied implementation has 31 ticks = 1.987 µs.) The stated target is an arrival between 0 and 10 µs after the slot start.

Only the RMARKER send time that was really used may go into the ranging calculation. With a scheduled send it is slot start + 2 µs offset + 73.27 µs + antenna delay, all known in advance [S].

### 8.2 Controlee's clock in a round [S]

Let C be the frame start of the received CM on the controlee's clock: RMARKER time of the CM − 73.27 µs. All slots of this round are at C + s × slot duration, for sending and for receiving. The controlee does not correct for the clock difference or the flight time inside a round.

### 8.3 Receive windows [S] [choice]

- In a slot with an expected frame (not the CM), the receiver opens about 16.4 µs before the slot start (that is the start-up time of the radio) and gives up if there is no preamble until roughly 98 µs after the slot start [I: calculated from the DW3000 settings: 14 units of 8 preamble symbols].
- Synchronised controlee, CM: open at expected time − M and close at expected time + M, plus the same start-up and detection times. M = (stride + 1) × block duration × 100 ppm. With 200 ms and stride 0: 20 µs.
- In the CM window the first reception ends the wait, also if the frame is bad or foreign. The round then has failed. Better: start the receiver again until the window closes [R].

**Wider windows** [R]. Window widths are not visible on air, so each receiver may choose its own [I].

- **CM window**: M = 100 ppm × time since the last valid CM is fine. For the first turn after a CM this is the M of the studied implementation. It covers two clocks of ±20 ppm (40 ppm together) with a factor of 2.5, at any stride and after any number of missed CMs.
- **Slots inside the round**: the studied implementation does not widen these [S]. The need is small: 40 ppm over 58 ms (slot 29 of 2 ms) is 2.3 µs, about the 2 µs by which frames are sent late, and the loss of a few preamble symbols does no harm [I]. Widening by 100 ppm of the time since the CM is allowed (5.8 µs in slot 29), if the radio has finished the previous slot by then and the later closing still leaves the time of 8.7.
- **Never shift send times.** Widening is for receiving only. A controlee sends at C + s × slot duration + 2 µs.
- A wide CM window can start before the previous work of the radio ends, or be longer than a slot. The first is harmless if it is cut there. In the second case frames of other sessions may fall into it, so do not stop at the first bad frame. Take the slot times from the CM that arrived, not from the expected time.

**When a slot has failed** [S unless marked]. The same on both sides. Reception has failed at the first of these events:

| Event | Time |
|---|---|
| No preamble found | about 98 µs after the slot start [I: calculated as above] |
| Preamble found, but no SFD | 65 preamble symbols, about 66 µs, after the preamble was found |
| PHR, decoding or FCS error, address filter | when the radio reports it, at the latest at the end of the frame |
| STS quality too low, or no valid timestamp | at the end of the SP3 frame |
| Header, index, MIC or content wrong | when the frame has been processed |

There is no separate limit for the whole frame. A frame that has started therefore ends the slot by itself. The end of the slot is not an event: nothing waits for it. A new implementation may add a limit, at the latest when the preparation of the next slot must begin [R].

**When the radio is free again.** On air nothing more is due after the last own or expected frame of the round, or after a failure that ends the round (10.2), until the next used block [I]. What the studied implementation reserves is a local matter [S][choice]:

- Controller: the whole planned round, to the end of the last planned slot, even if the round ended early by a failure.
- Controlee, valid CM: to the end of the last slot that is relevant to it.
- Controlee, no CM received: to the end of the round.
- Controlee, invalid CM: about one slot more.
- If the time of a scheduled send or receive has already passed, the rest of the round is dropped, as after a failure.

A new implementation can release the radio immediately after the failure, if it is ready again for the next used block [R].

### 8.4 Finding the next block [S]

Both sides: next used block = current block + stride + 1. Its block start is this block's start + (stride + 1) × block duration.

- The controller sends its stride in each CM. It may change it from round to round. Without hopping, the round is 0.
- The controlee uses the stride of the last valid CM. It computes the block start from the CM: C − (round × slots per round + slot) × slot duration, with round and slot from the STS index (8.5). So it resynchronises in every round, and clock drift does not add up.
- If the controller misses a turn (radio busy), it does not shift the grid. It skips whole blocks, in multiples of stride + 1, and the block number moves on accordingly.
- After a failed round the controlee advances by its own clock from the last known block start.

Block numbers are 32 bits. No wrap-around handling was seen for them. The index wraps much earlier, see 8.5.

### 8.5 First access and resynchronisation of the controlee [S]

An unsynchronised controlee has no block number. It listens for data frames until a CM arrives (see "Listening" below for how long). From a CM of its session it takes the running index X and computes, with D = X − initial index:

- block = floor(D / slots per block)
- remainder q = D mod slots per block
- round = floor(q / slots per round), slot = q mod slots per round

The slot must be 0 for a CM, and the round must be below rounds per block. The studied controlee checks neither [S]. A block may have slots left over after its last whole round: with 100 slots per block and 30 per round these are slots 90 to 99. A CM with an index in that range gives round 3, slot 0, and the studied controlee accepts it and counts the block start back from it [S]. No conforming controller sends a CM there, since it only uses rounds 0 to 2 [S]. Reject both cases [R].

**Wrap of the index.** The sender's index passes from 2^32 − 1 to 0 without any special action [S]. The initial index is below 2^31, so this happens at the earliest after 2^31 slots: 49.7 days with 2 ms slots. What an index below the initial one means:

- The studied controlee takes it as unusable and gets no defined block, round and slot from it. After the wrap it can no longer find the session from a CM [S]; this is a defect.
- Calculate D modulo 2^32 instead [R]. This gives the right block for the first 2^32 slots of the session (99.4 days with 2 ms). Every X is then usable, and a wrong one shows by slot ≠ 0, a round out of range, or the MIC.
- After 2^32 slots the block number is ambiguous, and block, round and slot come out wrong unless 2^32 is a multiple of slots per block. End the session before that. With the studied implementation as controlee, end it before the first wrap, that is within 2^32 − initial index slots [R].

After that it is synchronised and joins the **same** round at once, if the remaining listening time is enough [choice]. The controlee can thus join at any time in the session, and the initiation time does not need to match.

**Loss.** At the end of each round the controlee computes n = current block − block of the last received CM. It stays synchronised while n × block duration × 30 ppm ≤ M [choice]. Both sides of this grow with the stride, so the result is the same for every stride: still synchronised after 3 turns without a CM, listening after the 4th. During missed rounds M does not grow.

**Constant or growing M.** With the constant M, turn k after the last CM is caught only if the two clocks differ by less than about 100 / k ppm: 100, 50, 33 and 25 ppm for the four turns [I: arithmetic]. Clocks of ±20 ppm can differ by 40 ppm, so turns 3 and 4 may be lost although the controller sends. At short intervals the fixed detection time of 8.3 (98 µs) hides this; at long ones it does not:

| Interval 51.2 s (stride 255, 200 ms), 40 ppm | Turn 1 | Turn 2 | Turn 3 | Turn 4 |
|---|---|---|---|---|
| Offset | 2.0 ms | 4.1 ms | 6.1 ms | 8.2 ms |
| Constant M | 5.1 ms | 5.1 ms | 5.1 ms | 5.1 ms |
| M growing with the time since the CM | 5.1 ms | 10.2 ms | 15.4 ms | 20.5 ms |

Let M grow with each missed CM, as in 8.3 [R]. It is compatible: the controller sees no difference, and the controlee answers at times taken from the CM that it received [I]. With a growing M the 30 ppm rule has no meaning any more. Replace it with a plain count of missed turns: 4, as the rule gives, is a good value [R].

**Listening** [S][choice]. One attempt of the studied controlee reserves one block + one slot and has the receiver on for one block of it. The next attempt starts at the end of the last one, or at the start of the next used block by its own count, whichever is later. This has three effects:

- With stride 0 it listens almost without a break. The gap of one slot moves by one slot each time, so a CM is missed at most once because of it.
- With stride s it listens in only one block of s + 1, beginning at its own estimate of the block start and without a margin before it. If its clock is slow against the controller's, the CM comes before that and is missed each time: a defect [I: follows from the times]. Before the first CM the stride is the one configured on the controlee itself, normally 0.
- The first reception ends an attempt, also a bad or foreign frame. The next attempt may start only with the next block.

**Recommended length of an attempt** [R]. Nothing on air depends on it, so an attempt may last until the end of the next used block, or longer. The conditions are:

- The receiver stays on without a gap and goes on after bad or foreign frames.
- The total time without a gap is at least (stride + 1) × block duration + one slot, with the controller's stride. Only then is a CM certain to fall into it. If the stride is unknown, or the controller may have restarted, listen until a CM arrives, and do not trust the own estimate of which blocks are used.
- Do not listen only in the expected used blocks. This finds the old grid again, but not a restarted controller.
- Leave room at the end: if the CM comes too late in an attempt to finish the round, extend the attempt, or take over the timing and range from the next used block.
- For the limit of failed rounds, count elapsed turns and not attempts (8.6).

A long attempt costs energy: with stride 255 and 200 ms the receiver can be on for 51 s. A 40-bit RCTU counter wraps after 17.2 s, so intervals of this length need a longer time base than the timestamps of the radio [I: arithmetic].

Its own block number keeps running during loss. A received CM always replaces it [S]; for the CM window see the recommendation below.

**A CM where another message was expected.** The controlee looks for a CM only in the CM slot and during continuous listening. There it accepts any index of its session, also one that is lower than the last [S]. Elsewhere in the round [S]:

- In an SP3 slot, a CM cannot be received as an SP3 frame. The slot fails.
- In the MRM slot, the index does not match and the frame is rejected, even if its MIC would be right. The round ends.

In both cases the CM is **not** used to synchronise, and the controlee waits for its next used block. So a controller that restarted with a new T0 is found again only when a CM happens to fall into the CM window, or after the loss described above, by continuous listening.

Recommended in these slots: do the same [R].

**A CM in the CM window with an unexpected block number.** The studied controlee accepts it and takes over its block number and timing [S]. While the controller keeps running this never happens: the index follows from the time, also after skipped turns or a changed stride, so a CM that fits the controlee's timing also has the block number that the controlee expects [I]. Another number means one of two things, which a single CM with static STS cannot tell apart [I]:

- A **replay**. A recorded CM passes the MIC check in every round. If the controlee accepts it, its timing and block number are moved and it loses the true controller.
- A **restarted controller**, which counts from block 0 again.

Recommended [R]: a synchronised controlee accepts a CM only if block = expected block, round = expected round (0 without hopping) and slot = 0. Otherwise it does not answer, keeps its timing, goes on listening until the window closes, and counts the turn as missed if no right CM comes. This is compatible: a running controller always fulfils the condition, and a restarted one sees only missing answers for a while [I]. The unexpected CM must not reset the count of missed turns. A restarted controller is then found after the 4th missed turn by listening, where any block number is accepted.

This can take long with a long stride: 4 turns of 51.2 s. If that matters, remember the unexpected CM as a candidate, and change to it when a second CM comes that fits it: right MIC, a block number higher by a multiple of its stride + 1, at the time that belongs to it, while no CM of the old grid has come since. An alternative is to restart the controlee's session together with the controller's.

Limits of this protection [I]:

- While listening, a replay is accepted as easily as a restart. Refusing block numbers below the last one would stop old recordings but also a restarted controller. Leave this choice to the application.
- With static STS the root key is a public constant, and the session ID is sent in clear. Whoever knows or guesses the other session parameters can make valid CMs. The check above helps against mistakes and simple replays, not against such an attacker. Provisioned STS is better, since the crypto index of a CM is then its running index.

### 8.6 End of the session [S]

- **In-band stop**: the controller ends ranging with a last CM that has only a stop entry for the controlee and no slot entries (N = 1). It is sent once. The round has nothing else. The controlee stops after it and does not answer. A stop CM is not repeated, so a controlee that misses it needs its own limit on failed rounds.
- In-band stop is used when the controller is told to stop, and when it reaches its limit of measurements. It is **not** used when it reaches its limit of failed rounds, see the table.
- In one-to-many the controller may stop some controlees with stop entries behind the normal slot entries.
- A controlee that wants to stop just stops answering.

**Which limit is announced**

| Limit reached at the end of a round | Controller | Controlee |
|---|---|---|
| Consecutive failed rounds | ends at once, **no** stop CM. The peer learns nothing | ends at once, silent |
| Number of measurements | sends a stop CM to all controlees in its next used block, then ends. So with limit n there are n rounds and then the stop CM | ends at once, silent |

If the radio is busy in the turn of the stop CM, the session may end without a stop CM [S]. A new controller may also send a stop CM after its limit of failed rounds: a controlee treats it like any other [R].

**What counts as a failed round** [S][choice]

- For the controlee: any failure listed in 10.2. For the controller: a failure with *any* of its controlees. One round without a failure sets the count to 0. A missing ToF is not a failure.
- **Listening**: an attempt without a CM counts as one failed round. This is the same before the first CM ever and after a loss. With limit n, a controlee that never hears its controller therefore ends after n attempts, about n × (block + slot). With a non-zero initiation time it seems to be one more [I].
- **Own radio busy**: a turn that was missed because the radio was used for something else counts as a failed round, on both sides. Several missed turns count one each. The loss rule of 8.5 includes them too, since it goes by block numbers.
- The limit is tested only at the end of a round or when missed turns are recorded. Default 0: never.

Recommended [R], all local and invisible to the peer except as an early end:

- Count one failure per *turn*, that is per (stride + 1) × block duration without a CM, and not per attempt, when attempts have another length.
- Before the first CM: either count the same way, or have a separate time limit for the first contact. The second is clearer, because the controlee may be started long before the controller.
- Busy turns: count them. The peer sees them as failures anyway, and its limit goes on. If a device is often busy, set a higher limit.

**What counts as a measurement** [S][choice]. Every round that was run, whatever its result: failed ones, rounds without a ToF in the RRRM and rounds without a result report. On the controlee also each listening attempt without a CM. Only turns missed because of a busy radio do not count. The number is thus one of rounds and not of distances.

Recommended [R]: the controller counts the rounds in which it sent a CM, as above. The controlee does not count listening, and best has no such limit: it ends with the stop CM. If a limit for successful distances is wanted, make it a separate one under its own name. The peer cannot tell the difference.

### 8.7 What a slot must be long enough for

The studied implementation checks no minimum; it relies on 2 ms [S]. The rest of this section is derived [I], from the frame format and the schedule above.

Time on air, default profile, in chips: 36576 for preamble and SFD; for a data frame + 21 × 512 for the PHR (850 kbit/s) + 64 × (8L + 48 × ceil(8L / 330)) for L bytes with FCS; for an SP3 frame + 64 × 512 for the STS + about 1024 for its gaps.

| Frame | Time |
|---|---|
| RRRM with ToF, 49 bytes | about 157 µs |
| DS MRM, one controlee, 57 bytes | about 166 µs |
| CM, five entries, 67 bytes | about 176 µs |
| longest data frame, 127 bytes | about 250 µs |
| SP3, STS length 64 | about 141 µs |

Each slot must hold: the send offset (2 µs; 0 for the CM), the frame, reading it out and processing it, preparing the next frame, and starting the radio for the next slot. For a receiver the start is about 16.4 µs before the slot start. A sender must be ready before its preamble begins, 2 µs after the slot start, plus the start-up time of its transmitter.

The critical gaps, for one controlee with DS-TWR:

| Gap | Side | Work between the frames |
|---|---|---|
| slot 0 to 1 | controlee | read the CM, check the MIC, read the plan, switch to SP3, set key and V, start the receiver |
| slot 1 to 2, 2 to 3 | both | read the timestamp and STS quality, change V, turn between sending and receiving |
| slot 3 to 4 | controller | switch to SP0, build and encrypt the MRM. It needs the RRM receive time and the RFM send time; the latter is known in advance (8.1) |
| slot 4 to 5 | controlee | decrypt the MRM, calculate the ToF, build and encrypt the RRRM |

Minimum slot = the largest sum of offset, frame and work over these gaps, with a margin for the clock difference (under 1 µs in a 60 ms round at 10 ppm) and for interrupt delays. The work times depend on the processor and the SPI bus, and **both** peers must manage them, so measure them and do not go below what the peer supports. Start with 2 ms.

## 9. Ranging

### 9.1 Timestamps [S]

Six timestamps, all at the RMARKER at the antenna (antenna delays removed), in RCTU of the own free-running clock. The epoch does not matter: only differences on the same clock are used. The studied radio has a 40-bit counter: subtract modulo 2^40.

| Time | Side | Event |
|---|---|---|
| a1 | initiator | sends RIM |
| b1 | responder | receives RIM |
| b2 | responder | sends RRM |
| a2 | initiator | receives RRM |
| a3 | initiator | sends RFM |
| b3 | responder | receives RFM |

### 9.2 DS-TWR [S][V only by own calculation]

- Ra = a2 − a1 (first field of the MRM), Da = a3 − a2 (reply entry of the MRM)
- Db = b2 − b1, Rb = b3 − b2 (both known only to the responder)

ToF = (Ra × Rb − Da × Db) / (Ra + Rb + Da + Db)

Number range: each interval has up to 32 bits, so a product can reach (2^32 − 1)^2, which fits in 64 bits only *unsigned*. Form both products as unsigned 64-bit numbers, take the absolute difference, divide it by the sum of the four intervals (up to 34 bits, so also in 64 bits), and give the result a minus sign if Da × Db is the larger product [I: arithmetic]. The studied implementation uses signed 64-bit products [S], which overflow when both factors are above about 47.5 ms; for shorter intervals the results are the same.

The result is a signed RCTU value, rounded toward zero [S]. This form tolerates different clock rates and reply times.

### 9.3 SS-TWR [S]

The responder measures the relative clock offset e while it receives. Let e = 1 − (responder clock rate / initiator clock rate), positive if the initiator's clock is faster.

ToF = (Ra − Db / (1 − e)) / 2

The studied implementation takes e from the radio as a signed fraction with 26 fractional bits. Check the sign of the offset that your radio driver reports. Without the correction the error is about Db × e / 2: with 2 ms and 1 ppm, 1 ns or 30 cm.

### 9.4 Distance

distance = ToF [RCTU] × c / 63 897 600 000 Hz. The studied implementation uses the speed of light in air, 299 702 547 m/s, so 1 RCTU is 4.690 mm [S]. This is local and not visible on air, since the messages contain times and not distances.

The controller gets the result only from the RRRM. If the report phase is off, or the ToF field is absent, it has no distance.

## 10. Receiver behaviour and what else a peer may send

### 10.1 Checks on a data frame [S]

In this order:

1. FCS and radio errors. Then the address filter of the radio: the destination must be my short address or broadcast.
2. Frame control must be **exactly** 2B49, and the security control byte exactly 26. The rest must hold at least the MIC.
3. Header IEs up to a termination IE. Skip vendor header IEs with another OUI and header IEs with another ID. Exactly one FiRa vendor header IE is required; a second one, or a length that is not 19, is an error. Do not check the 8 padding bytes (the studied implementation does not). **Termination**: send and require `00 3f` (ID 7E, length 0) [R]. The studied reader looks only at the ID. It also accepts ID 7F and goes on with payload IEs after it, although in 802.15.4 that ID says that none follow. It does not skip the content of a termination IE with a length other than 0, so such a frame fails later. A frame without termination has no usable payload.
4. Session ID equals mine. (An unsynchronised device with several sessions may use it to choose one.)
5. All frames except the CM: the running index must be exactly the one expected for this slot. For the CM it is taken over instead (8.5). A CM received in the slot of another message fails here (8.5).
6. Decrypt and check the MIC with the sender's address and the slot number.
7. Payload IEs: skip IEs with another group or another OUI. Exactly one FiRa vendor payload IE is required, with the message type expected in this slot, and long enough for its flags and counts. Extra bytes at its end are ignored. A payload termination IE (group 15) ends the list and is allowed.

A nested (MLME, group 1) payload IE is not handled well by the studied implementation. Do not send one. As a receiver, skip it by its length.

**Weakness, do not copy**: the studied controlee takes over the block timing from the CM header (step 5) before the MIC check, so anyone can shift its timing with a forged frame. Check the MIC first. The crypto index of the CM is always 0 with static STS, so this is possible.

### 10.2 Checks on an SP3 frame, and what a failure does

- STS quality: the frame is rejected if the correlation is below 60 % of the maximum (a score of 153 on a scale of 1 to 255; for a DW3000 with 64 units about 39 of 64 accumulated units) [S] [choice].
- A valid timestamp of the RMARKER must exist [S].

| Event | Controlee | Controller (one controlee) |
|---|---|---|
| CM missing or invalid | does nothing more in this block | – |
| SP3 frame missing or bad | ends the round and sends nothing more in it | same: no RFM, no MRM |
| MRM missing or invalid, or another message in its slot | ends the round, sends no RRRM | – |
| RRRM missing or invalid | – | round has failed; no distance |
| Any failure | goes on with the next used block | same |

There are no acknowledgements and no retransmissions in a round [S].

A controller with several controlees goes on as long as one of them has answered. The MRM then has only entries for those that did. A controlee that finds no entry with its address treats the MRM as invalid [S].

### 10.3 Other modes, overview

**One-to-many** [S]. The destination of the controller's frames is FFFF. There is one RRM slot per controlee after the RIM, then one RFM, one MRM and one RRRM slot per controlee, in the same order. The multi-node value 1 is in the digest. The nonce still has the sender's own address. Limit from the frame size: at most 20 entries in a CM. The studied implementation has at most 8 controlees.

**Hopping** [S; computed values in 11.4]. The MRM control bit 0 tells that hopping is on, and the round index in it tells the round for the next used block. If that MRM was lost, or for later blocks, both sides can calculate it. For block b ≥ 1:

- H = AES-128-ECB with the key 12 zero bytes || session ID (BE), of the block 12 zero bytes || b (BE, 32 bits)
- round = floor((last 2 bytes of H as BE) × rounds per block / 65536)

For block 0 the round is 0. A controlee that has not received an MRM with hopping on assumes round 0. For scope 1: send bit 0 = 0 and round index 0. A receiver without hopping support should find the round from the next CM's index, by continuous listening.

**Provisioned and dynamic STS** [S][V]. The session key replaces the constant root key (16 bytes). Three things change:

1. The crypto index is the running index, in V, in the nonce and in R(c). At the start c = initial index.
2. The first 8 bytes of V are bytes 0 to 7 of the authentication IV; V-upper is not used.
3. The 16 bytes at offsets 10 to 25 of the frame (padding, session ID, index) are encrypted as one AES-ECB block with the privacy key. The associated data has this encrypted form. The receiver decrypts them to find session and index.

With key rotation on, the three derived elements are calculated again each 2^n blocks, with c = running index of slot 0 round 0 of the last block number that is a multiple of 2^n. The studied implementation seems to keep the *first* payload key after a rotation and to change only the STS elements [S]; this is likely a defect. In dynamic mode the session key comes from a secure element, and its origin is outside this protocol. The modes with one key per controlee are not implemented beyond their names.

### 10.4 Limits and special values

- Largest data frame: 127 bytes with FCS. CM with 5 entries: 67. DS MRM with 1 entry: 57. RRRM with ToF: 49. Stop CM: 51.
- Address FFFF: broadcast; do not give it to a device.
- Slot number in a CM entry: 1 to 255, and below slots per round.
- Initial index is below 2^31. The running index can pass 2^31 and wrap to 0 (8.5).
- Time fields in the MRM are 32 bits: 67.2 ms at most.
- Slot duration: 2.2 for the maximum, 8.7 for the minimum.

## 11. Test vectors

### 11.1 Static STS, from the studied implementation [V: all lines reproduced]

They are described there as vectors of the FiRa MAC technical requirements 1.3.0.

Inputs: session ID 01234567, DS-TWR deferred, static STS, unicast, channel 9, slot 2000 µs, FCS 0, SP3, code 10, SFD 2, rate 0, preamble code 1, V-upper `00 01 02 03 04 05 06 07`. Controller AAA1, controlee AAA2. Crypto index 0.

```text
parameter string     = 02 00 00 09 07 d0 00 03 0a 02 00 01 03 01 23 45 67
digest               = a0 43 90 cf 8a 33 f6 eb 7e 2f c3 78 87 b6 b2 a3
data protection key  = f3 21 6c 87 d0 c6 93 2e 39 57 b4 81 fa b8 b2 09
authentication IV    = 8b 54 37 6e 7c d7 a5 d6 6b d1 20 00 97 27 41 19
authentication key   = dd 98 97 f2 b8 5c 9d c8 a7 de c0 1c ca 5b 61 db
payload key          = a5 5f ab 83 b6 20 f9 f6 a4 7c db 72 91 7c 73 8a
initial index        = 0b 9b be 78
STS V, index 0       = 00 01 02 03 04 05 06 07 00 00 00 00 17 27 41 19
```

STS key = authentication key. Control message in slot 0 of block 0, from the controller to the controlee, FCS not included:

```text
header (28)          = 49 2b a2 aa 26 13 00 ff 18 5a 08 08 08 08 08 08 08 08 67 45 23 01 78 be 9b 0b 00 3f
plain payload        = 1b 90 ff 18 5a 03 05 00 00 03 42 55 01 04 44 55 03 07 42 55 05 09 42 55 09 0a 44 55 0b
nonce (computed)     = 00 00 00 00 00 00 aa a1 00 00 00 00 06
encrypted payload    = cb a4 fd 37 d1 99 44 88 7c 2b ec 2e 1a 99 8e 80 61 7c 44 b5 e8 e3 f3 35 3a b9 f2 29 1b
MIC                  = 80 4b ba e1 a9 2a 20 28
```

The entries decode as follows:

| Entry bytes | Value | Role | Slot | Address | Type |
|---|---|---|---|---|---|
| `03 42 55 01` | 01554203 | 1 | 1 | AAA1 | 0 RIM |
| `04 44 55 03` | 03554404 | 0 | 2 | AAA2 | 1 RRM |
| `07 42 55 05` | 05554207 | 1 | 3 | AAA1 | 2 RFM |
| `09 42 55 09` | 09554209 | 1 | 4 | AAA1 | 4 MRM |
| `0a 44 55 0b` | 0B55440A | 0 | 5 | AAA2 | 5 RRRM |

### 11.2 Provisioned STS, from the studied implementation [V]

Same parameters, except that byte 1 of the parameter string is 01.

```text
session key          = 44 79 6e 61 6d 69 63 53 54 53 4e 6f 52 6f 74 30
parameter string     = 02 01 00 09 07 d0 00 03 0a 02 00 01 03 01 23 45 67
digest               = 08 93 66 ba fb 3b 24 bf d2 93 33 77 61 b8 8f c3
privacy key          = 3a 4b ab 18 74 4a ee 93 86 50 f1 a0 3f 58 5a 49
data protection key  = 67 f7 02 7e a6 2d 84 a5 e1 a8 d7 b8 b8 ac ae af
initial index        = 04 1f 3b a0
authentication IV    = fa 32 6f ed 87 d2 ef 7e b6 80 b2 d6 d1 19 a9 b8
authentication key   = 91 a2 de 58 ff 3b 5e 85 15 33 58 d6 15 64 64 ff
payload key          = 97 e4 ab 69 61 77 bb 39 92 77 b8 35 9f a5 5d 19
STS V, initial index = fa 32 6f ed 87 d2 ef 7e 04 1f 3b a0 51 19 a9 b8
header (28)          = 49 2b a2 aa 26 13 00 ff 18 5a 84 6c a4 3c 52 fb b0 2b 56 a9 87 9d b0 4e 4e 03 00 3f
encrypted payload    = 82 76 e0 44 f3 78 ab be d2 39 86 7e d2 fe 5c 9d cd 13 1d 1f 63 38 f1 f7 9d b1 84 71 72
MIC                  = 7a 10 fc 80 04 7e db 0f
```

The plain payload is that of 11.1. Decrypted header block: `08` × 8 `67 45 23 01 a0 3b 1f 04`.

### 11.3 Complete round, **computed, not from the source**

Made with an independent script from this description. It has the same evidence as its parts: sections 4 and 5 are proven by 11.1; the layouts of the MRM and RRRM are seen but have no vector of their own.

Inputs: DS-TWR deferred, static STS, unicast, channel 9, code 10, slot 2400 RSTU, block 200 ms, 30 slots per round, SFD 2, SP3, all else default. Session ID 89ABCDEF, V-upper `10 11 12 13 14 15 16 17`, controller 1234, controlee 5678. Block 5, round 0, stride 0, no hopping.

```text
parameter string
02 00 00 09 07 d0 00 03 0a 02 00 01 03 89 ab cd
ef
digest
b5 28 c9 df 27 80 a2 ce 13 0e 03 dd 99 9b e7 f1
data protection key
f7 69 7c 24 fd cd 49 f0 65 8e 5b e4 a3 1e a4 1f
STS-index seed
7a 0a 2a e8 fe 91 a0 50 7a 88 35 83 94 96 18 48
authentication IV
36 ff 16 87 74 90 53 41 24 1f 5d 6a b6 33 e9 42
authentication key (= STS key)
66 d6 fb 97 de d8 06 85 e5 09 83 ac 9f aa 6f aa
payload key
3d b8 ad a7 b6 99 83 d0 05 6a 54 f4 53 66 b5 74
initial index                    0x14961848
index block 5, slot 0            0x14961A3C  (initial + 5 × 100)
index block 5, slot 4            0x14961A40
index block 5, slot 5            0x14961A41
STS V slot 1 (RIM)
10 11 12 13 14 15 16 17 00 00 00 01 36 33 e9 42
STS V slot 2 (RRM)
10 11 12 13 14 15 16 17 00 00 00 02 36 33 e9 42
STS V slot 3 (RFM)
10 11 12 13 14 15 16 17 00 00 00 03 36 33 e9 42
```

**CM, slot 0**, 5 entries

```text
header
49 2b 78 56 26 13 00 ff 18 5a 08 08 08 08 08 08
08 08 ef cd ab 89 3c 1a 96 14 00 3f
plain payload
1b 90 ff 18 5a 03 05 00 00 03 68 24 00 04 f0 ac
02 07 68 24 04 09 68 24 08 0a f0 ac 0a
nonce
00 00 00 00 00 00 12 34 00 00 00 00 06
encrypted payload
37 f9 ec 42 f1 64 1c c2 73 96 53 1f db 99 33 89
ab ab d6 b3 18 63 c2 bb 8f f5 c7 6f 98
MIC
b4 42 72 e7 fb ca f5 0d
complete frame with FCS
49 2b 78 56 26 13 00 ff 18 5a 08 08 08 08 08 08
08 08 ef cd ab 89 3c 1a 96 14 00 3f 37 f9 ec 42
f1 64 1c c2 73 96 53 1f db 99 33 89 ab ab d6 b3
18 63 c2 bb 8f f5 c7 6f 98 b4 42 72 e7 fb ca f5
0d 5a 5e
```

**MRM, slot 4**, Ra = 127796480, Da = 127793920

```text
header
49 2b 78 56 26 13 00 ff 18 5a 08 08 08 08 08 08
08 08 ef cd ab 89 40 1a 96 14 00 3f
plain payload
11 90 ff 18 5a 04 06 00 00 00 05 9e 07 78 56 00
fb 9d 07
nonce
00 00 00 00 00 00 12 34 00 00 00 04 06
encrypted payload
68 57 37 9c 1c a4 20 65 f0 fd e4 f9 a8 6d c0 40
26 a2 ea
MIC
d9 18 02 67 cf f1 03 59
complete frame with FCS
49 2b 78 56 26 13 00 ff 18 5a 08 08 08 08 08 08
08 08 ef cd ab 89 40 1a 96 14 00 3f 68 57 37 9c
1c a4 20 65 f0 fd e4 f9 a8 6d c0 40 26 a2 ea d9
18 02 67 cf f1 03 59 f3 be
```

With Db = 127795200 and Rb = 127795200 at the controlee, the formula of 9.2 gives ToF = 640 RCTU, or 3001.8 mm.

**RRRM, slot 5**, from the controlee, ToF = 640

```text
header
49 2b 34 12 26 13 00 ff 18 5a 08 08 08 08 08 08
08 08 ef cd ab 89 41 1a 96 14 00 3f
plain payload
09 90 ff 18 5a 05 01 80 02 00 00
nonce
00 00 00 00 00 00 56 78 00 00 00 05 06
encrypted payload
d5 1f 2f b8 3e 67 89 3a 06 c2 e0
MIC
62 91 d6 cd 54 51 fe ab
complete frame with FCS
49 2b 34 12 26 13 00 ff 18 5a 08 08 08 08 08 08
08 08 ef cd ab 89 41 1a 96 14 00 3f d5 1f 2f b8
3e 67 89 3a 06 c2 e0 62 91 d6 cd 54 51 fe ab 35
bf
```

**Stop CM**, as if sent in slot 0 of block 5: one stop entry for 5678

```text
plain payload
0b 90 ff 18 5a 03 01 00 00 00 f0 ac 20
complete frame with FCS
49 2b 78 56 26 13 00 ff 18 5a 08 08 08 08 08 08
08 08 ef cd ab 89 3c 1a 96 14 00 3f 27 f9 ec 42
f1 64 18 c2 73 95 cb 97 fb 64 12 02 3a 8d 1e 07
28 48 3b
```

Compare its encrypted payload with that of the CM above: the difference of the ciphertexts is the difference of the plaintexts, which shows the keystream reuse of section 5.

### 11.4 Hopping, **computed, not from the source**

Session ID 89ABCDEF, 3 rounds per block. Pairs of block:round for blocks 0 to 11:

```text
0:0 1:2 2:0 3:2 4:0 5:1 6:2 7:2 8:1 9:1 10:0 11:1
```

## 12. Open questions and possible differences from FiRa

The FiRa specifications were not read. "May differ" below means that there is a reason for doubt, not that a difference is known.

1. **Order of vendor ID and static STS IV in V-upper** (4.5). IV first, then vendor ID, with Qorvo's CLI firmware. The byte order inside the two parts is not settled for a phone, and it decides whether SP3 works with one.
2. Constant byte 03 in the parameter string: meaning unknown. The static and the provisioned vector both have it, both with BPRF. If it depends on a setting that is fixed here, other settings could need another value.
3. BPRF preset numbers (3.2): not in the material.
4. Result report: order of the figures of merit differs between the studied sender and reader. The negative-ToF field may be an extension (7.4).
5. No test vector exists for the MRM, the RRRM or the SS-TWR forms.
6. Peers with a newer FiRa version may send other bits or longer messages. The studied reader ignores reserved bits of the CM and extra bytes, but demands exact frame control and security control values and a 19-byte header IE.
7. The studied implementation accepts CMs only with short addresses. Peers with 8-byte addresses are not covered.
8. In-band termination: only one stop CM is sent here, though a parameter for a number of attempts exists. A phone may repeat it. What FiRa counts as a measurement or a failed round (8.6) was not found either.
9. The 2 µs send offset, the 100 ppm window, the 30 ppm loss rule and the 60 % STS limit are choices here. What tolerance a certified peer demands of the send time was not found, beyond the 0 to 10 µs target in 8.1.
10. STS configuration 3 for provisioned STS puts 03 in byte 1 of the digest input when set by number, while the provisioned vector has 01 there. Not relevant for static STS.
11. Payload key after a key rotation (10.3): probably a defect.
12. DS-TWR and SS-TWR numbers 2 and 1 are for deferred mode. Public Android code agrees for DS-TWR by name [P]. Non-deferred modes are not supported.
13. The FCS algorithm and STS generation from key and V are done by the radio. They are standard 802.15.4 and 802.15.4z functions and were not tested here.
14. Nothing here was tested on air.
15. Behaviour of a phone or another certified peer in the cases marked [R] is not known: unusual CMs (7.1), a duplicate address (7.2), bit 4 (7.4), index wrap, leftover slots and unexpected block numbers (8.5). FiRa may have rules for them.
16. A FiRa minimum for the slot duration, or a list of allowed durations, was not found (2.2, 8.7).
17. The ±20 ppm per clock in 8.3 and 8.5 is an assumption for the examples. The tolerance that FiRa allows was not checked.

## 13. Public material used

- Android's UWB module (Apache-2.0), the encoder for session parameters and the ranging back-end: sizes and handling of vendor ID and static STS IV, capability bits for the BPRF sets; the lists of preamble codes and STS lengths.
- Android developer guide, "Ultra-wideband (UWB) communication": the note about reversed byte order of addresses and vendor ID on Android 13 and lower.
- Qorvo public forum, thread 13298: the byte assignment quoted in 4.5.
- MathWorks, public documentation of the HRP UWB waveform settings in the Communications Toolbox: preamble codes by PRF, and 64 as the BPRF STS segment length. The page is not fully consistent about the PRF of codes 25 to 32; this does not concern BPRF.
- Apple's UWB interoperability specification for Nearby Interaction could not be downloaded without signing in. Nothing here comes from it. It is worth reading for questions 1 and 3.
