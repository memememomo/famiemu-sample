#!/usr/bin/env python3
"""APU diagnostic CSV を分析し、各チャンネルの状態とミュート理由を集計する"""
import csv
import sys
from collections import Counter, defaultdict

def main():
    path = sys.argv[1] if len(sys.argv) > 1 else "/tmp/apu_diag.csv"

    channels = defaultdict(lambda: {
        "total": 0,
        "active": 0,       # digital_level > 0
        "enabled": 0,
        "mute_reasons": Counter(),
        "active_timers": [],
        "muted_timers": [],
    })

    with open(path) as f:
        reader = csv.DictReader(f)
        for row in reader:
            ch = row["ch"]
            info = channels[ch]
            info["total"] += 1
            enabled = row["enabled"] == "1"
            level = int(row["level"])
            timer = int(row["timer"])
            mute = row["mute_reason"].strip()

            if enabled:
                info["enabled"] += 1
            if level > 0:
                info["active"] += 1
                info["active_timers"].append(timer)
            if mute:
                info["mute_reasons"][mute] += 1
                if enabled:
                    info["muted_timers"].append(timer)

    for ch_name in ["P1", "P2", "Tri", "Noi", "DMC"]:
        info = channels[ch_name]
        total = info["total"]
        if total == 0:
            continue
        enabled_pct = info["enabled"] / total * 100
        active_pct = info["active"] / total * 100

        print(f"\n=== {ch_name} ===")
        print(f"  frames total:   {total}")
        print(f"  enabled frames: {info['enabled']} ({enabled_pct:.1f}%)")
        print(f"  active frames:  {info['active']} ({active_pct:.1f}%)")

        if info["mute_reasons"]:
            print("  mute reasons:")
            for reason, count in info["mute_reasons"].most_common():
                pct = count / total * 100
                print(f"    {reason}: {count} ({pct:.1f}%)")

        if info["muted_timers"]:
            timers = info["muted_timers"]
            lo, hi = min(timers), max(timers)
            unique = sorted(set(timers))
            sample = unique[:10]
            print(f"  muted-while-enabled timer range: {lo}..{hi}")
            print(f"    sample values: {sample}")

        if info["active_timers"]:
            timers = info["active_timers"]
            lo, hi = min(timers), max(timers)
            print(f"  active timer range: {lo}..{hi}")

    # Pulse 用: target_period > 0x7FF でミュートされたケースの詳細
    for ch_name in ["P1", "P2"]:
        muted_by_target = [
            r for r in channels[ch_name].get("mute_reasons", Counter())
            if "target" in r
        ]
        if muted_by_target:
            print(f"\n*** WARNING: {ch_name} has target>7FF mutes ***")
            for r in muted_by_target:
                print(f"    {r}: {channels[ch_name]['mute_reasons'][r]} frames")

if __name__ == "__main__":
    main()
