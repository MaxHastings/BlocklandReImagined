"""Test local release gating without dispatching a workflow or pushing a tag."""
import contextlib
import io
import json
from pathlib import Path
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import release


class ReleaseCoordinatorTests(unittest.TestCase):
    def test_only_a_passing_publication_attempt_pushes_a_tag(self):
        for gate_code, check_only in [(1, False), (0, True), (0, False)]:
            with self.subTest(gate_code=gate_code, check_only=check_only):
                flags = ['--check-only'] if check_only else []
                calls = []
                def gate(*_args, **_kwargs):
                    calls.append('gate')
                    return SimpleNamespace(returncode=gate_code)
                with patch('sys.argv', ['release.py', 'v1.2.3', '--branch', 'candidate', *flags]), \
                     patch('release.gate.main_checkout', return_value=Path('.')), \
                     patch('release.preflight', return_value='exact-sha'), patch('release.subprocess.run', side_effect=gate), \
                     patch('release.run'), patch('release.output', return_value='main'), \
                     patch('release.refresh_content') as refresh, \
                     patch('release.publish', side_effect=lambda *_: calls.append('push tag')) as publish, \
                     patch('release.watch_publish', side_effect=lambda *_: calls.append('watch')) as watch, \
                     contextlib.redirect_stdout(io.StringIO()):
                    if gate_code:
                        with self.assertRaises(SystemExit):
                            release.main()
                    else:
                        release.main()
                refresh.assert_called_once_with('exact-sha', Path('.'), False, upload=not check_only)
                if not gate_code and not check_only:
                    self.assertEqual(calls, ['gate', 'push tag', 'watch'])
                    publish.assert_called_once_with('v1.2.3', 'exact-sha', Path('.'))
                    watch.assert_called_once_with('v1.2.3', 'exact-sha', Path('.'))
                else:
                    self.assertEqual(calls, ['gate'])
                    publish.assert_not_called()
                    watch.assert_not_called()

    def test_watches_only_the_exact_release_tag_and_commit(self):
        def entry(id_, version, sha):
            return dict(databaseId=id_, headBranch=version, headSha=sha, url=str(id_))
        decoys = [entry(2, 'v1.2.2', 'exact'), entry(3, 'v1.2.3', 'other')]
        with patch('release.output', side_effect=map(json.dumps, [
            decoys, [*decoys, entry(4, 'v1.2.3', 'exact')],
        ])), patch('release.run') as run, patch('release.time.sleep'):
            release.watch_publish('v1.2.3', 'exact', Path('.'))
        run.assert_called_once_with('gh', 'run', 'watch', '4', '--exit-status', '--interval', '30', cwd=Path('.'))
