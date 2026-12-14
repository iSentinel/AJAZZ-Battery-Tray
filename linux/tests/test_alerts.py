"""Tests for low-battery and lost-connection messages."""

import unittest

from ajazz_linux.alerts import AlertTracker
from ajazz_linux import i18n
from ajazz_linux.daemon import Reading

# Expected texts below are English, whatever the system language.
i18n.set_language("en")

MOUSE = "2.4 GHz /dev/hidraw3"


def fresh(percent: int) -> list[Reading]:
    """One fresh dock reading."""
    return [Reading(MOUSE, percent)]


class LowBatteryTests(unittest.TestCase):
    """Each level warns once; charging resets the warnings."""

    def test_levels_warn_once(self):
        tracker = AlertTracker()
        said = [tracker.check(fresh(p)) for p in (60, 50, 49, 24, 24, 9)]
        self.assertEqual(said, [
            [], [f"{MOUSE}: battery low (50%)"], [],
            [f"{MOUSE}: battery low (24%)"], [],
            [f"{MOUSE}: battery low (9%)"],
        ])

    def test_first_reading_already_low_warns_once(self):
        tracker = AlertTracker()
        self.assertEqual(len(tracker.check(fresh(8))), 1)
        self.assertEqual(tracker.check(fresh(30)), [])

    def test_charging_resets(self):
        tracker = AlertTracker()
        tracker.check(fresh(25))
        self.assertEqual(tracker.check(fresh(28)), [])
        # 25 + 5 or more: the mouse was charged, no message.
        self.assertEqual(tracker.check(fresh(31)), [])
        self.assertEqual(len(tracker.check(fresh(25))), 1)

    def test_no_repeats_around_a_level(self):
        tracker = AlertTracker()
        said = [tracker.check(fresh(p)) for p in (50, 51, 50, 52, 49)]
        self.assertEqual(sum(len(item) for item in said), 1)


class ConnectionTests(unittest.TestCase):
    """Only a real loss of answers is reported, not sleep."""

    def test_sleep_is_not_a_loss(self):
        tracker = AlertTracker()
        tracker.check(fresh(90))
        asleep = [Reading(MOUSE, None, "asleep", last_known=90)]
        self.assertEqual(tracker.check(asleep), [])

    def test_loss_and_unplug_are_reported_once(self):
        tracker = AlertTracker()
        tracker.check(fresh(90))
        lost = tracker.check([Reading(MOUSE, None, "no answer")])
        self.assertEqual(lost, [f"{MOUSE}: connection lost"])
        self.assertEqual(tracker.check([]), [])
        tracker.check(fresh(90))
        self.assertEqual(tracker.check([]), [f"{MOUSE}: connection lost"])


class FullyChargedTests(unittest.TestCase):
    """One message when the charge comes back to 100%."""

    def test_message_once_after_charging(self):
        tracker = AlertTracker()
        said = [tracker.check(fresh(p)) for p in (100, 99, 100, 100, 50, 100)]
        full = [f"{MOUSE}: fully charged (100%)"]
        self.assertEqual(said, [[], [], full, [],
                                [f"{MOUSE}: battery low (50%)"], full])


if __name__ == "__main__":
    unittest.main()
