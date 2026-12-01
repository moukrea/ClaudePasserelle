"""Fetch Artificial Analysis language-model data through the official API.

The key comes from the environment variable named in config/aa.json (api.env_var), which
tools/env.py loads from the repo's gitignored .env. The key is never printed.
  python3 -I tools/fetch_aa_api.py          # free endpoint
  python3 -I tools/fetch_aa_api.py --pro    # commercial endpoint (needs a Pro key)
Writes the raw answer to work/research/aa_api.json. Its schema is not mapped into the ranking
yet: inspect it first (which index version, which fields), then decide with the user.
"""
import json, os, sys, urllib.request, urllib.error
# Layout: this script lives in <repo>/.claude/skills/update-model-ranking/tools/. SKILL is the skill
# directory (tools/, config/, template/, reports/, work/); the repo root keeps only .env and data/state.json.
REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))   # = SKILL
sys.path.insert(0, os.path.join(REPO, 'tools'))
from env import load_env
load_env()
api = json.load(open(os.path.join(REPO, 'config', 'aa.json')))['api']
key = os.environ.get(api['env_var'])
if not key:
    raise SystemExit('No %s in the environment or in .env (copy .env.example to .env and fill it in).' % api['env_var'])
url = api['pro_endpoint'] if '--pro' in sys.argv else api['free_endpoint']
def get(page):
    req = urllib.request.Request('%s?page=%d' % (url, page), headers={api['header']: key, 'User-Agent': 'model-ranking refresh'})
    try:
        r = urllib.request.urlopen(req, timeout=120)
        return json.loads(r.read()), r.headers.get('X-RateLimit-Remaining')
    except urllib.error.HTTPError as e:
        raise SystemExit('HTTP %d from %s: %s' % (e.code, url, e.read()[:300].decode('utf-8', 'replace')))
# Paginated answer; the free tier allows 100 requests per 24 h, so fetch each page once.
data, left = get(1)
page = 1
while (data.get('pagination') or {}).get('has_more') and page < (data['pagination'].get('total_pages') or 50):
    page += 1
    more, left = get(page)
    data['data'] += more.get('data', [])
data['pagination'] = {'pages_fetched': page}
out = os.path.join(REPO, 'work', 'research', 'aa_api.json')
os.makedirs(os.path.dirname(out), exist_ok=True)
json.dump(data, open(out, 'w'), ensure_ascii=False, indent=1)
print('saved', out, '|', len(data['data']), 'models | index version', data.get('intelligence_index_version'), '| requests left today', left)
