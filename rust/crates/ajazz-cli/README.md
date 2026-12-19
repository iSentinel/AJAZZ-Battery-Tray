# ajazz (offline command line tool)

Status: EXPERIMENT. The tool decodes battery replies that were saved
earlier, for example from a diagnostics log. It **never opens a device and
never sends anything**, so it is safe to run on any computer.
Commands that talk to a device (`list`, `battery`) are planned for a later,
separately reviewed step.

## Build and run

From the `rust/` folder:

```sh
cargo run -p ajazz-cli -- --help
cargo run -p ajazz-cli -- decode --device apex 05 00 00 49
```

To get a stand-alone program: `cargo build -p ajazz-cli --release`, then
use `target/release/ajazz` (`ajazz.exe` on Windows).

## Commands

| Command | What it does |
| --- | --- |
| `ajazz decode --device <DEVICE> <HEX BYTES...>` | Decode one reply, e.g. `05 00 00 49`. Spaces between bytes are optional. |
| `ajazz replay --device <DEVICE> <FILE \| ->` | Decode one reply per line from a file, or from standard input with `-`. Empty lines and lines starting with `#` are skipped. |
| `ajazz --help`, `ajazz --version` | Show help or version. |

Devices: `apex` (AJAZZ APEX receiver, feature report 05) and `aula-l99`
(AULA L99 2.4 GHz dongle).

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Every reply gave a trusted battery value. |
| 1 | Wrong arguments, unreadable file, bad hex text, or no replies in the input. |
| 2 | At least one reply gave no trusted battery value. |
| 3 | The result could not be written (closed pipe, full disk). The report may be missing or incomplete. |

Errors go to standard error; results go to standard output. Reply bytes
must be ASCII hex digits only: signs such as `+9` or prefixes such as
`0x` are refused with exit code 1.

## Example

```text
$ cat saved.txt
# replies copied from a log
05 00 00 64
05 00 00 53 01 00 01 01 00 00
$ ajazz replay --device apex saved.txt
line 2: battery 100% (legacy reply)
line 3: not trusted: old rules read 83%, but the reply failed the F7 checks
$ echo $?
2
```

The output is plain text for people and may change between versions;
a stable machine-readable (JSON) form is not part of this step.
