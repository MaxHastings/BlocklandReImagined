#!/usr/bin/env python3
"""One command from a gate-ready branch to a published release, on the PC.

    python tools/release.py v0.2.11 --branch claude/v0211-integration-ab12cd
    python tools/release.py v0.2.11 --branch <branch> --check-only   run the local gate, no hosted build or publish

It does, in this order, and stops at the first failure with what failed:

  1. Refresh content for the release commit: the main checkout checks out the
     branch's head (detached), `tools/bootstrap.py` rebuilds only the packs
     whose importer inputs changed, then `tools/ci_content.py upload` when a
     pack changed — the content carries the release's Add-Ons too, so it is
     the one thing uploads. The gate then tests the content that ships.
  2. Run `tools/gate.py` on the release commit first. A failed gate or a
     check-only run never starts GitHub builds.
  3. Push that exact commit to main (the push hook reuses the gate's pass),
     tag it and push the tag. The single release workflow builds, verifies
     and publishes all three packages.
  4. Put the main checkout back on main, wait for the tag's release run and
     print the release link. A failed build leaves the tag but no release.

Before it starts: the branch must contain origin/main and the main checkout
must have no tracked changes. Each step prints its minutes, so the next
release's timeline is in the log. See docs/release-builds.md.
"""
import argparse
import json
import pathlib
import re
import subprocess
import sys
import time

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import gate  # noqa: E402

STARTED = time.time()
VERSION = re.compile(r'(?:v[0-9]+\.[0-9]+\.[0-9]+(?:[-._][A-Za-z0-9._-]+)?|[0-9]{4}-[0-9]{2}-[0-9]{2}-[A-Za-z0-9._-]+)')


class ReleaseError(Exception):
    pass


def say(message):
    print(f'[release {(time.time() - STARTED) / 60:5.1f} min] {message}', flush=True)


def run(*command, cwd=None):
    say('$ ' + ' '.join(str(part) for part in command))
    if subprocess.run([str(part) for part in command], cwd=cwd).returncode != 0:
        raise ReleaseError(f"{' '.join(str(part) for part in command)} failed")


def output(*command, cwd=None):
    result = subprocess.run([str(part) for part in command], cwd=cwd, capture_output=True, text=True,
                            encoding='utf-8', errors='replace')
    if result.returncode != 0:
        raise ReleaseError(f"{' '.join(str(part) for part in command)} failed: {result.stderr.strip()}")
    return result.stdout.strip()


def preflight(version, branch, checkout):
    output('gh', 'auth', 'status')
    run('git', 'fetch', '-q', 'origin', 'main', branch, '--tags', cwd=checkout)
    if subprocess.run(['git', 'rev-parse', '-q', '--verify', f'refs/tags/{version}'], cwd=checkout,
                      capture_output=True).returncode == 0:
        raise ReleaseError(f'tag {version} already exists; pick a new version')
    sha = output('git', 'rev-parse', f'refs/remotes/origin/{branch}', cwd=checkout)
    if subprocess.run(['git', 'merge-base', '--is-ancestor', 'refs/remotes/origin/main', sha],
                      cwd=checkout).returncode != 0:
        raise ReleaseError(f'origin/{branch} ({sha[:9]}) does not contain origin/main; merge main into it first')
    if output('git', 'status', '--porcelain', '--untracked-files=no', cwd=checkout):
        raise ReleaseError(f'{checkout} has uncommitted changes; the content refresh checks out the release commit there')
    return sha


def refresh_content(sha, checkout, force_upload, *, upload=True):
    content = checkout / 'content'
    # The Add-Ons ship from the content, so an Add-On added, replaced or
    # removed under addons/ is a content change the upload must see.
    before = gate.content_fingerprint(content, include_addons=True)
    run('git', 'checkout', '-q', '--detach', sha, cwd=checkout)
    run(sys.executable, checkout / 'tools' / 'bootstrap.py', cwd=checkout)
    packs_changed = gate.content_fingerprint(content, include_addons=True) != before
    if not upload:
        say('check only: generated content stays local')
    elif packs_changed or force_upload:
        run(sys.executable, checkout / 'tools' / 'ci_content.py', 'upload', cwd=checkout)
    else:
        say('no content pack changed; the uploaded content stays')


def publish(version, sha, checkout):
    run('git', 'push', 'origin', f'{sha}:refs/heads/main', cwd=checkout)
    run('git', 'tag', version, sha, cwd=checkout)
    run('git', 'push', 'origin', f'refs/tags/{version}', cwd=checkout)


def watch_publish(version, sha, checkout):
    for _ in range(30):
        time.sleep(5)
        runs = json.loads(output('gh', 'run', 'list', '--workflow', 'release.yml', '--branch', version,
                                 '--event', 'push', '--limit', '10',
                                 '--json', 'databaseId,headBranch,headSha,url', cwd=checkout))
        for entry in runs:
            if entry['headBranch'] == version and entry['headSha'] == sha:
                say(f"building and publishing: {entry['url']}")
                run('gh', 'run', 'watch', str(entry['databaseId']), '--exit-status', '--interval', '30', cwd=checkout)
                return
    raise ReleaseError('the exact release tag run did not appear; check the Actions tab')


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('version', help='the release version and tag, such as v0.2.11')
    parser.add_argument('--branch', required=True, help='the gate-ready branch on origin, whose head is released')
    parser.add_argument('--check-only', action='store_true',
                        help='refresh content and run the local gate, but do not build on GitHub, tag or publish')
    parser.add_argument('--skip-refresh', action='store_true',
                        help='leave content/ and the uploads as they are (they already match this commit)')
    parser.add_argument('--upload', action='store_true', help='upload the content even if unchanged')
    args = parser.parse_args()
    if len(args.version) > 64 or not VERSION.fullmatch(args.version):
        parser.error('use a version tag like v0.5.2 or a date tag like 2026-12-19-a1')
    checkout = gate.main_checkout()
    phases = []

    def phase(name, action):
        started = time.time()
        result = action()
        phases.append((name, time.time() - started))
        say(f'{name}: done in {(time.time() - started) / 60:.1f} min')
        return result

    try:
        sha = phase('preflight', lambda: preflight(args.version, args.branch, checkout))
        say(f'releasing {args.version} from origin/{args.branch} at {sha[:9]}')
        if not args.skip_refresh:
            phase('content refresh', lambda: refresh_content(sha, checkout, args.upload, upload=not args.check_only))
        passed = phase('gate', lambda: subprocess.run([sys.executable, checkout / 'tools' / 'gate.py', '--full', sha],
                                                      cwd=checkout).returncode == 0)
        if not passed:
            raise ReleaseError(f'the gate failed on {sha[:9]}; the log path is printed above. Nothing was pushed.')
        if args.check_only:
            say('check only: local gate passed; no hosted build, tag or publication')
            return
        phase('push main and tag', lambda: publish(args.version, sha, checkout))
        phase('back to main', lambda: (run('git', 'checkout', '-q', 'main', cwd=checkout),
                                       run('git', 'merge', '-q', '--ff-only', 'origin/main', cwd=checkout)))
        phase('publish', lambda: watch_publish(args.version, sha, checkout))
        say('release: ' + output('gh', 'release', 'view', args.version, '--json', 'url', '-q', '.url', cwd=checkout))
    except (ReleaseError, gate.GateError) as error:
        say(f'STOPPED: {error}')
        if output('git', 'rev-parse', '--abbrev-ref', 'HEAD', cwd=checkout) == 'HEAD':
            say(f'{checkout} is left on the release commit with its refreshed content; '
                'rerun this command after the fix, or `git checkout main` there.')
        sys.exit(1)
    finally:
        for name, seconds in phases:
            print(f'  {name:<22} {seconds / 60:5.1f} min')
        print(f'  {"total":<22} {(time.time() - STARTED) / 60:5.1f} min')


if __name__ == '__main__':
    main()
