"""Regression tests for the fixes from the 14 December 2026 review.

Every test uses fake devices, so nothing is sent to real hardware.
"""

import contextlib
import io
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from ajazz_linux import (battery_stats, cli, daemon, device_info, dock,
                         hidraw, mouse_settings, protocol, screen)

# A mouse plugged in with a cable and the 8K dock, as hidraw sees them.
CABLE = hidraw.HidrawDevice(Path("/fake/hidraw1"), 2, 0x4026)
DOCK = hidraw.HidrawDevice(Path("/fake/hidraw0"), 2,
                           protocol.DOCK_PRODUCT_ID)


class ClockOnlyOnDockTests(unittest.TestCase):
    """The clock message goes to the dock and never to the mouse."""

    def test_sync_clock_refuses_the_cable(self):
        with mock.patch.object(dock, "FeatureChannel") as channel:
            self.assertFalse(dock.sync_clock(CABLE))
        channel.assert_not_called()

    def test_daemon_syncs_only_the_dock(self):
        reading = protocol.BatteryResult(52, "fake")
        with mock.patch.object(hidraw, "find_docks",
                               return_value=[CABLE, DOCK]), \
                mock.patch.object(dock, "read_battery",
                                  return_value=reading), \
                mock.patch.object(dock, "sync_clock") as clock:
            daemon.poll_once(daemon.DaemonSettings(),
                             daemon.ClockSchedule(300))
        clock.assert_called_once_with(DOCK)

    def test_cli_syncs_only_the_dock(self):
        with mock.patch.object(screen, "screen_docks",
                               return_value=[DOCK]), \
                mock.patch.object(dock, "sync_clock",
                                  return_value=True) as clock:
            self.assertEqual(cli.cmd_sync_time(None), 0)
        clock.assert_called_once_with(DOCK)


class BatteryReplyTests(unittest.TestCase):
    """Broken long replies must not look like a fresh charge."""

    def test_keyboard_slot_is_not_a_mouse_charge(self):
        frame = bytes.fromhex("05 00 00 53 01 00 01 01 00 00")
        self.assertIsNone(protocol.parse_battery_reply(frame).percent)

    def test_broken_flag_does_not_wake_a_sleeping_mouse(self):
        for index in (1, 4, 5, 6, 7, 9):
            frame = bytearray.fromhex("00 00 00 63 01 01 01 02 00 00")
            frame[index] = 0xFF
            with self.subTest(byte=index):
                result = protocol.parse_battery_reply(bytes(frame))
                self.assertIsNone(result.percent)

    def test_bad_last_value_is_not_shown(self):
        frame = bytes.fromhex("00 00 00 ff 01 01 01 02 00 00")
        result = protocol.parse_battery_reply(frame)
        self.assertIsNone(result.last_known)
        self.assertNotIn("255%", result.reason)


class InfoReplyTests(unittest.TestCase):
    """A repeated question or a cut answer is not a settings answer."""

    def test_request_echo_is_refused(self):
        for command in protocol.INFO_COMMANDS:
            echo = protocol.build_info_request(command)
            with self.subTest(command=hex(command)):
                answer = device_info.parse_info_reply(command, echo)
                self.assertIsNone(answer.text)

    def test_one_byte_status_does_not_crash(self):
        channel = mock.Mock()
        channel.read.return_value = bytes(1)
        with mock.patch.object(device_info.time, "sleep"):
            self.assertFalse(device_info._wait_dock_ready(channel))


class SettingTargetTests(unittest.TestCase):
    """Mouse settings are changed only when the target is clear."""

    def test_two_devices_give_no_target(self):
        with mock.patch.object(hidraw, "find_docks",
                               return_value=[DOCK, CABLE]):
            self.assertIsNone(mouse_settings.find_mouse())

    def test_one_device_is_the_target(self):
        with mock.patch.object(hidraw, "find_docks", return_value=[DOCK]):
            self.assertEqual(mouse_settings.find_mouse(), DOCK)


class OptionCheckTests(unittest.TestCase):
    """Wrong times are refused before anything is sent."""

    def test_bad_intervals_are_refused(self):
        parser = cli.build_parser()
        for option in ("--interval", "--clock-interval"):
            for value in ("0", "-1", "nan", "inf", "3e10"):
                with self.subTest(option=option, value=value), \
                        contextlib.redirect_stderr(io.StringIO()), \
                        self.assertRaises(SystemExit):
                    parser.parse_args(["daemon", option, value])

    def test_good_interval_is_kept(self):
        args = cli.build_parser().parse_args(["tray", "--interval", "1.5"])
        self.assertEqual(args.interval, 1.5)

    def test_bad_screen_duration_sends_nothing(self):
        args = cli.build_parser().parse_args(
            ["screen", "--text", "A", "--for", "-1"])
        with mock.patch.object(screen, "screen_docks") as scan:
            self.assertEqual(cli.cmd_screen(args), 1)
        scan.assert_not_called()


class HistoryFileTests(unittest.TestCase):
    """Damaged lines in the history file are skipped."""

    def test_bad_percent_and_bad_text_are_skipped(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "history.csv"
            path.write_bytes(b"time,device,percent\n"
                             b"2026-12-10 01:01:01,x,55\n"
                             b"2026-12-10 01:01:02,x,255\n"
                             b"2026-12-10 01:01:03,\xff,40\n")
            points = battery_stats.read_history(path)
        self.assertEqual([point.percent for point in points], [55])


if __name__ == "__main__":
    unittest.main()
