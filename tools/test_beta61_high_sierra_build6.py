"""Keep legacy build number and source identity bound to a candidate."""

from pathlib import Path
import unittest

WORKFLOW = Path(__file__).resolve().parents[1] / (
    '.github/workflows/test-beta61-high-sierra-build6.yml')


class HighSierraBuild6Tests(unittest.TestCase):
    """Check workflow source contracts, not native execution."""

    def test_source_and_version(self) -> None:
        """Require the exact source and the next legacy bundle number."""
        text = WORKFLOW.read_text()
        for value in ('ref: 6d2226ddbe079a94f08ab3e0c0d72c1784bace9d',
                      '5171ca0a8b2075f78db74884d79b80ac9d1cecf9',
                      'persist-credentials: false',
                      'AJAZZ_HIGHSIERRA_BUILD_NUMBER=6 bash',
                      'CFBundleVersion raw -o -',
                      '"$APP/Contents/Info.plist")" = 6'):
            self.assertIn(value, text)

    def test_native_checks_and_no_release(self) -> None:
        """Retain legacy qualification and do not publish a release."""
        text = WORKFLOW.read_text()
        for value in ('runs-on: macos-15-intel', 'LSMinimumSystemVersion',
                      'verify_apple_group_catalog.py', 'check_apple_io_lease.py',
                      'measure_apple_worker.py', '--self-test-watchdog',
                      'codesign --verify --strict', 'shasum -a 256 -c',
                      'name: AJAZZBatteryTray-HighSierra-Intel-build6'):
            self.assertIn(value, text)
        for forbidden in ('gh release create', 'gh release upload',
                          'contents: write', 'git tag', 'git push'):
            self.assertNotIn(forbidden, text)


if __name__ == '__main__':
    unittest.main()
