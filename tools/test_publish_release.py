#!/usr/bin/env python3
"""Release publishing checks, without GitHub: run choice and cross-platform content."""
import json
import pathlib
import re
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import zipfile
import publish_release
import sync_release_record

PACKS = {'base/map-bundle-017', 'base/weapons/pack'}


def manifest(version, content_root, files):
    return {'version': version, 'content_config': f'{content_root}/packages.json',
            'files': [{'path': f'{content_root}/{path}', 'bytes': 1, 'sha256': sha} for path, sha in files.items()]}


BASE = {'base/map-bundle-017/a.json': 'aa', 'base/weapons/pack/b.bin': 'bb'}


class CompareTests(unittest.TestCase):
    def manifests(self, mac=None, linux=None, version='v1'):
        return {'windows': manifest('v1', 'content', {**BASE, 'packages.json': 'w', 'addons/x/p.json': '1'}),
                'macos': manifest(version, 'BlocklandReImagined.app/Contents/Resources/content',
                                  mac if mac is not None else {**BASE, 'packages.json': 'm'}),
                'linux': manifest('v1', 'content', linux if linux is not None else BASE)}

    def test_same_base_content_on_every_platform(self):
        self.assertEqual(publish_release.compare_platforms(self.manifests(), 'v1', PACKS), [])

    def test_wrong_version(self):
        problems = publish_release.compare_platforms(self.manifests(version='v0'), 'v1', PACKS)
        self.assertEqual(len(problems), 1)
        self.assertIn("macos zip is version 'v0'", problems[0])

    def test_changed_missing_and_extra_files(self):
        problems = publish_release.compare_platforms(
            self.manifests(mac={'base/map-bundle-017/a.json': 'zz', 'base/weapons/pack/b.bin': 'bb'},
                           linux={'base/map-bundle-017/a.json': 'aa', 'base/weapons/pack/c.bin': 'cc'}), 'v1', PACKS)
        self.assertEqual(problems, [
            'macos differs in 1 base content file(s) against Windows, first base/map-bundle-017/a.json',
            'linux lacks 1 base content file(s) against Windows, first base/weapons/pack/b.bin',
            'linux adds 1 base content file(s) against Windows, first base/weapons/pack/c.bin'])

    def test_files_outside_the_base_packs_are_not_compared(self):
        files = publish_release.base_pack_files(self.manifests()['windows'], PACKS)
        self.assertEqual(files, BASE)

    def test_a_pack_dir_matches_whole_prefixes_only(self):
        """'base/map-bundle-017' must not sweep in 'base/map-bundle-017-extra'."""
        man = manifest('v1', 'content', {**BASE, 'base/map-bundle-017-extra/b.json': 'bb',
                                         'base/other/c.json': 'cc', 'addons/x/p.json': '1'})
        files = publish_release.base_pack_files(man, {'base/map-bundle-017'})
        self.assertEqual(files, {'base/map-bundle-017/a.json': 'aa'})


class RunTests(unittest.TestCase):
    def test_newest_successful_run_at_the_commit_with_every_zip(self):
        names = set(publish_release.artifact_names('v1').values())
        runs = [{'id': 1, 'head_sha': 'abc', 'conclusion': 'success', 'created_at': '2026-10-12T01'},
                {'id': 2, 'head_sha': 'abc', 'conclusion': 'success', 'created_at': '2026-10-12T03'},
                {'id': 3, 'head_sha': 'abc', 'conclusion': 'failure', 'created_at': '2026-10-12T04'},
                {'id': 4, 'head_sha': 'def', 'conclusion': 'success', 'created_at': '2026-10-12T05'}]
        artifacts = {1: [{'name': n} for n in names],
                     2: [{'name': n, 'expired': n == 'mac-release'} for n in names]}
        self.assertEqual(publish_release.pick_run(runs, lambda i: artifacts.get(i, []), 'v1', 'abc'), 1)
        self.assertIsNone(publish_release.pick_run(runs, lambda i: artifacts.get(i, []), 'v2', 'abc'))

    def test_windows_artifact_carries_the_version(self):
        self.assertEqual(publish_release.artifact_names('v0.2.11')['windows'], 'BlocklandReImagined-v0.2.11-windows')


class ProvenanceTests(unittest.TestCase):
    def test_explicit_run_must_match_commit_and_workflow(self):
        sha='a'*40
        with patch('publish_release.gh_json', side_effect=[{'head_sha':sha,'workflow_id':10},{'id':10}]):
            publish_release.verify_run('owner/game',123,sha)
        for info in ({'head_sha':'b'*40,'workflow_id':10},{'head_sha':sha,'workflow_id':11}):
            with self.subTest(info=info), patch('publish_release.gh_json',side_effect=[info,{'id':10}]), self.assertRaises(SystemExit):
                publish_release.verify_run('owner/game',123,sha)

    def test_tag_must_resolve_to_exact_commit(self):
        sha='a'*40
        for objects in ([{'object':{'type':'commit','sha':sha}}],
                        [{'object':{'type':'tag','sha':'c'*40}},{'object':{'type':'commit','sha':sha}}]):
            with patch('publish_release.gh_json',side_effect=objects):
                publish_release.verify_release_tag('owner/game','v1',sha)
        with patch('publish_release.gh_json',return_value={'object':{'type':'commit','sha':'b'*40}}), self.assertRaises(SystemExit):
            publish_release.verify_release_tag('owner/game','v1',sha)

    def test_staging_does_not_erase_existing_output_directory(self):
        with tempfile.TemporaryDirectory() as temp:
            out=pathlib.Path(temp)
            sentinel=out/'unrelated.txt'
            sentinel.write_text('keep me',encoding='utf-8')
            with patch('sys.argv',['publish_release.py','--version','v1','--sha','a'*40,'--run','42','--out',str(out)]), \
                 patch('publish_release.repository',return_value='owner/game'), \
                 patch('publish_release.verify_run'),patch('publish_release.verify_release_tag'), \
                 patch('publish_release.existing_release',return_value=None),patch('publish_release.gh'), \
                 self.assertRaises(SystemExit):
                publish_release.main()
            self.assertEqual(sentinel.read_text(encoding='utf-8'),'keep me')
            self.assertEqual(list(out.iterdir()),[sentinel])


class ZipTests(unittest.TestCase):
    def test_reads_the_one_release_folder(self):
        with tempfile.TemporaryDirectory() as temp:
            path = pathlib.Path(temp) / 'r.zip'
            with zipfile.ZipFile(path, 'w') as archive:
                archive.writestr('Game-v1-linux/MANIFEST.json', '﻿' + json.dumps({'version': 'v1'}))
                archive.writestr('Game-v1-linux/bri-client', b'')
            self.assertEqual(publish_release.read_manifest(path), ('Game-v1-linux', {'version': 'v1'}))
            with zipfile.ZipFile(path, 'a') as archive:
                archive.writestr('stray.txt', b'')
            with self.assertRaises(SystemExit):
                publish_release.read_manifest(path)


class NotesTests(unittest.TestCase):
    def test_release_notes_go_above_the_download_instructions(self):
        with tempfile.TemporaryDirectory() as temp:
            notes = pathlib.Path(temp) / 'v1.md'
            notes.write_text('## What changed\n', encoding='utf-8')
            text = publish_release.notes_text('v1', notes)
            self.assertTrue(text.startswith('## What changed\n\n**Windows:**'))
            self.assertTrue(publish_release.notes_text('v1', pathlib.Path(temp) / 'none.md').startswith('**Windows:**'))


class ReleaseRecordTests(unittest.TestCase):
    def test_record_resolves_the_public_tag_and_preserves_editorial_status(self):
        repo = 'owner/game'
        sha = 'a' * 40
        latest = {'tag_name': 'v1.0.0', 'published_at': '2026-11-23T22:36:19Z',
                  'draft': False, 'prerelease': False, 'assets': [{'name': 'SHA256SUMS'}]}
        with patch('sync_release_record.gh_json', side_effect=[latest, {'sha': sha}]) as api:
            version, record = sync_release_record.release_record(repo)
        self.assertEqual(version, 'v1.0.0')
        self.assertEqual([call.args for call in api.call_args_list], [
            ('api', 'repos/owner/game/releases/latest'),
            ('api', 'repos/owner/game/commits/v1.0.0'),
        ])
        self.assertIn(f'https://github.com/{repo}/commit/{sha}', record)
        self.assertIn('https://github.com/owner/game/releases/download/v1.0.0/SHA256SUMS', record)
        start, end = sync_release_record.START, sync_release_record.END
        status = f'# Status\n\n{start}Earlier release\n{end}\n\nManual decisions\n'
        updated = sync_release_record.replace_record(status, record)
        self.assertEqual(updated, f'# Status\n\n{start}{record}{end}\n\nManual decisions\n')
        self.assertEqual(sync_release_record.replace_record(updated, record), updated)

    def test_record_refuses_missing_or_reversed_markers(self):
        with self.assertRaises(ValueError):
            sync_release_record.replace_record('# Status', 'Release\n')
        start, end = sync_release_record.START, sync_release_record.END
        with self.assertRaises(ValueError):
            sync_release_record.replace_record(f'{end}\n{start}', 'Release\n')

    def test_record_validation_accepts_only_the_pinned_generated_block(self):
        original = f'# Status\n{sync_release_record.START}Old\n{sync_release_record.END}\nManual notes\n'
        record = 'New release\n'
        expected = sync_release_record.replace_record(original, record)
        for parent, paths, after in [
            ('base', 'docs/STATUS.md', expected),
            ('other', 'docs/STATUS.md', expected),
            ('base', 'docs/STATUS.md\nother.py', expected),
            ('base', 'docs/STATUS.md', expected.replace('Manual notes', 'Swapped notes')),
            ('base', 'docs/STATUS.md', expected.replace('New release', 'Wrong release')),
        ]:
            with self.subTest(parent=parent, paths=paths, after=after):
                with patch('sync_release_record.git', side_effect=[parent, 'tip base', paths]), patch(
                    'sync_release_record.subprocess.check_output', side_effect=[original, after],
                ):
                    if (parent, paths, after) == ('base', 'docs/STATUS.md', expected):
                        sync_release_record.validate_commit('base', record)
                    else:
                        with self.assertRaises(ValueError):
                            sync_release_record.validate_commit('base', record)


class ContentFetchTests(unittest.TestCase):
    def test_release_workflows_set_up_python_before_fetching_the_content(self):
        workflows = pathlib.Path(__file__).resolve().parents[1] / '.github/workflows'
        for name in ['release.yml', 'mac-release-asset.yml', 'linux-release-asset.yml']:
            with self.subTest(workflow=name):
                text = (workflows / name).read_text(encoding='utf-8')
                # The content carries the release's Add-Ons; nothing but
                # ci_content.py fetches them, and it needs only Python.
                self.assertNotIn('addon_bundle', text)
                fetch = text.index('- name: Fetch the generated v20 content')
                self.assertLess(text.index('- uses: actions/setup-python@'), fetch)
                version = re.search(r"python-version:\s*['\"]?(\d+)\.(\d+)", text[:fetch])
                self.assertIsNotNone(version)
                self.assertGreaterEqual(tuple(map(int, version.groups())), (3, 11))


if __name__ == '__main__':
    unittest.main()
