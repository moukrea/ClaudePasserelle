"""data/state.json is the single persisted file: published datasets, the raw inputs they
were compiled from, the dataset documents, the artifact coordinates and a run history.

  python3 -I tools/state.py summary
  python3 -I tools/state.py export          # state -> work/ (inputs + previous ranking), to recompile
  python3 -I tools/state.py passerelle      # work/out/passerelle.json -> data/passerelle.json (save does it too)
  python3 -I tools/state.py save [--date YYYY-MM-DD] [--note "..."]
        [--blobs ranking=/_blob/..,plans=/_blob/..,mesures=/_blob/..]
        [--store-url URL] [--view-url URL]   # work/ -> state (after compile, and after publish)
"""
import json, os, sys, glob, datetime
# Layout: this script lives in <repo>/.claude/skills/update-model-ranking/tools/. SKILL is the skill
# directory (tools/, config/, template/, reports/, work/); the repo root keeps only .env and data/state.json.
REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))   # = SKILL
STATE = os.path.join(os.path.dirname(os.path.dirname(os.path.dirname(REPO))), 'data', 'state.json')   # repo root
W = lambda *a: os.path.join(REPO, 'work', *a)

def arg(name, default=None):
    return sys.argv[sys.argv.index(name) + 1] if name in sys.argv else default

def load():
    return json.load(open(STATE)) if os.path.exists(STATE) else {'schema': 1}

def dump(path, obj):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    json.dump(obj, open(path, 'w'), ensure_ascii=False, indent=1)

OR_KEEP = ('id', 'name', 'description', 'created', 'architecture', 'pricing', 'supported_parameters', 'expiration_date', 'context_length')

PASSERELLE = os.path.join(os.path.dirname(STATE), 'passerelle.json')   # repo data/, fetched by the daemon

def export_passerelle():
    src = W('out', 'passerelle.json')
    if not os.path.exists(src): return
    dump(PASSERELLE, json.load(open(src)))
    print('saved', PASSERELLE, os.path.getsize(PASSERELLE), 'bytes')

cmd = sys.argv[1] if len(sys.argv) > 1 else 'summary'
st = load()
if cmd == 'summary':
    d = st.get('data', {})
    rows = d.get('ranking', {}).get('rows', [])
    print('updated_at  ', st.get('updated_at'))
    print('artifact    ', st.get('artifact', {}).get('view_url'), '|', st.get('artifact', {}).get('store_url'))
    print('rows        ', len(rows), '| ranked', sum(r['order'] is not None for r in rows), '| providers', len({r['provider_key'] for r in rows}))
    print('plans       ', len(d.get('plans', {}).get('rows', [])))
    print('provider groups', sorted(st.get('inputs', {}).get('providers', {})))
    print('AA versions ', sorted(k for k in st.get('inputs', {}).get('aa_tables', {}) if k.startswith('v')))
    for h in st.get('history', [])[-5:]: print('history     ', h)
elif cmd == 'export':
    inp = st.get('inputs', {})
    if 'openrouter' in inp: dump(W('dl', 'or_tools.json'), {'data': inp['openrouter']})
    if 'aa_tables' in inp: dump(W('research', 'aa_tables.json'), inp['aa_tables'])
    if 'benchmarks' in inp: dump(W('research', 'benchmarks.json'), inp['benchmarks'])
    if 'clis' in inp: dump(W('research', 'clis.json'), inp['clis'])
    for g, content in inp.get('providers', {}).items(): dump(W('research', g + '.json'), content)
    for g, content in inp.get('unranked', {}).items(): dump(W('research', 'unranked', g + '.json'), content)
    if 'ranking' in st.get('data', {}): dump(W('previous', 'ranking.json'), st['data']['ranking'])
    print('exported to', W())
elif cmd == 'save':
    date = arg('--date', datetime.date.today().isoformat())
    st['schema'] = 1
    st['updated_at'] = date
    inp = st.setdefault('inputs', {})
    if os.path.exists(W('dl', 'or_tools.json')):
        inp['openrouter'] = [{k: m.get(k) for k in OR_KEEP} for m in json.load(open(W('dl', 'or_tools.json')))['data']]
    for name in ('aa_tables', 'benchmarks', 'clis'):
        if os.path.exists(W('research', name + '.json')): inp[name] = json.load(open(W('research', name + '.json')))
    groups = sorted(glob.glob(W('research', 'group_*.json')))
    if groups: inp['providers'] = {os.path.basename(g)[:-5]: json.load(open(g)) for g in groups}
    found = sorted(glob.glob(W('research', 'unranked', 'found_*.json')))
    if found: inp['unranked'] = {os.path.basename(g)[:-5]: json.load(open(g)) for g in found}
    data = st.setdefault('data', {})
    for name in ('ranking', 'plans', 'mesures', 'clis'):
        if os.path.exists(W('out', name + '.json')): data[name] = json.load(open(W('out', name + '.json')))
    if os.path.exists(W('out', 'match_report.json')): st['match_report'] = json.load(open(W('out', 'match_report.json')))
    if arg('--blobs'):
        st.setdefault('blobs', {}).update(dict(x.split('=', 1) for x in arg('--blobs').split(',')))
    art = st.setdefault('artifact', {})
    if arg('--store-url'): art['store_url'] = arg('--store-url')
    if arg('--view-url'): art['view_url'] = arg('--view-url')
    rows = data.get('ranking', {}).get('rows', [])
    entry = {'date': date, 'rows': len(rows), 'ranked': sum(r['order'] is not None for r in rows),
             'providers': len({r['provider_key'] for r in rows}), 'plans': len(data.get('plans', {}).get('rows', []))}
    if arg('--note'): entry['note'] = arg('--note')
    hist = st.setdefault('history', [])
    if hist and hist[-1]['date'] == date: hist[-1].update(entry)
    else: hist.append(entry)
    dump(STATE, st)
    print('saved', STATE, os.path.getsize(STATE), 'bytes')
    export_passerelle()
elif cmd == 'passerelle':
    export_passerelle()
else:
    raise SystemExit(__doc__)
