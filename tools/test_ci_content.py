#!/usr/bin/env python3
"""Content snapshot integrity and private-upload regressions, without game assets."""
import hashlib
import json
import pathlib
import os
import subprocess
import tempfile
import unittest
import zipfile
from unittest.mock import patch
import ci_content


class SnapshotTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = pathlib.Path(self.temp.name)
        self.archive = self.root / 'ci-content.zip'

    def snapshot(self, data=b'authored', extra=None, omit=False):
        info = {'schema_version': 1, 'packs': ['changed-name'], 'files': {
            'changed-name/manifest.json': hashlib.sha256(b'authored').hexdigest()}}
        with zipfile.ZipFile(self.archive, 'w') as out:
            out.writestr('ci-content.json', json.dumps(info))
            if not omit:
                out.writestr('changed-name/manifest.json', data)
            if extra:
                out.writestr(extra, b'unlisted')

    def test_round_trip_and_changed_folder_name(self):
        self.snapshot()
        self.assertEqual(ci_content.verify(self.archive)['packs'], ['changed-name'])
        ci_content.extract(self.archive, self.root / 'extracted')
        self.assertEqual((self.root / 'extracted/changed-name/manifest.json').read_bytes(), b'authored')

    def test_same_folder_changed_bytes(self):
        self.snapshot(data=b'obsolete')
        with self.assertRaisesRegex(SystemExit, 'changed or damaged'):
            ci_content.verify(self.archive)

    def test_missing_file(self):
        self.snapshot(omit=True)
        with self.assertRaisesRegex(SystemExit, 'file manifest'):
            ci_content.verify(self.archive)

    def test_unlisted_file(self):
        self.snapshot(extra='changed-name/stale.json')
        with self.assertRaisesRegex(SystemExit, 'file manifest'):
            ci_content.verify(self.archive)

    def test_unsafe_member_before_extraction(self):
        for name in ['../escape', '/absolute', 'C:/escape', r'..\escape']:
            self.snapshot(extra=name)
            with self.assertRaisesRegex(SystemExit, 'unsafe path'):
                ci_content.verify(self.archive)

    def test_pack_hashes_archived_bytes(self):
        content = self.root / 'content'
        (content / 'renamed').mkdir(parents=True)
        (content / 'renamed/file').write_bytes(b'fixture')
        (content / 'packages.json').write_text(json.dumps({'schema_version': 1, 'packages': [{'dir': 'renamed'}]}))
        ci_content.pack(content, self.archive)
        info = ci_content.verify(self.archive)
        self.assertEqual(info['files']['renamed/file'], hashlib.sha256(b'fixture').hexdigest())
        self.assertIn('packages.json', info['files'])

    def test_packs_every_addon_folder_and_the_disabled_list(self):
        content = self.root / 'content'
        (content / 'renamed').mkdir(parents=True)
        (content / 'renamed/file').write_bytes(b'fixture')
        # An Add-On listed inside its own folder (its content/ or server/
        # side) and one only discovered: both travel whole.
        (content / 'addons' / 'listed' / 'content').mkdir(parents=True)
        (content / 'addons' / 'listed' / 'content' / 'package.json').write_text('{}')
        (content / 'addons' / 'listed' / 'server').mkdir()
        (content / 'addons' / 'listed' / 'server' / 'package.json').write_text('{}')
        (content / 'addons' / 'discovered').mkdir()
        (content / 'addons' / 'discovered' / 'package.json').write_text('{}')
        (content / 'packages.json').write_text(json.dumps({'schema_version': 1, 'packages': [
            {'dir': 'renamed'}, {'dir': 'addons/listed/content'}]}))
        (content / 'packages-disabled.json').write_text(json.dumps({'schema_version': 1, 'packages': [
            {'dir': 'addons/discovered'}]}))
        ci_content.pack(content, self.archive)
        info = ci_content.verify(self.archive)
        self.assertEqual(info['packs'], ['renamed', 'addons/discovered', 'addons/listed'])
        for name in ('addons/listed/content/package.json', 'addons/listed/server/package.json',
                     'addons/discovered/package.json', 'packages-disabled.json'):
            self.assertIn(name, info['files'])

    def test_refuses_environments_built_without_steam(self):
        content = self.root / 'content'
        (content / 'env').mkdir(parents=True)
        (content / 'packages.json').write_text(json.dumps({'schema_version': 1, 'packages': [
            {'dir': 'env', 'role': 'environments'}]}))
        manifest = content / 'env/environments.json'
        manifest.write_text(json.dumps({'schema_version': 1, 'skies': [], 'grounds': [], 'waters': []}))
        with self.assertRaisesRegex(SystemExit, '--steam'):
            ci_content.pack(content, self.archive)
        manifest.write_text(json.dumps({'schema_version': 1, 'skies': [{'id': 'sunset'}]}))
        ci_content.pack(content, self.archive)

    def test_alias_and_nonportable_file_paths(self):
        for name in ['changed-name/Manifest.JSON', 'changed-name/./other',
                     'changed-name/other.', 'changed-name/NUL.txt',
                     'changed-name/a?b']:
            self.snapshot(extra=name)
            with self.assertRaisesRegex(SystemExit, 'unsafe path|duplicate or aliased'):
                ci_content.verify(self.archive)

    def test_explicit_directory_archive_extracts(self):
        with zipfile.ZipFile(self.archive, 'w') as archive:
            archive.writestr('dir/', b'')
            archive.writestr('dir/file', b'present')
        ci_content.extract(self.archive, self.root / 'extracted')
        self.assertEqual((self.root / 'extracted/dir/file').read_bytes(), b'present')

    def test_pack_rejects_nested_directory_link_before_reading(self):
        content = self.root / 'content'
        (content / 'pack').mkdir(parents=True)
        outside = self.root / 'outside'
        outside.mkdir()
        (outside / 'private-fixture').write_bytes(b'not part of content')
        (content / 'packages.json').write_text(json.dumps({'schema_version': 1,
                                                          'packages': [{'dir': 'pack'}]}))
        link = content / 'pack' / 'linked'
        if os.name == 'nt':
            # A junction is available without the symlink creation privilege.
            subprocess.run(['powershell', '-NoProfile', '-Command',
                            "New-Item -ItemType Junction -Path $env:BRI_TEST_LINK -Target $env:BRI_TEST_TARGET | Out-Null"],
                           env=dict(os.environ, BRI_TEST_LINK=str(link), BRI_TEST_TARGET=str(outside)), check=True)
        else:
            link.symlink_to(outside, target_is_directory=True)
        with self.assertRaisesRegex(SystemExit, 'may not contain links'):
            ci_content.pack(content, self.archive)
        self.assertFalse(self.archive.exists())
        self.assertEqual((outside / 'private-fixture').read_bytes(), b'not part of content')

    def test_refuses_published_release_without_uploading(self):
        with patch('ci_content.shutil.which', return_value='gh'), patch('ci_content.subprocess.run') as run:
            run.return_value.returncode = 0
            run.return_value.stdout = '{"isDraft": false}'
            with self.assertRaisesRegex(SystemExit, 'published'):
                ci_content.upload(self.archive)
            self.assertEqual(run.call_count, 1)


if __name__ == '__main__':
    unittest.main()
