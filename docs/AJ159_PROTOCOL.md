# AJ159 APEX: what the device answers (hardware evidence)

Collected on Linux on 2026-12-13 with the owner's AJ159 APEX, its
AJAZZ 2.4G 8K dock and the official AJAZZ web driver in Chrome
(USB capture with `usbmon`). Only read requests were sent by our
tools; the two settings writes listed below were made by the owner in
the web driver.

## USB identities of one mouse

| Connection | USB ID | Notes |
| --- | --- | --- |
| 2.4 GHz dock | `3151:5007` | dock "AJAZZ 2.4G 8K", bcdDevice 3.00 |
| USB cable | `3151:4026` | "AJAZZ AJ159 APEX", bcdDevice 3.02, 1000 Hz on cable |
| Bluetooth | `3151:402C` | BlueZ modalias; Battery Service 0x180F |

The dock and the cable mouse have byte-identical HID descriptors:
interface 0 mouse, interface 1 keyboard/consumer plus input report
ID 05, interface 2 vendor page `FFFF` usage 2 with one 64-byte feature
report without a report ID.

## Message format (interface 2, feature report)

SET_FEATURE a 64-byte message, then GET_FEATURE the answer.

```
byte 0     command
bytes 1-6  parameters (all zero for the read requests below)
byte 7     check byte = (0xFF - sum(bytes 0..6)) & 0xFF
bytes 8-63 data
```

Example: firmware request `80 00 00 00 00 00 00 7F 00 ...`.
The answer repeats the command in byte 0. A check byte at byte 63
(as some open-source notes describe) makes the mouse answer with the
command followed only by zeros.

## Read requests used by the web driver

| Code | Meaning | Answer (AJ159 on cable) |
| --- | --- | --- |
| `0x8F` | identity (meaning unknown) | `8f db 06 00 00 06 00 70` |
| `0x80` | firmware version | byte 2 major, byte 1 minor: `3.02` |
| `0xD3` | mouse options | byte 9 polling rate code; byte 12 `00`/`04` switch (ultra-fast mode or double click, unconfirmed); bytes 40-47 four 16-bit sleep timers (20/5, unit unknown); byte 52 lift-off code (1 = 2 mm) |
| `0xD4` | DPI table | byte 2 active stage (0-based), byte 3 stage count, bytes 8-23 DPI values (16-bit, low byte first): 400, 800, 1200, 1600, 2400, 3200 |

Polling rate codes: `01` 1000 Hz, `02` 500 Hz, `04` 250 Hz, `08` 125 Hz,
`84` 2000 Hz, `82` 4000 Hz, `81` 8000 Hz (vendor table; byte 9 position
confirmed by the owner switching the rate).

## Through the 8K dock (web driver capture with the dock)

The dock forwards the same requests to the mouse over the radio, but
the answer is not returned right away:

1. SET the request (same format as on the cable).
2. SET `F7` and GET the status, repeating until status byte 0 (the
   "ready" flag) becomes `01`, e.g. `00 00 64 01 00 01 02` then
   `01 00 64 01 00 01 02`.
3. SET `FC` (all other bytes zero); the next GET returns the mouse's
   answer, e.g. `80 02 03 00 00 00 00 7f` (firmware 3.02).

Without steps 2 and 3 the dock only returns its battery status.

Dock-only requests seen in the same capture (answered right away, not
yet used by our tools): `F1` → `f1 df 06 00 00 00 00 0e`,
`F0` → `f0 00 03 68 05 52 30 0f`, `FB` (looks like a pairing ID),
`AD`, `F6`, `FE`; `D0` through `FC` looks like the button map.

Other requests seen with the official Windows program (capture on the
Proxmox host while it ran in a Windows VM):

- `0xD0` with a page number 0..7 in byte 1 (button map, read page by
  page); all pages answered `01 00 f0 00 01 00 f1 00 01 00 f2 00 ...`.
- `0x02` (no data, check byte `fd`) is "reset to defaults" (confirmed:
  the owner pressed Reset in the program). Never send it.
- The angle setting sent nothing to the mouse in two captures (web
  driver on Linux and the Windows program); still unknown.

## Messages the mouse sends by itself (interface 1, input report 05)

| Bytes | Meaning |
| --- | --- |
| `05 0c NN 00` | DPI button pressed, new active stage `NN` (0-based) |
| `05 0f 01 00` then `05 0f 00 00` | busy, then ready (after a DPI change or a settings write) |

## Settings write seen (do not copy blindly)

The web driver changes the polling rate with `0x53` (set mouse
options) and the DPI table with `0x54`, each time sending the whole
block from its own state. In the dock capture the driver also wrote
a DPI table with two extra stages (50 and 0) and set bit 7 of the
polling rate byte (`0x81`). In the
capture this also changed other fields (likely lighting colors and
mode). Any future write support must read `0xD3` first and change
only the needed byte.

## Dock screen picture (official Windows program, 2026-12-14)

The program sends a drawing to the dock as a rectangle upload, all on
interface 2 as 64-byte SET_FEATURE messages with the usual check byte.
Confirmed with two drawings (a black-and-white circle, then a red
square added in the lower right corner):

1. Header `a5 00 01 00 <size LE16> 00 <check> <left> <top> <right> <bottom> 00 ...`.
   Examples: `a5 00 01 00 ea 15 00 5a 1c 22 53 55` (5610 bytes,
   columns 28..82, rows 34..84) and `a5 00 01 00 48 44 00 cd 1c 22 7b 7e`
   (17480 bytes, columns 28..122, rows 34..125). Right and bottom are
   exclusive. The dock answers `a5 01 00 00 00 00 00 00 <same rectangle>`.
2. Data frames `25 00 01 00 <index LE16> <length> <check> <data>`,
   56 data bytes each (the last one shorter), about 10 ms apart, no
   status polling in between: 100 x 56 + 10 = 5610, 312 x 56 + 8 = 17480.
3. Pixels column by column (each column top to bottom, columns left to
   right), 2 bytes each: RGB565 with the high byte first. Sending them
   row by row showed "90%" mirrored along the diagonal, with the "%"
   at the bottom; column by column it reads correctly (both checked on
   the dock, 2026-12-14, `screen --text "90%" --top 50 --left 30`). White `ff ff`, black `00 00`, red `e8 a2` (about #EF1410).

The screen is 128 x 128: a full-screen upload uses `00 00 80 80` and
32768 bytes. "Erase" in the program sends the full-screen size with an
all-zero rectangle (`a5 00 01 00 00 80 00 d9 00 00 00 00`) and 586
zero data frames (header, first frame 0.24 s later, frames about
14 ms apart, 8 s in all). This leaves a black picture on the screen.

"Clear Screen" in the program is a different, single message:
`ac 00 00 00 00 00 00 53 00 ...` (usual check byte). The dock answers
`ac aa aa 55 55`, shows a progress bar for about 9 seconds, sends
`05 2c 00 00` on interface 1 and then shows its own date and time
again (captures `aj159-dock-clear3.pcap`, two presses, and
`aj159-dock-attach.pcap`). Sent from Linux with
`ajazz-linux screen --clock` after a "90%" picture, the dock returned to
its date and time (checked by the owner, 2026-12-14). A clock
sync (`0x28`) or unplugging the dock does not remove a picture.
Our `ajazz-linux screen` command builds the same messages.

A part of a picture cannot be replaced (checked by the owner on a white
AJ159 APEX dock, USB revision 0300, 2026-12-24). After a full-screen
picture the dock accepted two smaller rectangles, but then showed only
the last one, with black everywhere else. So every update must be one
upload with everything that should be visible. Measured upload times:
586 frames 8.9 s, 150 frames 2.4 s, 67 frames 1.2 s.

Behaviour seen on the dock (2026-12-14, picture sent from Linux with
`ajazz-linux screen --fill`): the uploaded picture is shown only while
the mouse is active over 2.4 GHz. While the mouse sleeps the dock shows
its own standard screen, and while the mouse is on the cable the dock
shows only its connection screen. So no "restore" command is needed.

## Battery

- 2.4 GHz dock: `0xF7` request, answer `00 00 00 <charge> 01 <sleep> 01 02`;
  byte 5 is 0 while the mouse is awake and 1 while it sleeps (the
  dock then keeps the last charge).
- Cable: `0xF7` is answered with `f7` and zeros (no charge).
- Bluetooth: standard Battery Service.

## Mouse setting writes (web driver and Windows program captures)

Byte numbers are message bytes (0 = command). The check byte (byte 7)
is 0xFF minus the sum of bytes 0-6; the data bytes are not counted.
There is no separate "save": the mouse keeps a value at once. The
mouse does not answer a write with a GET reply; it reports
`05 0f 01 00` (busy) and `05 0f 00 00` (ready) on interface 1, about
5 ms later on a cable and 150-230 ms later through the dock. Through
the dock the driver first checks with `F7` that the mouse is awake,
then sends the write directly (no `FC`).

- `0x53` options write: `53 00 00 00 00 00 00 ac` + bytes 8-63 copied
  from the `0xD3` answer with the changed bytes. Byte 9 is the polling
  rate code (01 = 1000 Hz after a factory reset; vendor table
  08/04/02/01/84/82/81 = 125/250/500/1000/2000/4000/8000 Hz; 500 and
  1000 Hz were written from Linux through the dock and read back
  correctly on 2026-12-14, the other codes are not checked yet).
  Byte 12 toggles 00/04 (probably
  double-click), bytes 14-16 look like debounce for three buttons
  (factory 0c 01 01), bytes 10, 40/44 and 52/53 changed with
  double-click and other options; not confirmed. Factory `0xD3`
  bytes 8-53: `00 01 02 00 00 00 0c 01 01 00 00 00 00 00 00 00 03 03
  04 00 ff ff ff 00 01 00 00 00 ff ff ff 00 14 00 05 00 14 00 05 00 00
  00 64 64 01 00`.
- `0x54` DPI write: `54 PP SS CC 00 00 00 <check>` with profile PP (0),
  active stage SS (from 0) and stage count CC, then 8 DPI values
  (2 bytes, low first) at 8-23, the same values again at 24-39, and a
  3-byte color per stage at 40-63. Example: `54 00 06 08 00 00 00 9d
  90 01 20 03 b0 04 40 06 60 09 80 0c 32 00 00 00 ...`.
- `0x02` factory reset: `02 00 00 00 00 00 00 fd`.
- Profiles: `D4 PP` reads profile PP (0-7); no command that switches
  the profile was seen.

`ajazz-linux mouse` (and the Mouse tab of the window) copies the
current answer, changes only the polling rate or the DPI table, and
reads back to check. Zero DPI values, other profiles and unknown rate
codes are refused by the safety check.

Checked on the owner's AJ159 APEX through the 8K dock (2026-12-14):
polling rate 1000 -> 500 -> 1000 Hz and active DPI stage 2 -> 4 -> 2
with the same DPI list; every step was confirmed by reading the
settings back. New DPI values and writes over the cable were not
tried yet.
