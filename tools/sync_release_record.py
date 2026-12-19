#!/usr/bin/env python3
"""Record GitHub's latest public release on main with a scoped fast-forward."""

import argparse
from pathlib import Path
import re
import subprocess
from urllib.parse import quote

from publish_release import gh_json, repository


STATUS = Path('docs/STATUS.md')
START = '<!-- latest-release:start -->\n'
END = '<!-- latest-release:end -->'


def release_record(repo):
    release = gh_json('api', f'repos/{repo}/releases/latest')
    version = release['tag_name']
    date = release['published_at']
    if (release['draft'] or release['prerelease']
            or not re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9._-]{0,63}', version)
            or not re.fullmatch(r'\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ', date or '')):
        raise ValueError('GitHub returned invalid latest release metadata')
    tag = quote(version, safe='')
    sha = gh_json('api', f'repos/{repo}/commits/{tag}')['sha']
    if not re.fullmatch(r'[0-9a-f]{40}', sha):
        raise ValueError(f'GitHub returned an invalid commit for {version}')
    url = f'https://github.com/{repo}'
    lines = [
        f'Published release [{version}]({url}/releases/tag/{tag})',
        f'on {date} from [`{sha}`]({url}/commit/{sha}).',
    ]
    if any(asset['name'] == 'SHA256SUMS' for asset in release['assets']):
        lines.append(f'[Release checksums]({url}/releases/download/{tag}/SHA256SUMS).')
    return version, '\n'.join(lines) + '\n'


def replace_record(status, record):
    if status.count(START) != 1 or status.count(END) != 1:
        raise ValueError('Expected one latest-release block in docs/STATUS.md')
    before, remaining = status.split(START)
    if END not in remaining:
        raise ValueError('Latest-release markers are in the wrong order')
    _, after = remaining.split(END)
    return before + START + record + END + after


def git(*args):
    return subprocess.check_output(['git', *args], text=True).strip()


def validate_commit(base, record):
    if (git('rev-parse', 'HEAD^') != base
            or len(git('rev-list', '--parents', '-n', '1', 'HEAD').split()) != 2
            or git('diff', '--name-only', base, 'HEAD') != STATUS.as_posix()):
        raise ValueError('A release record commit may only update docs/STATUS.md')
    before = subprocess.check_output(['git', 'show', f'{base}:{STATUS.as_posix()}'], text=True)
    after = subprocess.check_output(['git', 'show', f'HEAD:{STATUS.as_posix()}'], text=True)
    if after != replace_record(before, record):
        raise ValueError('A release record commit may only change the generated block')


def sync(repo):
    if git('status', '--porcelain'):
        raise ValueError('Release record sync needs a clean workflow checkout')
    for _ in range(3):
        git('fetch', 'origin', 'main')
        base = git('rev-parse', 'origin/main')
        git('checkout', '--detach', base)
        version, record = release_record(repo)
        previous = STATUS.read_text(encoding='utf-8')
        updated = replace_record(previous, record)
        if previous == updated:
            print(f'main already records {version}')
            return

        STATUS.write_text(updated, encoding='utf-8', newline='\n')
        git('add', '--', STATUS.as_posix())
        git('commit', '-m', f'Record published release {version}')
        sha = git('rev-parse', 'HEAD')
        validate_commit(base, record)
        if release_record(repo) != (version, record):
            print('Latest release changed during validation. Refreshing the record.')
            continue
        if subprocess.run(['git', 'push', 'origin', 'HEAD:refs/heads/main']).returncode == 0:
            print(f'main now records {version} at {sha}')
            return
        git('fetch', 'origin', 'main')
        if git('rev-parse', 'origin/main') == base:
            raise RuntimeError('GitHub rejected the validated release record commit')
        print('main advanced during validation. Rebuilding the record from the new tip.')
    raise RuntimeError('main or the latest release kept changing during record sync')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true', help='compare local status with GitHub without writing')
    args = parser.parse_args()
    if args.check:
        version, record = release_record(repository())
        status = STATUS.read_text(encoding='utf-8')
        if status != replace_record(status, record):
            raise SystemExit(f'{STATUS} needs to be updated to {version}')
        print(f'{STATUS} records {version}')
    else:
        sync(repository())


if __name__ == '__main__':
    main()
