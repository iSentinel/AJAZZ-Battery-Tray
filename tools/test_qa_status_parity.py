"""Require shared status rules and an unchanged checkout for QA PASS."""

import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from export_offline_qa_catalog import verify_status
from run_offline_qa import create_run, qa_passed, run_qa

SOURCE = {'dirty': False, 'commit': 'a' * 40, 'tree': 'b' * 40}
COUNTS = {'tests': 1, 'failures': 0, 'errors': 0, 'skipped': 0}
AUDIT = {'status': 'PASS', 'findings': [], 'new': [], 'resolved': []}
STEP = {'status': 'PASS', 'exit_code': 0, 'command': ['fixture']}


class QaStatusParityTests(unittest.TestCase):
    """Exercise producer and verifier against the same observations."""

    def test_shared_audit_and_exit_contract(self) -> None:
        """Both sides reject contradictory PASS and malformed audit evidence."""
        with patch('run_offline_qa.source_context', return_value=SOURCE):
            self.assertTrue(qa_passed(SOURCE, COUNTS, AUDIT, [STEP]))
            verify_status({'status': 'PASS', 'tests': COUNTS, 'steps': [STEP]}, COUNTS, AUDIT)
            for audit in ({**AUDIT, key: ['drift']} for key in ('findings', 'new', 'resolved')):
                with self.assertRaises(ValueError):
                    qa_passed(SOURCE, COUNTS, audit, [STEP])
                with self.assertRaises(ValueError):
                    verify_status({'status': 'PASS', 'tests': COUNTS, 'steps': [STEP]}, COUNTS, audit)
            for code in (1, True, None):
                bad = {**STEP, 'exit_code': code}
                with self.assertRaises(ValueError):
                    qa_passed(SOURCE, COUNTS, AUDIT, [bad])
                with self.assertRaises(ValueError):
                    verify_status({'status': 'PASS', 'tests': COUNTS, 'steps': [bad]}, COUNTS, AUDIT)

    def test_source_changed_at_completion(self) -> None:
        """Refuse clean-to-dirty or revision changes after successful tests."""
        for changed in ({**SOURCE, 'dirty': True}, {**SOURCE, 'commit': 'c' * 40},
                        {**SOURCE, 'tree': 'd' * 40}):
            with patch('run_offline_qa.source_context', return_value=changed):
                self.assertFalse(qa_passed(SOURCE, COUNTS, AUDIT, [STEP]))

    def test_producer_retains_failed_status(self) -> None:
        """Publish a failed summary, not PASS, for otherwise green evidence."""
        for audit, current in (({**AUDIT, 'findings': ['drift']}, SOURCE),
                               (AUDIT, {**SOURCE, 'dirty': True})):
            with tempfile.TemporaryDirectory() as tmp:
                directory = create_run(Path(tmp))
                (directory / 'code-audit.json').write_text(json.dumps(audit))
                (directory / 'python-results.xml').write_bytes(b'fixture')
                with patch('run_offline_qa.source_context', side_effect=[SOURCE, current]), patch(
                        'run_offline_qa.CLI', []), patch('run_offline_qa.run_step',
                        side_effect=lambda *args: {**STEP, 'command': ['fixture']}), patch(
                        'run_offline_qa.junit_counts', return_value=COUNTS):
                    self.assertEqual(run_qa(directory), 1)
                summary = json.loads((directory / 'summary.json').read_bytes())
                self.assertEqual(summary['status'], 'FAIL')
                self.assertTrue((directory / 'manifest.json').exists())


if __name__ == '__main__':
    unittest.main()
