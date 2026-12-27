"""Validation shared by the offline event compiler and independent verifier."""
import os
import stat
import tempfile
from pathlib import Path

SCRIPT_LIMIT=8<<20
ARCHIVE_ENTRIES=65536
TOTAL_SCRIPT_LIMIT=64<<20


def require(condition, message):
    if not condition:
        raise ValueError(message)


def bounded(stream, limit):
    data=stream.read(limit+1)
    require(len(data)<=limit, f"input exceeds {limit} bytes")
    return data


def read_file(path, limit):
    meta=path.stat()
    require(stat.S_ISREG(meta.st_mode) and meta.st_size<=limit, f"{path}: not a regular file within {limit} bytes")
    with path.open("rb") as stream:
        return bounded(stream, limit)


def read_member(archive, info):
    require(not info.is_dir() and info.file_size<=SCRIPT_LIMIT, f"invalid/oversized archive member {info.filename}")
    with archive.open(info) as stream:
        return bounded(stream, SCRIPT_LIMIT)


def linked(path):
    try:
        meta=path.lstat()
    except FileNotFoundError:
        return False
    return stat.S_ISLNK(meta.st_mode) or bool(getattr(meta,"st_file_attributes",0)&0x400)


def destination(path, protected):
    require(not linked(path), f"linked output: {path}")
    resolved=path.resolve()
    for source in protected:
        require(not resolved.is_relative_to(source.resolve()), f"output must stay outside read-only input: {source}")
    return resolved


def replace_text(path, text):
    # An existing generated report may be a hard link to a source file.
    # Replace its name atomically; never open it for truncation.
    stage=None
    try:
        with tempfile.NamedTemporaryFile(mode="w", encoding="utf-8", dir=path.parent, delete=False) as f:
            stage=Path(f.name)
            f.write(text)
        os.replace(stage,path)
    finally:
        if stage is not None and stage.exists():
            stage.unlink()
