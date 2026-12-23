# What other projects know about AJAZZ mice (2026-12-23)

Notes from reading public projects that talk to AJAZZ mice. The goal
was to find anything that helps to recognise every AJ159 and other
AJAZZ models and to read their charge, including the case where the
dock answers with a zero charge.

This page is research only. Nothing here was checked on our own
hardware unless a line says so, and nothing here changes what our
programs are allowed to send. Every other line is a lead to test.

Sizes on this page: a "message" is the 64 bytes the device sees. A
"buffer" is what Windows and `hidraw` use: one report ID byte followed
by the message, 65 bytes in total. Byte numbers say which one is meant.

## Projects read

Each project was read at the commit below; file and line numbers on
this page refer to that commit.

| Short name | Project and commit | What it is |
| --- | --- | --- |
| ACC | [Aiacos/ajazz-control-center@03a29f7](https://github.com/Aiacos/ajazz-control-center/tree/03a29f7a90dd32057ca7cd0d6e6fa8f13d5400f3) | Qt program for AJAZZ devices. `docs/protocols/mouse/` describes the vendor Windows driver (`iot_driver.exe`) and its device list. |
| TER | [Teristans/ajazz-aj179-battery-tray@1dc8eed](https://github.com/Teristans/ajazz-aj179-battery-tray/tree/1dc8eed125126f45da0bb744d72bc81eaee812d2) | Windows tray for the AJ179 APEX and the AJ159 NearLink. |
| KRA | [kragel004-lab/ajazz-battery@fba3837](https://github.com/kragel004-lab/ajazz-battery/tree/fba3837f884bec25b1e65c8601dce6539d43294a) | Windows tray and taskbar widget for the AJ159 APEX. |
| ICD | [I-Crazy-Demon/aj159-apex-battery-monitor@5589e66](https://github.com/I-Crazy-Demon/aj159-apex-battery-monitor/tree/5589e6640bd98e4386d61f0500f9c4d091dae20e) | Python tray for the AJ159 APEX, protocol taken from the web driver. |
| SWA | [swarlex/SwarlexBattery@ff3fe8f](https://github.com/swarlex/SwarlexBattery/tree/ff3fe8f400a7f6bd294cf28184b794619c223623) | Battery monitor for many brands; has an AJ159 APEX reader. |

## 1. The battery request is the same everywhere

All five projects read the charge as we do: write `F7` to the vendor
interface (usage page `FFFF`, usage 2), wait 20-50 ms, read the
feature report. Nobody found a second way that works.

| Claim | Source |
| --- | --- |
| `F7` write, about 30 ms wait, read report `05`; charge at buffer byte 3 on Windows | ACC `docs/protocols/mouse/aj_series_battery.md:11-40` |
| Same steps, 50 ms wait | TER `aj179_battery.py:304-366` |
| Same steps, report `00` | KRA `src/AjazzBattery/AjazzReader.cs:133-164`; ICD `ajazz_battery.py:206-224` |
| Same steps, 30 ms wait | SWA `core/Batteries.cs:806-839` |
| Vendor code `0x83` "get battery", sent as a feature write or as an output report, did not fill the charge field | ACC `aj_series_battery.md:76-91` |
| `0x83` on a cabled AJ159 (`3151:4026`) answers with zeros, as `F7` does | SWA `core/Batteries.cs:801-803` |

The cable result for `F7` matches ours (2026-12-13, see
[AJ159_PROTOCOL.md](AJ159_PROTOCOL.md)).

## 2. A zero charge means "not reported yet"

| Claim | Source |
| --- | --- |
| All status flags zero: the radio link is not up | ACC `aj_series_battery.md:50-62` |
| Flags set and charge zero: "link up but charge not reported yet" | ACC `docs/protocols/mouse/aj_series_opcode_table.md:662` |
| The vendor driver sends `F7` about once a second all the time | ACC `aj_series_battery.md:26`, `:91-93` |
| Zero is never shown as 0 %; the reader asks again (2 tries, 100 ms apart) | TER `aj179_battery.py:336`, `:425-456` |
| Zero-or-junk answers are asked again (4 tries, 20 ms apart) | KRA `AjazzReader.cs:136-161` |

Our own report of 2026-12-19 (Windows, version 0.4.0-beta.1) shows a
`3151:5007` dock with USB revision 0002 answering
`05 00 00 00 01 00 01 02`: flags set, charge zero. That run made six
`F7` writes (buffer lengths 65 and 67 at waits of 30, 100 and 250 ms),
each followed by two reads, all inside about one second. The report
itself does not say which mouse was paired: the program showed "model
unverified". The owner names it as the blue AJ159 APEX.

Our rule stays as it is: a zero charge is shown as unknown, never as
0 %.

## 3. Charging flag (lead)

SWA reads buffer byte 10 on Windows (message byte 9): `01` while the
AJ159 APEX stands on its dock or cable, `00` otherwise
(`core/Batteries.cs:831-833`). Our recorded answers all have `00`
there. We did not record whether the mouse was on the dock at those
moments, so this is neither confirmed nor refuted.

## 4. USB product IDs

ACC copied the vendor driver's device list out of `iot_driver.exe`
(`docs/protocols/mouse/aj_series_device_matrix.md:41-126`). It has
about 60 IDs under vendor `3151`. The ones flagged there as a receiver
shared by a mouse and a keyboard:

`4011 4014 4017 4021 4027 402D 4038 5006 5007 5008 5020 5026 502B 5031 5037 5038`

Bluetooth mouse IDs in the same table: `4013 401C 401F 4023 4028 402C
4037 5004 5027`.

TER treats `5007 5008 4027 5C2F` as wireless receivers and `4026 4006`
as cabled mice (`aj179_battery.py:250-252`).

Where the sources disagree with our hardware: ACC names `4026` "AJ159
wireless" and `5008` "AJ159 wired"
(`aj_series_device_matrix.md:79`, `:102`). On our AJ159 and AJ179
`4026` is the mouse on a cable (checked 2026-12-13 and 2026-12-18).
So the single-ID names in that table are guesses, and the table as a
whole is a third-party reading of a binary, not a specification.

What we have seen ourselves: the white AJ159 APEX and the AJ179 APEX
both answered on a `3151:5007` dock with a charge (Windows,
2026-12-23), and the dock named as the blue AJ159's is `3151:5007`
too. No mouse we have seen needed another ID.

### How these IDs may be used

Vendor `3151` is shared with keyboards of other brands, and a matching
vendor, usage and report size do not prove that a device understands
`F7` the way the 8K dock does. Therefore:

- These IDs may be added to listing only (`ajazz list`, diagnostics):
  show the device, send nothing.
- No program may send `F7` or anything else to an ID from a
  third-party table. The set of devices we write to stays as it is
  (`5007`, and `4026` where it is already handled).
- An ID moves to the polled set only after its owner agrees to a test
  on that device and the answer to `F7` has been recorded and
  understood on real hardware.

## 5. A different AJ159: NearLink

The AJ159 NL / NL P is a different device. All lines below are from
TER `README.en.md:147-172`, checked by its author on their hardware,
not by us:

- receiver `7768:6425`, mouse on a cable `7768:6D25`;
- no feature report; input and output reports with ID `06`, 64 bytes,
  usage page `FFB2`, usage 1;
- question `06 05 01 00 00 00`; answer `06 05 24 00 00 01` followed
  by a 35-byte block: bytes 1-2 are the model number (zero while the
  mouse sleeps), byte 7 is the charge;
- the receiver also sends `06 FA 03 00 00 03 <charge> <flag>` by
  itself;
- request classes `0x12` and `0x31` erase the button map.

None of our programs supports this mouse, and none may send anything
to it until the messages are checked on a real one with its owner.

## 6. Dock clock and screen

| Claim | Source |
| --- | --- |
| Clock message `28`, marker `D7` at message byte 7, then year (high, low), month, day, hour, minute, second; same as ours | TER `README.en.md:135-141`; KRA `AjazzReader.cs:83-98` |
| The dock ignores the clock message during about 2 seconds after power-up | TER `README.en.md:144` |
| Their AJ179 dock went back to `00:00` within minutes, so they resend every 30 seconds | TER `README.en.md:143` |
| "Clear screen" is `AC` with check byte `53`; same as ours | KRA `AjazzReader.cs:101-108`; ICD `ajazz_battery.py:182-187` |

On our AJ159 and AJ179 docks the clock held after one message.

## What the Rust tool does with this

- `ajazz list` and `ajazz diagnose` show the IDs of section 4 and the
  NearLink IDs of section 5 with a note and send nothing to them
  (`rust/crates/ajazz-hid/src/catalogue.rs`). The set of devices that
  can be opened did not change.
- `ajazz battery --repeat` is test 1 below: the existing `F7` request,
  the existing `3151:5007` dock only, at most 20 rounds one second
  apart (one round is two requests, 65 and 67 bytes, so 40 requests at
  most), stopping at the first error. A cabled mouse is asked once. The tray and `ajazz watch` do not use it.
- `0x83` is not sent anywhere.

## What could be tested next

Each item needs the owner present with the device and is a test, not
a change to any released program.

1. Repeated asking on the dock that answers zero
   (`ajazz battery --repeat --verbose`). Only the existing
   `F7` request to the existing `3151:5007` dock, in rounds of two
   requests one second apart, at most 20 rounds. Before the test close the vendor program, the web
   driver tab and our own tray so that nothing else asks the dock at
   the same time. Stop at the first failed write or read. If a charge
   appears, repeated asking can be proposed for the programs as a
   separate change.
2. `0x83` through the dock. This is not an approved request: it is
   not in our list of read-only questions, and its effect when
   forwarded to the mouse is unknown. It needs its own written test
   plan and the owner's agreement first, and must not be added to any
   program as a fallback.
