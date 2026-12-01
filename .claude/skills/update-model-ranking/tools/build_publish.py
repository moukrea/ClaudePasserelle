"""Prepare the store documents for the dashboard artifact in work/publish/.

Step 1 (before upload):  python3 -I tools/build_publish.py
    -> work/publish/ranking.json, plans.json, mesures.json, clis.json (upload each with Artifact upload_asset)
Step 2 (after upload):   python3 -I tools/build_publish.py --blobs ranking=/_blob/..,plans=/_blob/..,mesures=/_blob/..,clis=/_blob/.. [--date YYYY-MM-DD]
    -> work/publish/ds_ranking.json, ds_plans.json, ds_mesures.json (datasets/<id>),
       files_index.json (files/index.html from template/index.html, run date filled in),
       dash_meta.json (dash/meta), dash_params.json (dash/params defaults)
Data comes from work/out/ when present, else from data/state.json.
"""
import json, os, sys, datetime
# Layout: this script lives in <repo>/.claude/skills/update-model-ranking/tools/. SKILL is the skill
# directory (tools/, config/, template/, reports/, work/); the repo root keeps only .env and data/state.json.
REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))   # = SKILL
W = lambda *a: os.path.join(REPO, 'work', *a)
OUT = W('publish'); os.makedirs(OUT, exist_ok=True)
st = json.load(open(os.path.join(os.path.dirname(os.path.dirname(os.path.dirname(REPO))), 'data', 'state.json')))   # repo root
arg = lambda n, d=None: sys.argv[sys.argv.index(n) + 1] if n in sys.argv else d
date = arg('--date', datetime.date.today().isoformat())

def data(name):
    p = W('out', name + '.json')
    return json.load(open(p)) if os.path.exists(p) else st['data'][name]

D = {n: data(n) for n in ('ranking', 'plans', 'mesures', 'clis')}
if not arg('--blobs'):
    for n, d in D.items(): json.dump(d, open(os.path.join(OUT, n + '.json'), 'w'), ensure_ascii=False, indent=1)
    print('upload these with Artifact upload_asset (one call each):')
    for n in D: print('  ', os.path.join(OUT, n + '.json'))
    raise SystemExit(0)

blobs = dict(x.split('=', 1) for x in arg('--blobs').split(','))
rows = D['ranking']['rows']
counts = dict(rows=len(rows), providers=len({r['provider_key'] for r in rows}), plans=len(D['plans']['rows']), date=date)
MOIS = ['janvier', 'février', 'mars', 'avril', 'mai', 'juin', 'juillet', 'août', 'septembre', 'octobre', 'novembre', 'décembre']
d = datetime.date.fromisoformat(date); counts['date_fr'] = '%d %s %d' % (d.day, MOIS[d.month - 1], d.year)
stamp = {'at': date + 'T12:00:00Z', 'by': 'Claude'}
for name, doc in st['datasets'].items():
    out = {'title': doc['title'], 'description': doc['description'].format(**counts),
           'source': {'kind': 'file', 'url': blobs[name], 'name': doc['file_name'], 'format': 'json'},
           'fixed': True, 'updated': stamp}
    json.dump(out, open(os.path.join(OUT, 'ds_%s.json' % name), 'w'), ensure_ascii=False, indent=1)
# The page is bilingual: the run date goes into both versions of the static text (tools/page.py).
sys.path.insert(0, os.path.join(REPO, 'tools'))
import page as _page
page = _page.template(date)
json.dump({'text': page}, open(os.path.join(OUT, 'files_index.json'), 'w'), ensure_ascii=False)
json.dump(st['dash']['meta'], open(os.path.join(OUT, 'dash_meta.json'), 'w'), ensure_ascii=False, indent=1)
json.dump(st['dash']['params'], open(os.path.join(OUT, 'dash_params.json'), 'w'), ensure_ascii=False, indent=1)
print('written to', OUT, sorted(os.listdir(OUT)))
