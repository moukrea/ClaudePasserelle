#!/usr/bin/env bash
set -euo pipefail
mkdir -p app/db app/web
cat > app/db/rows.py <<'PY'
def fetch_rows(table):
    return [f"{table}:{i}" for i in range(3)]


def fetch_rows_count(table):
    return len(fetch_rows(table))
PY
cat > app/web/views.py <<'PY'
from app.db.rows import fetch_rows


def index():
    return fetch_rows("users")
PY
cat > app/report.py <<'PY'
from app.db.rows import fetch_rows, fetch_rows_count


def report():
    return fetch_rows("orders"), fetch_rows_count("orders")
PY
