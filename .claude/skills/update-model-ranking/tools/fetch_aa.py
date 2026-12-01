"""Download archived Artificial Analysis leaderboard snapshots (Wayback Machine).

  python3 -I tools/fetch_aa.py                 # fetch every snapshot listed in config/aa.json
  python3 -I tools/fetch_aa.py --live           # current leaderboard page (per-model agentic evaluations)
  python3 -I tools/fetch_aa.py --discover 20261101 20261130
        # list daily snapshots in a date range with the index version each one shows,
        # to pick the snapshots of a version before adding them to config/aa.json
Files land in work/dl/wb/lb_<timestamp>.html (raw, possibly gzip; aa_extract handles both).
"""
import json, os, sys, time, urllib.request
# Layout: this script lives in <repo>/.claude/skills/update-model-ranking/tools/. SKILL is the skill
# directory (tools/, config/, template/, reports/, work/); the repo root keeps only .env and data/state.json.
REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))   # = SKILL
sys.path.insert(0, os.path.join(REPO, 'tools'))
import aa_extract as a
WB = os.path.join(REPO, 'work', 'dl', 'wb')
os.makedirs(WB, exist_ok=True)
cfg = json.load(open(os.path.join(REPO, 'config', 'aa.json')))
PAGE = cfg['page'].replace('https://', '')

def get(url, path=None, tries=3):
    for i in range(tries):
        try:
            req = urllib.request.Request(url, headers={'User-Agent': 'Mozilla/5.0 (model-ranking refresh)'})
            data = urllib.request.urlopen(req, timeout=120).read()
            if path: open(path, 'wb').write(data)
            return data
        except Exception as e:
            print('retry', url, e, file=sys.stderr); time.sleep(5 * (i + 1))
    raise SystemExit('failed: ' + url)

def fetch(ts):
    path = os.path.join(WB, 'lb_%s.html' % ts)
    if not os.path.exists(path):
        get('https://web.archive.org/web/%sid_/https://%s' % (ts, PAGE), path)
    return path

if '--live' in sys.argv:
    # Current leaderboard page: per-model agentic evaluations (Terminal-Bench, tau2…), even without a full index.
    get('https://' + PAGE, os.path.join(REPO, 'work', 'dl', 'aa_live_leaderboard.html'))
    print('saved work/dl/aa_live_leaderboard.html')
elif '--discover' in sys.argv:
    i = sys.argv.index('--discover'); start, end = sys.argv[i + 1], sys.argv[i + 2]
    rows = json.loads(get('https://web.archive.org/cdx/search/cdx?url=%s&from=%s&to=%s&output=json&filter=statuscode:200&collapse=timestamp:8' % (PAGE, start, end)))
    for r in rows[1:]:
        s = a.rsc(fetch(r[1]))
        print(r[1], 'versions', a.versions(s), 'models', len(a.models(s)))
else:
    for v, snaps in cfg['versions'].items():
        for ts in snaps:
            p = fetch(ts); print(v, ts, len(a.models(a.rsc(p))), 'models')
