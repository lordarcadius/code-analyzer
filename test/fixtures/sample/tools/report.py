"""Prints a short report."""

import sys


def main(args):
    # HACK: the first argument is the title
    title = args[0] if args else "Report"
    for line in sys.stdin:
        if line.strip() and not line.startswith("#"):
            print(f"{title}: {line.strip()}")


if __name__ == "__main__":
    main(sys.argv[1:])
