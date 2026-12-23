# What other projects know about AJAZZ mice (2026-12-23)

Notes from reading public projects that talk to AJAZZ mice. The goal
was to find anything that helps to recognise every AJ159 and other
AJAZZ models and to read their charge, including the case where the
dock answers with a zero charge.

Nothing on this page was checked on our own hardware unless a line
says so. Treat every other line as a lead to test, not as a fact.

## Projects read

| Project | What it is |
| --- | --- |
| [Aiacos/ajazz-control-center](https://github.com/Aiacos/ajazz-control-center) | Qt program for AJAZZ devices. Its `docs/protocols/mouse/` folder describes the vendor Windows driver (`iot_driver.exe`) and its device list. |
| [Teristans/ajazz-aj179-battery-tray](https://github.com/Teristans/ajazz-aj179-battery-tray) | Windows tray for the AJ179 APEX and the AJ159 NearLink. |
| [kragel004-lab/ajazz-battery](https://github.com/kragel004-lab/ajazz-battery) | Windows tray and taskbar widget for the AJ159 APEX. |
| [I-Crazy-Demon/aj159-apex-battery-monitor](https://github.com/I-Crazy-Demon/aj159-apex-battery-monitor) | Python tray for the AJ159 APEX, protocol taken from the web driver. |
| [swarlex/SwarlexBattery](https://github.com/swarlex/SwarlexBattery) | Battery monitor for many brands; has an AJ159 APEX reader. |

## 1. The battery request is the same everywhere

All five projects read the charge exactly as we do: write `F7` to the
vendor interface (usage page `FFFF`, usage 2), wait 20-50 ms, read the
feature report. Nobody found a second way that works.

- ajazz-control-center tried the vendor's other battery code `0x83`
  ("get battery") as a feature write and as an output report. It did
  not fill the charge field.
- SwarlexBattery tried `0x83` on a cabled AJ159 (`3151:4026`): zeros,
  the same as `F7`. This matches our own cable result.

## 2. A zero charge means "not reported yet"

Three projects describe the zero we see on the blue AJ159:

- ajazz-control-center: an answer with all flags zero means the radio
  link is not up; a zero charge with flags set means "link up but
  charge not reported yet". The vendor driver sends `F7` about once a
  second all the time, and the dock fills the charge only after such
  requests.
- Teristans and kragel004-lab: zero is never shown as 0 %. They ask
  again (2 to 4 times, 20-100 ms apart).

Our blue AJ159 report (2026-12-19) is `05 00 00 00 01 00 01 02`: flags
set, charge zero, six requests within 0.6 s. So the first thing to try
on that mouse is to ask once a second for 10-20 seconds, as the vendor
driver does, and see whether the charge appears.

Second thing to try: ask the mouse itself through the dock with `0x83`
(the same "question, wait for ready, `FC`, read" steps we use for the
`0x8F` identity question). No project tried this path.

## 3. Charging flag (lead)

SwarlexBattery reads byte 10 of the Windows buffer (message byte 9):
`01` while the AJ159 APEX stands on its dock or cable, `00` otherwise.
Our recorded answers all have `00` there and all were taken off the
dock, so this fits but is not confirmed.

## 4. USB product IDs

The vendor driver's own device list (copied out of `iot_driver.exe` by
ajazz-control-center) has about 60 IDs under vendor `3151`. The ones
marked as a receiver shared by a mouse and a keyboard, which is the
kind of device the driver sends `F7` to:

`4011 4014 4017 4021 4027 402D 4038 5006 5007 5008 5020 5026 502B 5031 5037 5038`

Bluetooth mouse IDs in the same list: `4013 401C 401F 4023 4028 402C
4037 5004 5027`.

Teristans treats `5007 5008 4027 5C2F` as wireless receivers and
`4026 4006` as cabled mice.

Where the sources disagree with our hardware:

- ajazz-control-center names `4026` "AJ159 wireless" and `5008`
  "AJ159 wired". On our AJ159 and AJ179 `4026` is the mouse on a cable
  (checked 2026-12-13 and 2026-12-18). Their names for single IDs are
  guesses from the driver's tables; only the list itself is useful.

All mice we have seen so far (white AJ159, blue AJ159, AJ179) use the
dock `3151:5007`. The colour does not change the USB ID.

Vendor `3151` is also used by keyboards of other brands, so a new ID
must not be asked for a charge only because the vendor matches. A safe
rule for trying the IDs above: vendor `3151`, usage page `FFFF`, usage
2, a 64-byte feature report, and an ID from the receiver list.

## 5. A different AJ159: NearLink

The AJ159 NL / NL P is a different device (Teristans, checked on their
hardware):

- receiver `7768:6425`, mouse on a cable `7768:6D25`;
- no feature report; input and output reports with ID `06`, 64 bytes,
  usage page `FFB2`, usage 1;
- read-only question `06 05 01 00 00 00`; answer `06 05 24 00 00 01`
  followed by a 35-byte block: bytes 1-2 are the model number (zero
  while the mouse sleeps), byte 7 is the charge;
- the receiver also sends `06 FA 03 00 00 03 <charge> <flag>` by
  itself;
- request classes `0x12` and `0x31` erase the button map. Never send
  them.

None of our programs supports this mouse yet.

## 6. Dock clock and screen

- Clock: all projects send `28 ... D7 <year high> <year low> <month>
  <day> <hour> <minute> <second>`, as we do. Teristans notes that the
  dock ignores the message during the first 2 seconds after power-up
  and that their AJ179 dock went back to `00:00` within minutes, so
  they resend every 30 seconds. On our AJ159 dock the clock held.
- "Clear screen": `AC` with check byte `53`, the same as ours.

## What to do with this

1. Blue AJ159, on its own dock, awake: ask for the charge once a
   second for 20 seconds. If the charge appears, add repeated asking
   to the programs.
2. If it stays zero: try `0x83` through the dock on Linux with the
   mouse present.
3. Add the receiver IDs from section 4 to the Rust program's device
   list only behind the rule given there, and show them as "not
   tested" until someone reports a real answer.
