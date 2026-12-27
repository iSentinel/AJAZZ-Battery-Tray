"""Command line interface: ``ajazz-linux <command> [options]``.

Run ``ajazz-linux --help`` or ``ajazz-linux <command> --help`` to see
every option with an explanation.
"""

import argparse
import json
import sys
import time

from loguru import logger

from ajazz_linux import (config, daemon, device_info, dock, hidraw,
                         mouse_settings, protocol, screen, system_stats)

DESCRIPTION = """\
Battery monitor and clock sync for AJAZZ mice with the 8K dock
(USB 3151:5007) on Linux. Works over the 2.4 GHz dock and reads
Bluetooth battery levels published by BlueZ.
"""

EPILOG = """\
examples:
  ajazz-linux list                     show the dock interfaces found
  ajazz-linux battery                  read battery through the dock
  ajazz-linux battery --bluetooth AJ   also show Bluetooth devices named *AJ*
  ajazz-linux battery --json           the same values as JSON
  ajazz-linux sync-time                set the dock screen clock now
  ajazz-linux info --raw               firmware, options, DPI (read only)
  ajazz-linux screen --fill            test: colored rectangle on the dock
  ajazz-linux screen --text "90%"      show text on the dock screen
  ajazz-linux screen --text "CI OK" --for 60   show text for a minute
  ajazz-linux screen --image logo.png  show a picture on the dock screen
  ajazz-linux screen --stats           processor, memory, temperature
  ajazz-linux screen --clock           back to the dock's date and time
  ajazz-linux mouse --rate 1000        set the polling rate (writes!)
  ajazz-linux mouse --dpi 800,1600 --stage 1   set DPI stages (writes!)
  ajazz-linux daemon --interval 60     keep checking in the background
  ajazz-linux tray --bluetooth AJ159   tray icon with dock and BT battery
  ajazz-linux app                      application window (chart, dock, mouse)
"""


def _add_bluetooth_option(parser: argparse.ArgumentParser) -> None:
    """Add the shared ``--bluetooth [NAME]`` and ``--aula-l99`` options."""
    parser.add_argument(
        "--bluetooth", metavar="NAME", nargs="?", const="", default=None,
        help="also read Bluetooth batteries; NAME keeps only devices "
             "whose name contains it (all devices if NAME is omitted)",
    )
    parser.add_argument(
        "--aula-l99", action="store_true",
        help="also read the AULA L99 keyboard battery through its "
             "2.4 GHz dongle (USB 05AC:024F); can also be turned on "
             "in the application window",
    )


def _wants_l99(args: argparse.Namespace) -> bool:
    """True when the L99 reading is asked for by option or setting."""
    return args.aula_l99 or config.load().aula_l99


def build_parser() -> argparse.ArgumentParser:
    """Create the argument parser with all commands and options."""
    parser = argparse.ArgumentParser(
        prog="ajazz-linux", description=DESCRIPTION, epilog=EPILOG,
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    parser.add_argument("-v", "--verbose", action="store_true",
                        help="show detailed (debug) messages")
    parser.add_argument("--log-file", metavar="PATH",
                        help="also write messages to this file")
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("list", help="list dock interfaces found")
    battery = commands.add_parser("battery", help="read battery level once")
    _add_bluetooth_option(battery)
    battery.add_argument(
        "--json", action="store_true",
        help="print the values as JSON (fields: label, percent, "
             "detail, last_known) for scripts and status bars")
    commands.add_parser("sync-time", help="set the dock clock to local time")
    info = commands.add_parser(
        "info", help="read identity, firmware, mouse options and DPI "
                     "(read only, changes nothing)")
    info.add_argument("--raw", action="store_true",
                      help="also print every answer as hex bytes")
    _add_screen_parser(commands)
    _add_mouse_parser(commands)
    _add_loop_options(commands.add_parser(
        "daemon", help="check battery and sync the clock periodically"))
    _add_loop_options(commands.add_parser(
        "tray", help="show the battery as a tray icon (needs PyQt6)"))
    app = commands.add_parser(
        "app", help="open the application window: battery chart, dock "
                    "screen, mouse information (needs PyQt6)")
    _add_bluetooth_option(app)
    return parser


def _add_mouse_parser(commands: argparse._SubParsersAction) -> None:
    """Add the ``mouse`` command (writes settings to the mouse)."""
    parser = commands.add_parser(
        "mouse", help="change mouse settings: polling rate, DPI stages, "
                      "factory reset (writes to the mouse)")
    what = parser.add_mutually_exclusive_group(required=True)
    rates = sorted(protocol.RATE_CODES.values())
    what.add_argument("--rate", type=int, choices=rates, metavar="HZ",
                      help=f"polling rate, one of {rates}")
    what.add_argument("--dpi", metavar="LIST",
                      help="DPI of each stage, e.g. 400,800,1600,3200")
    what.add_argument("--reset", action="store_true",
                      help="restore factory settings (like 'Reset' in "
                           "the official program)")
    parser.add_argument("--stage", type=int, default=1,
                        help="with --dpi: stage to use now, from 1 "
                             "(default: 1)")


def _add_screen_parser(commands: argparse._SubParsersAction) -> None:
    """Add the ``screen`` command and its options."""
    parser = commands.add_parser(
        "screen", help="draw on the dock screen or bring back its clock "
                       "(changes what the dock shows)")
    what = parser.add_mutually_exclusive_group(required=True)
    what.add_argument("--text", help="letters, digits and . : - + / %% ! "
                                     "°; \\n starts a new line")
    what.add_argument("--image", metavar="FILE",
                      help="picture file (PNG, JPEG...), shrunk to fit "
                           "(needs PyQt6)")
    what.add_argument("--stats", action="store_true",
                      help="processor load, memory use and temperature")
    what.add_argument("--fill", action="store_true",
                      help="draw a solid rectangle (simple test)")
    what.add_argument("--clock", action="store_true",
                      help="drop the picture and show the dock's date "
                           "and time again (official 'Clear Screen')")
    what.add_argument("--clear", action="store_true",
                      help="upload an all-black picture (the screen "
                           "stays black; use --clock to undo)")
    _add_screen_layout_options(parser)


def _add_screen_layout_options(parser: argparse.ArgumentParser) -> None:
    """Add position, size, color and timing options of ``screen``."""
    for name, default, text in (
            ("--top", None, "first screen row (default: centered)"),
            ("--left", None, "first screen column (default: centered)"),
            ("--width", 55, "rectangle width for --fill (default: 55)"),
            ("--height", 51, "rectangle height for --fill (default: 51)"),
            ("--scale", None, "size of one font dot in pixels "
                              "(default: 4, or 2 for --stats)")):
        parser.add_argument(name, type=int, default=default, help=text)
    parser.add_argument("--for", dest="seconds", type=int, metavar="SECONDS",
                        help="show it this long, then bring back the "
                             "clock (default: keep it)")
    parser.add_argument("--color", default="00FF00",
                        help="RRGGBB color (default: 00FF00)")
    parser.add_argument("--background", default="000000",
                        help="RRGGBB background (default: 000000)")


# Longest wait the Qt tray timer can hold (2^31 - 1 ms, in seconds).
MAX_LOOP_INTERVAL = 2147483


def _interval(text: str) -> float:
    """Check a ``--interval`` / ``--clock-interval`` value.

    Zero, negative numbers, NaN, infinity and values longer than the
    tray timer can wait are refused before anything is sent.
    """
    value = float(text)
    if not 1 <= value <= MAX_LOOP_INTERVAL:
        raise argparse.ArgumentTypeError(
            f"expected 1..{MAX_LOOP_INTERVAL} seconds")
    return value


def _add_loop_options(parser: argparse.ArgumentParser) -> None:
    """Add options shared by the ``daemon`` and ``tray`` commands."""
    parser.add_argument("--interval", type=_interval, default=60.0,
                        help="seconds between battery checks (default: 60)")
    parser.add_argument("--clock-interval", type=_interval, default=300.0,
                        help="seconds between clock updates (default: 300)")
    parser.add_argument("--no-clock", action="store_true",
                        help="never change the dock clock")
    parser.add_argument("--no-dock-charge", action="store_true",
                        help="never show a low charge on the dock screen "
                             "(normally: below 10%% always, 10-25%% for a "
                             "minute every 10 minutes)")
    _add_bluetooth_option(parser)


def _loop_settings(args: argparse.Namespace) -> daemon.DaemonSettings:
    """Turn ``daemon``/``tray`` options into settings for the loop."""
    return daemon.DaemonSettings(
        poll_interval=args.interval,
        clock_interval=args.clock_interval,
        sync_clock=not args.no_clock,
        bluetooth_name=args.bluetooth,
        dock_charge=config.load().dock_charge and not args.no_dock_charge,
        block_charge_display=args.no_dock_charge,
        aula_l99=_wants_l99(args),
    )


def setup_logging(verbose: bool, log_file: str | None) -> None:
    """Send log messages to the terminal and, optionally, to a file."""
    logger.remove()
    level = "DEBUG" if verbose else "INFO"
    logger.add(sys.stderr, level=level,
               format="{time:HH:mm:ss} | {level: <7} | {message}")
    if log_file:
        logger.add(log_file, level=level, rotation="1 MB", retention=3)


def _no_dock_message() -> int:
    """Explain what to check when no dock is visible; return exit code 1."""
    logger.error("Dock not found. Is it plugged in? Is the udev rule "
                 "installed (see README)?")
    return 1


def cmd_list(_args: argparse.Namespace) -> int:
    """Print every dock interface found."""
    docks = hidraw.find_docks()
    for device in docks:
        print(f"{device.node}  interface {device.interface}")
    return 0 if docks else _no_dock_message()


def _reading_text(item: daemon.Reading) -> str:
    """One readable line for a battery value."""
    if item.percent is not None:
        value = f"{item.percent}%"
    elif item.last_known is not None:
        value = f"asleep, last {item.last_known}%"
    else:
        value = "unknown"
    return f"{item.label}: {value} ({item.detail})"


def cmd_battery(args: argparse.Namespace) -> int:
    """Print battery levels from the dock and, if asked, Bluetooth."""
    settings = daemon.DaemonSettings(sync_clock=False,
                                     bluetooth_name=args.bluetooth,
                                     aula_l99=_wants_l99(args))
    readings = daemon.poll_once(settings, daemon.ClockSchedule(0))
    if args.json:
        print(json.dumps([item.to_dict() for item in readings], indent=2))
    else:
        for item in readings:
            print(_reading_text(item))
    if not readings and args.bluetooth is None and not settings.aula_l99:
        return _no_dock_message()
    return 0


def cmd_sync_time(_args: argparse.Namespace) -> int:
    """Set the clock on every dock found."""
    docks = screen.screen_docks()
    if not docks:
        return _no_dock_message()
    results = [dock.sync_clock(device) for device in docks]
    return 0 if all(results) else 1


def cmd_info(args: argparse.Namespace) -> int:
    """Print the read-only device information of every dock found."""
    docks = hidraw.find_docks()
    if not docks:
        return _no_dock_message()
    for device in docks:
        print(f"{device.node}:")
        for answer in device_info.read_info(device):
            name = protocol.INFO_COMMANDS[answer.command]
            print(f"  {name}: {answer.text or answer.reason}")
            if args.raw:
                print(f"    {answer.raw.hex(' ')}")
    return 0


def _picture(args: argparse.Namespace) -> tuple[int, int, bytes]:
    """Build the picture asked for on the command line."""
    if args.fill:
        pixels = screen.rgb565(args.color) * (args.width * args.height)
        return args.width, args.height, pixels
    if args.image:
        from ajazz_linux import image  # needs PyQt6, loaded only here
        return image.load_picture(args.image)
    if args.stats:
        text, scale = system_stats.stats_text(), args.scale or 2
    else:
        text, scale = args.text.replace("\\n", "\n"), args.scale or 4
    return screen.render_text(text, scale, args.color, args.background)


def _screen_messages(args: argparse.Namespace) -> list[bytes]:
    """Return the upload messages for the ``screen`` options."""
    if args.clear:
        return screen.build_clear_messages()
    width, height, pixels = _picture(args)
    if args.top is None and args.left is None:
        return screen.build_centered(width, height, pixels)
    return screen.build_messages(args.top or 0, args.left or 0,
                                 width, height, pixels)


def cmd_screen(args: argparse.Namespace) -> int:
    """Send a picture (or the "back to the clock" message) to every dock."""
    if args.seconds is not None and not 1 <= args.seconds <= 86400:
        logger.error("--for must be between 1 and 86400 seconds")
        return 1
    if not screen.screen_docks():
        return _no_dock_message()
    if args.clock:
        return 0 if screen.clock_everywhere() else 1
    try:
        messages = _screen_messages(args)
    except (ValueError, ImportError) as error:
        logger.error("Cannot draw this: {}", error)
        return 1
    if not protocol.is_approved_request(messages[0]):
        logger.error("The picture does not fit on the screen")
        return 1
    if not screen.show_everywhere(messages):
        return 1
    if args.seconds is not None:
        time.sleep(args.seconds)
        return 0 if screen.clock_everywhere() else 1
    return 0


def cmd_mouse(args: argparse.Namespace) -> int:
    """Change one mouse setting and check that the mouse kept it."""
    device = mouse_settings.find_mouse()
    if device is None:
        if not hidraw.find_docks():
            return _no_dock_message()
        # More than one device: we do not guess which one to change.
        logger.error("Setting changes require one unambiguous device.")
        return 1
    if args.reset:
        return 0 if mouse_settings.factory_reset(device) else 1
    if args.rate is not None:
        return 0 if mouse_settings.set_rate(device, args.rate) else 1
    try:
        values = mouse_settings.parse_dpi_list(args.dpi)
    except ValueError as error:
        logger.error("Wrong --dpi: {}", error)
        return 1
    if not 1 <= args.stage <= len(values):
        logger.error("--stage must be 1 to {}", len(values))
        return 1
    ok = mouse_settings.set_dpi(device, values, args.stage - 1)
    return 0 if ok else 1


def cmd_daemon(args: argparse.Namespace) -> int:
    """Start the background loop with the options given."""
    daemon.run(_loop_settings(args))
    return 0


def cmd_app(args: argparse.Namespace) -> int:
    """Open the application window without the tray icon."""
    try:
        from ajazz_linux import app
    except ImportError as error:
        logger.error("The window needs PyQt6 ({}). Install it with "
                     "'sudo apt install python3-pyqt6'.", error)
        return 1
    settings = daemon.DaemonSettings(sync_clock=False, dock_charge=False,
                                     bluetooth_name=args.bluetooth,
                                     aula_l99=_wants_l99(args))
    return app.run(settings)


def cmd_tray(args: argparse.Namespace) -> int:
    """Start the tray icon (PyQt6 is loaded only for this command)."""
    try:
        from ajazz_linux import tray
    except ImportError as error:
        logger.error("Tray needs PyQt6 ({}). Install it with "
                     "'sudo apt install python3-pyqt6'.", error)
        return 1
    return tray.run(_loop_settings(args))


COMMANDS = {
    "list": cmd_list,
    "battery": cmd_battery,
    "sync-time": cmd_sync_time,
    "info": cmd_info,
    "screen": cmd_screen,
    "mouse": cmd_mouse,
    "daemon": cmd_daemon,
    "tray": cmd_tray,
    "app": cmd_app,
}


def main(argv: list[str] | None = None) -> int:
    """Entry point: parse options, set up logging, run the command."""
    args = build_parser().parse_args(argv)
    setup_logging(args.verbose, args.log_file)
    return COMMANDS[args.command](args)
