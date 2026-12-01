"""Load the repo's .env (gitignored) into os.environ without overriding variables already set.
Format: KEY=value lines; blank lines and # comments ignored; optional surrounding quotes stripped."""
import os
SKILL = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(SKILL)))   # repo root (holds .env)

def load_env(path=os.path.join(ROOT, '.env')):
    if not os.path.exists(path):
        return
    for line in open(path, encoding='utf-8'):
        line = line.strip()
        if not line or line.startswith('#') or '=' not in line:
            continue
        key, value = line.split('=', 1)
        key = key.strip().removeprefix('export ').strip()
        value = value.strip().strip('"').strip("'")
        if key and key not in os.environ:
            os.environ[key] = value
