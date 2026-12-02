#!/usr/bin/env bash
set -euo pipefail
cat > shapes.py <<'PY'
def area_rectangle(width, height):
    # The area of a rectangle.
    result = width * height
    return result


def area_square(side):
    # The area of a square.
    result = side + side
    return result


def perimeter_square(side):
    # The perimeter of a square.
    result = side + side + side + side
    return result


def double(side):
    # Twice the side.
    result = side + side
    return result
PY
