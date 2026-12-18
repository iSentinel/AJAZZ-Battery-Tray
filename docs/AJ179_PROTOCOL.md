# AJ179 APEX: what the device answers (hardware evidence)

Collected on Linux on 2026-12-18 with the owner's AJ179 APEX and its
AJAZZ 2.4G 8K dock, then with a USB cable. Only read requests were sent (`ajazz-linux
battery` and `ajazz-linux info --raw`); no setting was changed.

The AJ179 uses the same messages as the AJ159, described in
[AJ159_PROTOCOL.md](AJ159_PROTOCOL.md). This page lists only what
is specific to the AJ179.

## USB identities

| Connection | USB ID | Notes |
| --- | --- | --- |
| 2.4 GHz dock | `3151:5007` | dock "AJAZZ 2.4G 8K", bcdDevice 0.02 |
| USB cable | `3151:4026` | "AJAZZ AJ179 APEX", bcdDevice 3.03 (same ID as the AJ159 on a cable) |

The AJ179 dock, the AJ179 on a cable and the AJ159 dock all have the
same three HID interfaces with byte-identical descriptors. The interface 2 descriptor (vendor page `FFFF`,
usage 2, one 64-byte feature report) is byte-identical:
`06ffff0902a10109021580257f95407508b102c0`.

The docks differ only in USB revision (0.02 for the AJ179 dock, 3.00
for the AJ159 dock), and both mice use `3151:4026` on a cable. The USB
IDs therefore cannot tell the two mice apart, and the program does
not use them to name the mouse.

## How the program tells the mice apart

The `0x8F` "device identity" answer starts with a 2-byte model number
(low byte first):

| Mouse | Answer | Model number |
| --- | --- | --- |
| AJ159 APEX | `8f db 06 00 00 06 00 70` | `0x06DB` |
| AJ179 APEX | `8f 3c 07 00 00 06 00 70` (cable), `... 05 00 70` (dock) | `0x073C` |

`ajazz-linux info` shows the model name from this number. Byte 5 is
not part of it: on the AJ179 it is `06` on a cable and `05` through the
dock, so it probably tells the connection type. The meaning of the
other bytes is not known yet.

## Answers through the dock (mouse awake)

| Question | Answer | Meaning |
| --- | --- | --- |
| `F7` battery | `00 01 00 48 01 00 01 02` | ready, 72 % |
| `F7` battery, mouse asleep | `00 00 00 48 01 01 01 02` | last known 72 % |
| `0x80` firmware | `80 03 03 00 00 00 00 7f` | 3.03 |
| `0xD3` options | byte 9 = `81` | 8000 Hz; sleep timers 20/0; lift-off 2 mm |
| `0xD4` DPI | `d4 00 05 06 ...` | stage 6 of 6: 400, 800, 1200, 1600, 2400, 3200 |

All answers came back the same in two runs, five seconds apart.
While the mouse slept, the questions got no answer; moving the mouse
woke it up.

On a cable the mouse answers directly (no dock steps) with the same
firmware, options and DPI answers. Once the `0xD3` question got the
battery status (`f7 ...`) back instead of its answer, most likely
because the tray program asked for the battery at the same moment;
the next run answered normally.

## Checked with the owner (2026-12-18, through the dock)

- Dock clock: after the tray program set it, the dock showed the
  same time as the computer.
- Dock screen: `ajazz-linux screen --text "AJ179"` showed the text
  (owner saw it); `screen --clock` brought the clock back (dock
  answered `ac aa aa 55 55`).
- Polling rate: `mouse --rate 1000` changed message byte 9 of `0xD3`
  from `81` to `01`, `mouse --rate 8000` set it back to `81`.
- DPI stage: `mouse --dpi 400,800,1200,1600,2400,3200 --stage 4` set
  message byte 2 of `0xD4` to `03`; `--stage 6` set it back to `05`.
- Every write was confirmed by reading the setting back on the first
  try. At the end all answers were byte-identical to the first read.

Nothing on the AJ179 is known to be missing compared with the AJ159.

## Windows tray (2026-12-18)

With the build of PR 403 on the owner's Windows PC, the tray named the
receivers from the mouse identity answer: "AJAZZ AJ159 APEX" for the
rev 0300 dock and "AJAZZ AJ179 APEX" for the rev 0002 dock (battery
77 %), instead of "model unverified".
