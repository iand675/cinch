"""Isolate the incremental cost of named allocation frames on the copies loop."""

import argparse
import json
from pathlib import Path

from measure_ownership import measure


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("plain", type=Path)
    parser.add_argument("named", type=Path)
    parser.add_argument("--runs", type=int, default=31)
    args = parser.parse_args()
    variants = {"plain": args.plain, "named": args.named}
    cases = {
        label + suffix: (exe, ["copies"], heap)
        for label, exe in variants.items()
        for suffix, heap in [("", "off"), ("_sampled", "65536")]
    }
    print(json.dumps(measure(cases, args.runs), indent=2))


if __name__ == "__main__":
    main()
