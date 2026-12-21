"""Summarize sampled driver decisions from private rotation probe logs.

Run python tools/analyze_driver.py LOG [LOG ...]. Emits one JSON record per
driver per race. Counts are samples, not ticks. A crossing verdict describes
a prediction. Only the host summary can certify a finish.
"""
import argparse
import json
import math
from collections import Counter, defaultdict
from pathlib import Path


def read_race(path):
    frames = defaultdict(list)
    summary = None
    with path.open(encoding="utf-8-sig") as stream:
        for line in stream:
            if line.startswith("SUMMARY "):
                if summary is not None:
                    raise ValueError(f"{path}: expected one race per log")
                summary = json.loads(line[8:])
            elif line.startswith("F"):
                tick, _, payload = line.partition(" ")
                phase, _, rows = payload.partition(" ")
                if tick[1:].isdigit() and phase == "racing":
                    for row in json.loads(rows):
                        frames[str(row["id"])].append((int(tick[1:]), row))
    if not summary:
        raise ValueError(f"{path}: incomplete race log")
    for owner, driver in summary["drivers"].items():
        yield {
            "log": str(path),
            "course": summary["course"],
            "result": summary["result"],
            "full_grid": summary["starters"] == summary["requested"],
            "winner": summary.get("winner_name"),
            "round_seconds": summary.get("seconds"),
            "driver": driver["name"],
            "progress": [driver["max_sec"], driver["total"]],
            **measure(frames[owner]),
        }


def measure(frames):
    inputs, refusals, obstacles = Counter(), Counter(), Counter()
    flights = []
    last = airborne = None
    reversals = overturned = 0
    for tick, row in frames:
        control = row.get("drive")
        if not control or row.get("xyz") is None or not row.get("live"):
            last = airborne = None
            continue
        pedal = "brake" if control["brake"] else "power" if control["throttle"] else "coast"
        inputs[pedal] += 1
        if control.get("obstacle"):
            obstacles[row["sec"]] += 1
        reason = control.get("crossing")
        if reason and reason not in ("land", "airborne"):
            refusals[row["sec"], reason] += 1
        x, _, z, _ = row["rotation"]
        overturned += int(1 - 2 * (x*x + z*z) < 0)
        if last and last["seat"] == row["seat"]:
            reversals += int(last["steer"] * row["steer"] < 0)
            if last["on"] and not row["on"] and last.get("launch"):
                airborne = (tick, last)
            if airborne and row["on"]:
                start, takeoff = airborne
                a, b = takeoff["launch"], takeoff["target"]
                dx, dz = b[0] - a[0], b[2] - a[2]
                length = math.hypot(dx, dz)
                px, _, pz = row["xyz"]
                flights.append({
                    "section": takeoff["sec"],
                    "last_ground_speed": round(takeoff["speed"], 2),
                    "sampled_air_seconds": round((tick - start) / 120, 3),
                    "contact_lateral_offset": round(abs(dx*(pz-a[2]) - dz*(px-a[0])) / length, 2)
                    if length else None,
                })
                airborne = None
        else:
            airborne = None
        last = row
    return {
        "control_samples": dict(inputs),
        "steer_sign_changes": reversals,
        "inverted_samples": overturned,
        "obstacle_samples_by_section": obstacles.most_common(),
        "refusals": [[sec, reason, count] for (sec, reason), count in refusals.most_common()],
        "observed_jump_contacts": flights,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("logs", nargs="+", type=Path)
    for log in parser.parse_args().logs:
        for record in read_race(log):
            print(json.dumps(record, allow_nan=False))
