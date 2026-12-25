# TKey — Havit Gamenote KB900L (KB9000L) HID Protocol Notes

This document records **only** what was verified by reading the four reference
projects in `.refs/`, plus what was checked against the official KB900L product
information. Anything that is inferred rather than verified is marked
`INFERRED` and is calibratable at runtime.

Target device (as specified for this project):

| Item | Value |
| --- | --- |
| Model | Havit Gamenote KB900L |
| Layout | 67 keys, compact 65% with a four-key right column (`Ins`, `Del`, `PgUp`, `PgDn`) |
| USB VID:PID | `0x3151:0x502D` |
| Magnetic switches | Hall effect, 0.1–3.5 mm |
| Polling | 8000 Hz maximum (firmware rate table) |

The verified protocol source is **x68-control** (`server.py`), which drives the
same RongYuan RY5088 family and the same USB ID `3151:502D`. The other three
references confirm the frame format, checksum, table semantics, macro encoding
and LED encoding. The KB900L itself was not physically available while this
document was written; index-level differences must be confirmed with
`--map-keys` or the in-app calibration wizard.

## 1. HID interfaces and safety boundary

Only these vendor HID interfaces may be opened:

- `MI_01&COL05` — usage page `0xFFFF`, usage `0x0001`
- `MI_02` — usage page `0xFFFF`, usage `0x0002`

x68-control opens the vendor collection with usage page `0xFFFF` and
`interface_number == 2` (`server.py:42-57`). This project enumerates both allowed
usages, prefers usage `0x0002`/interface 2, and only falls back to usage
`0x0001` if the preferred interface does not answer `GET_USB_VERSION`.
It never opens `MI_00` or `MI_01&COL01..03` (keyboard/mouse/consumer HID), and
never writes through them.

Never implemented, by policy:

- firmware/DFU/bootloader commands,
- NVRAM erase,
- `SET_RESET` (`0x01`). x68 uses it for a factory reset
  (`server.py:445-451`), but it erases onboard settings and macros. It is
  deliberately not exposed by this app.

## 2. Feature-report frame

All vendor transfers are 64-byte HID feature reports with report ID `0`:

```
host -> device : 0x00 + 64 payload bytes      (65 bytes over hidapi)
device -> host : 0x00 + 64 payload bytes      (65 bytes over hidapi)
```

`pack(data)` copies the command bytes into a zeroed 64-byte buffer and writes a
checksum at byte 7 (`server.py:35-39`):

```
payload[7] = 255 - (sum(payload[0..7]) & 0xFF)
```

Transfer (`xfer`, `server.py:71-84`):

1. `send_feature_report(0x00 + payload)`
2. sleep ~4 ms (some commands use 6–10 ms, tables use 1–6 ms)
3. `get_feature_report(report_id=0, length=65)`
4. strip the report-ID byte

A write-only transfer (`send_only`, `server.py:98-109`) pads to 64 bytes, sends
the first 64 bytes, sleeps 30 ms by default, and records the completion time.
Reads must wait at least 400 ms after the last write, because the keyboard can
return stale/mixed replies for about 0.3 s (`server.py:87-95`). This app's
transport serialises all transfers on one worker thread, waits 400 ms after
writes before the next read, and rejects mismatched table reads.

### Dry-run

`--dry-run` suppresses **every mutating feature report** after logging its raw
hex. Read/query commands are still sent. The initial-backup gate is bypassed in
dry-run because no NVRAM write occurs. Every TX/RX frame is logged to the
`hid.raw` tracing target and the in-app raw log ring buffer.

## 3. Command table

Constants from `server.py:17-28`; read variants generally have bit 7 set.

| Command | Code | Use |
| --- | --- | --- |
| `SET_KEYMATRIX` / `GET_KEYMATRIX` | `0x0A` / `0x8A` | per-key four-byte action rows, normal layer |
| `SET_MACRO` / `GET_MACRO` | `0x0B` / `0x8B` | 250-byte macro payloads |
| `SET_MULTI` / `GET_MULTI` | `0x65` / `0xE5` | per-key travel tables, live travel, SOCD partner |
| `SET_LED` / `GET_LED` | `0x07` / `0x87` | global lighting |
| `SET_REPORT` / `GET_REPORT` | `0x03` / `0x83` | polling-rate setting |
| `SET_FN` / `GET_FN` | `0x10` / `0x90` | Fn-layer key rows |
| `SET_PROFILE` | `0x04` | select hardware profile 0–3 |
| `GET_PROFILE` | `0x84` | current hardware profile |
| `GET_USB_VERSION` | `0x8F` | model/device ID and firmware |
| `SET_PIC` / `GET_PIC` | `0x0C` / `0x8C` | per-key RGB picture (126 × RGB) |
| `SET_RESET` | `0x01` | **not implemented** (factory reset / NVRAM erase) |

`GET_USB_VERSION` reply layout (`server.py:888-899`):

- `reply[0] == 0x8F`
- `device_id = reply[1] | reply[2] << 8`
- `firmware = reply[7] | reply[8] << 8`, displayed as hexadecimal `V…`
- The firmware value is informational; the app does not gate writes on a
  particular device ID because no KB900L ID has been independently verified.

`GET_REPORT` reply: `reply[2]` is the polling-rate index if
`reply[0] == 0x83` (`server.py:347-349`).

## 4. Matrix and keymap

The hardware table always has **126 entries** (21 columns × 6 rows,
`server.py:12`). Real keys use a sparse subset.

- x68-control's UI is a 66-key layout (`static/app.js:6-12`).
- The extracted x68 set is 66 indices, despite the README calling the board
  “X68”:
  `1,7,13,19,25,31,37,43,49,55,61,67,73,79,85` (top row),
  `2,8,14,20,26,32,38,44,50,56,62,68,74,80,86` (second row),
  `3,9,15,21,27,33,39,45,51,57,63,69,81,87` (third row),
  `4,16,22,28,34,40,46,52,58,64,70,76,82` (fourth row), and
  `5,17,23,41,59,65,77,83,89` (bottom row) (`server.py:30`).

The official KB900L page states **67 keys**, and the official product photo
shows why: compared with the x68 layout, the top-right is `Ins`, then `Del`,
`PgUp`, `PgDn` down the right column, and `Up` sits one key to the left of
`PgDn`. The bottom row has `Alt` then `Fn` after Space, then the arrow cluster.

`INFERRED` default mapping (stored in `assets/keymap_kb900l.json`):

- Keep all x68 indices for the 60 keys that have the same physical position.
- `Ins = 85`, `Del = 86`, `PgUp = 87`, `PgDn = 88`. This extends the verified
  right-column pattern (`85, 86, 87` on x68) by one row and moves the old
  labels one row down.
- `Up` stays at the verified x68 index `82`.
- `Fn = 59` (x68 treats index 59 as the immutable Fn key,
  `static/app.js:42`, `server.py:836,1049`), and `Right Alt = 65` (x68's
  bottom-row contact in that position).
- These six keys are marked `"calibrate": true`. They are not physically
  verified on a KB900L. `--map-keys` and the app's Live Test/Calibration tab
  capture the real index by watching live travel, and save a calibrated
  `data/keymap_kb900l.json` that overrides the packaged keymap.

Key rows, normal layer (`server.py:150-159`, `read_keymatrix`):

- read: 8 × `[GET_KEYMATRIX, profile, 255, page, 0]`, 6 ms each;
- returns 8 × 64 bytes; each key is a 4-byte row at `index * 4`;
- no reply opcode echo, so the app requires two matching reads before using it.

Fn layer (`server.py:221-238`): same 8-page read with
`[GET_FN, 0, 0, 255, page]`; write `[SET_FN, 0, 0, index]` with the four action
bytes at payload byte 8. The Fn key itself (index 59) is never remapped.

Write one action: `[SET_KEYMATRIX, profile, index, 0, 0, 1, 0, checksum]` then
the four action bytes at byte 8; read-after-write quiet period 400 ms.

Action encodings used in the four bytes (`static/app.js:552-559`):

| Action | Four bytes |
| --- | --- |
| Normal HID key / modifier | `[0, 0, hid_usage, 0]` |
| Media key | `[3, 0, media_usage, 0]` |
| Hardware macro | `[9, kind, macro_slot * 2, 0]` |
| Disabled / Win lock | `[0, 0, 0, 0]` |

`kind`: `0 = play once`, `1 = toggle`, `2 = hold` (`server.py:726`).
The top-level keymap defaults were taken from
`assets/keymap_kb900l.json`; the app never guesses an action when reading a
row it does not understand (it shows the raw four bytes).

## 5. Per-key travel tables

Sub-command indices (`server.py:28`):

| `SET_MULTI` sub-command | Meaning | Width |
| --- | --- | --- |
| `0` | actuation | u16, 0.01 mm |
| `1` | release | u16 |
| `2` | Rapid Trigger press | u16 |
| `3` | Rapid Trigger lift | u16 |
| `6` | deadzone | u16 |
| `7` | mode | u8; bit 7 = Rapid Trigger, low 7 bits = mode (7 = last-key-wins) |
| `9` | SOCD partner index | u8, custom one-byte payload |
| `254` | live travel | u16, 0.01 mm |

Read (`server.py:119-137`):

- u16 tables: 5 pages × `[GET_MULTI, op, 1, page]`, 6 ms each.
- u8 tables: 3 pages.
- A page returns 64 bytes; concatenate then decode u16 little-endian.
- Accept only if **two consecutive full reads match** and every real key is
  inside a sane range:
  - actuation `10..350`
  - release/RT press/RT lift `1..350`
  - deadzone `0..200`
- Retry up to 4 passes with a 300 ms pause. Mixed/nonsense replies are never
  written back.

Write (`server.py:140-147`):

- Encode the full table (u16 = 252 bytes; u8 = 126 bytes), split into 56-byte
  chunks.
- Header `pack([SET_MULTI, op, 1, page, last])[0..8]`, then append the chunk.
- `last = 1` only on the final page; 30 ms between pages, then 300 ms quiet.

Live travel (`server.py:955-972`):

- 5 × `[GET_MULTI, 254, 1, page]`, 1 ms delay.
- decode 126 u16 values in 0.01 mm units.
- Reject the frame if `max(value) > 400`; this catches a reply mixed with
  another command.

## 6. Macros

The onboard format is 250 bytes (`server.py:162-191`):

```
byte 0..1 : repeat count, u16 little-endian
then events:
  code   : HID usage (4..244), or mouse button 240..244
  flag   : bit7 = down; bits 0..6 = delay ms (1..127)
  if flag low 7 bits == 0:
    delay : u16 little-endian follows the flag (supports up to 60000 ms)
```

Decoding stops at code `0`, `0xFF` (erased flash) or an out-of-range code.
Mouse code mapping (`static/app.js:424-425`):

| Code | Button |
| --- | --- |
| 240 | left |
| 241 | right |
| 242 | middle |
| 243 | back |
| 244 | forward |

Read: 4 × `[GET_MACRO, slot, page]`, 8 ms each; concatenate 256 bytes and decode
the first 250 (`server.py:193-199`).

Write (`server.py:202-210`): app slot `n` maps to firmware index `2n`;
split into 56-byte pages; header `pack([SET_MACRO, 2n, page, 56, last])[0..8]`
then the 56-byte chunk; final quiet 200 ms. After a write the app must verify by
reading the slot back, because the keyboard can take several hundred ms to
commit (`server.py:808-816`).

The app also has a software macro engine (Windows low-level hooks) for local
recording/playback. It stores the same HID event model and marks every injected
input with `dwExtraInfo = 0x4B42_3930`; the hook ignores those events.

## 7. Lighting

Global lighting read (`server.py:241-247`):

```
reply[0] == 0x87
effect   = reply[1]
speed    = clamp(4 - reply[2], 0, 4)
bright   = reply[3]
rainbow  = (reply[4] & 0x0F) == 8
option   = reply[4] >> 4
rgb      = reply[5..8]
```

Write (`server.py:250-258`):

```
[0]   = SET_LED
[1]   = effect 0..25
[2]   = 4 - speed
[3]   = brightness 0..4
[4]   = (option << 4) | (rainbow ? 8 : 7)
[5..8]= RGB
[8]   = 255 - (sum(bytes 0..8) & 0xFF)     <- this command carries Bit8
```

Send-only, 100 ms. Effect `13` is the per-key picture effect.

Per-key colors (`server.py:305-321`):

- read: 6 × `[GET_PIC, 0, 255, page]`, 8 ms each → 384 bytes, first 378 are
  126 × RGB.
- write: 7 chunks of at most 56 bytes; header
  `pack([SET_PIC, 0, 255, page, chunk_len, last])[0..8]`; 300 ms quiet.
- To display the custom picture, write those colors and then send lighting with
  `effect = 13`, `option = 0`, and Bit8 checksum (no color-mode bits).

## 8. Polling rate

Rates (`server.py:25`): `8000, 4000, 2000, 1000, 500, 250, 125` Hz.

- read: `[GET_REPORT]`; `reply[2]` is the index, valid only if
  `reply[0] == 0x83` and the index is in range.
- write: `[SET_REPORT, 0, index]`; send-only with a long delay (500–800 ms).
  The keyboard can re-enumerate/reconnect after this command, so the app drops
  and reopens the device handle after applying it.

## 9. Health and safe release rules

These formulas are ported directly from x68-control (`server.py:385-412`,
`1341-1413`); units are 0.01 mm.

- Default drift when never measured: `40` (0.40 mm).
- Non-RT release point with measured drift `n`:
  - lower bound `lo = max(40, n + 30)`
  - required gap above press `gap = max(70, n + 35)`
  - if `lo <= actuation - gap`, keep the existing release when it lies in the
    safe interval; otherwise use the midpoint rounded to 5:
    `max(lo, min(actuation - gap, round((actuation + n) / 2 / 5) * 5))`
- Without drift: if release is within 20 of press or below
  `min(30, press / 2)`, use `max(5, press - min(50, press / 2))`.
- RT keys use the no-drift release rule. RT sensitivity floor for drift `n`:
  `min(150, ceil((n + 15) / 5) * 5)`.
- Actuation clamp `10..340`; RT press/lift clamp `5..250`; deadzone `0..100`.
- Wobble/rest scan: sample live travel for 3 s, skip keys that were touched
  (≥ 1.00 mm), store the worst rest peak per key. A key is risky when rest
  drift approaches its actuation point or its release/RT margins.

The app must **not** silently rewrite release points at startup. It reports
risky keys, and writes only when the user presses “Fix risky keys”, after making
an initial backup. This is a deliberate difference from x68's automatic repair
on startup.

## 10. Backups and write gate

Before the first real mutation in a process:

1. Read a full snapshot: firmware, profile, all six tables, keymap, Fn layer,
   all 8 macros, lighting, polling rate, all 126 colors.
2. Save it as `backups/initial_backup_<YYYYMMDD_HHMMSS>.json`.
3. Only then send a mutating report.

If the snapshot or backup fails, the write is refused. Dry-run writes never
reach this gate. A manually requested restore makes a fresh `backup_*` file
before changing anything. Snapshots do not include any firmware/DFU operation.

## 11. Conflicts and `--dry-run`

The official Havit driver's exact process names are not published. Conflict
detection is therefore a configurable heuristic over running process names,
with defaults such as `havit`, `gamenote`, `kb900`, `magic eagle`,
`rongyuan`, `x68`, `halljoy`, and `hallforge`. A detected process produces a
warning; it never kills the process and never writes to it. The user can
configure additional name fragments in the app settings.

`--probe` and `--map-keys` are read-only with respect to the keyboard.
`--dry-run` works with every mode and UI write action: frames are fully formed,
checksummed, hex-logged and then discarded instead of being sent.

## 12. Source map

- `.refs/x68-control/server.py` — frame/checksum (`35-39`), HID open
  (`42-57`), transfer (`71-109`), table read/write (`119-147`), keymap/Fn
  (`150-159`, `221-238`), macros (`162-210`), lighting (`241-321`), polling
  (`347-349`), snapshot/backup (`352-382`), health (`385-412`, `1341-1413`),
  live travel (`955-972`).
- `.refs/x68-control/static/app.js` — 66-key geometry (`4-14`), actions and
  media/extra names (`552-559`), effect list (`590`), mouse macro codes
  (`424-425`), health UI semantics (`69-86`).
- `.refs/fun60-custom-firmware/firmware/common/vendor_proto.c` and
  `vendor_proto.h` — checksum, opcode families and per-key magnetism commands.
- `.refs/fun60-custom-firmware/tools/fun60_rgb.py` — 56-byte picture pages and
  lighting frame layout.
- `.refs/hallforge/src/HallForge.Protocol.RongYuan/RongYuanClient.cs` — robust
  RongYuan read/write and polling patterns.
- `.refs/hallforge/src/HallForge.Protocol.RongYuan/Lighting.cs` — Bit8 LED
  checksum and effect encoding.
- `.refs/HallJoy/src/HallJoyRust/src/rongyuan.rs` — 65-byte report shape,
  checksum, snapshot-tail behavior.
- `.refs/HallJoy/src/HallJoyRust/src/windows_hid_io.rs` — Rust HID I/O patterns.
- Official product page:
  <https://havitsmart.com/products/kb900l-magnetic-switch-mechanical-keyboard/>
  (67 keys, 0.1–3.5 mm, 8000 Hz, 328 × 113 × 40 mm).
