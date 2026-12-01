"""Build work/research/aa_tables.json from the archived AA leaderboard snapshots.

Reads config/aa.json (versions -> snapshot timestamps) and work/dl/wb/lb_<ts>.html
(downloaded by tools/fetch_aa.py), plus work/research/aa_api.json (tools/fetch_aa_api.py) for the
current version served by the API (label: config api_version_label). For each version, every model keeps the values of
the latest snapshot where it appears; per base model the best effort level is kept as `score`
(a measured score winning over an AA estimate), and every effort level AA published is kept in
`variants` ([{level, variant, score, est}], level in LEVELS or 'reasoning' / 'default'), for the
page's effort selector.
Usage: python3 -I tools/aa_build.py
"""
import json, re, sys, os
# Layout: this script lives in <repo>/.claude/skills/update-model-ranking/tools/. SKILL is the skill
# directory (tools/, config/, template/, reports/, work/); the repo root keeps only .env and data/state.json.
REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))   # = SKILL
sys.path.insert(0, os.path.join(REPO, 'tools'))
import aa_extract as a

def base(name):
    return re.sub(r'\s*\([^)]*\)\s*$', '', name).strip()

# Effort levels, lowest to highest; 'none' = non-reasoning. A bare "(Reasoning)" mode is 'reasoning'
# (placed with 'high' by tools/compile.py); a variant without any effort token is 'default'.
LEVELS = ['none', 'minimal', 'low', 'medium', 'high', 'xhigh', 'max']
def level(name):
    m = re.search(r'\(([^)]*)\)\s*$', name)
    if not m: return 'default'
    toks = [re.sub(r'\s+effort$', '', t.strip().lower()) for t in m.group(1).split(',')]
    for t in toks:
        if t in ('max', 'maximum'): return 'max'
        if t in ('xhigh', 'x-high', 'extra high'): return 'xhigh'
        if t in ('minimal', 'low', 'medium', 'high'): return t
        if t in ('non-reasoning', 'non reasoning', 'no reasoning'): return 'none'
    if any('reasoning' in t or 'thinking' in t for t in toks): return 'reasoning'
    return 'default'

def add_variant(entry, name, score, est):
    """One record per effort level: a measured score wins over an estimate, then the higher score."""
    lv = level(name)
    vs = entry.setdefault('variants', [])
    cur = next((v for v in vs if v['level'] == lv), None)
    if cur is None: vs.append(dict(level=lv, variant=name, score=score, est=est)); return
    if (cur['est'] and not est) or (cur['est'] == est and score > cur['score']): cur.update(variant=name, score=score, est=est)

def snap_models(ts):
    ms = a.models(a.rsc(os.path.join(REPO, 'work', 'dl', 'wb', 'lb_%s.html' % ts)))
    out = []
    for o in ms.values():
        if o.get('intelligenceIndex') is None: continue
        out.append(dict(name=o['name'], ii=round(o['intelligenceIndex'], 1), est=bool(o.get('intelligenceIndexIsEstimated')),
                        creator=o.get('modelCreatorName'), deprecated=o.get('deprecated'), snap=ts))
    return out

def build(snaps):
    bybase = {}   # base -> records of the latest snapshot where the base appears
    for ts in sorted(snaps):
        cur = {}
        for r in snap_models(ts): cur.setdefault(base(r['name']), []).append(r)
        bybase.update(cur)
    table = {}
    variants = {}
    for r in [x for rs in bybase.values() for x in rs]:
        b = base(r['name']); cur = table.get(b)
        add_variant(variants.setdefault(b, {}), r['name'], r['ii'], r['est'])
        if cur is None or (cur['est'] and not r['est']) or (cur['est'] == r['est'] and r['ii'] > cur['score']):
            table[b] = dict(score=r['ii'], variant=r['name'], est=r['est'], creator=r['creator'], snap=r['snap'], deprecated=r['deprecated'])
    for b in table: table[b]['variants'] = variants[b]['variants']
    return table

if __name__ == '__main__':
    cfg = json.load(open(os.path.join(REPO, 'config', 'aa.json')))
    out = {v: build(s) for v, s in cfg['versions'].items()}
    api_path = os.path.join(REPO, 'work', 'research', 'aa_api.json')
    if os.path.exists(api_path) and cfg.get('api_version_label'):
        api = json.load(open(api_path))
        table = {}
        variants = {}
        for m in api.get('data', []):
            sc = (m.get('evaluations') or {}).get('artificial_analysis_intelligence_index')
            if sc is None: continue
            b = base(m['name']); cur = table.get(b)
            add_variant(variants.setdefault(b, {}), m['name'], round(sc, 1), False)
            if cur is None or sc > cur['score']:
                table[b] = dict(score=round(sc, 1), variant=m['name'], est=False, creator=(m.get('model_creator') or {}).get('name'),
                                snap='api', deprecated=None)
        for b in table: table[b]['variants'] = variants[b]['variants']
        out[cfg['api_version_label']] = table
        out['api_index_version'] = api.get('intelligence_index_version')
    # Per-model agentic evaluations from the current leaderboard page (tools/fetch_aa.py --live),
    # published even for models without a full index.
    live = os.path.join(REPO, 'work', 'dl', 'aa_live_leaderboard.html')
    if os.path.exists(live):
        evals = {k: {} for k in ('terminalbench-4-1', 'terminalbench-hard', 'tau2-bench')}
        for o in a.models(a.rsc(live)).values():
            for k in evals:
                v = (o.get('scores') or {}).get(k)
                if v is None: continue
                b = base(o['name'])
                if b not in evals[k] or v * 100 > evals[k][b]['score']:
                    evals[k][b] = {'score': round(v * 100, 1), 'variant': o['name']}
        out['evals'] = evals
    out['snapshots'] = cfg['versions']
    out['base'] = cfg.get('base', 'v4.3.2')
    out['fallbacks'] = cfg.get('fallbacks', [])
    out['origin_note'] = cfg.get('origin_note')
    os.makedirs(os.path.join(REPO, 'work', 'research'), exist_ok=True)
    json.dump(out, open(os.path.join(REPO, 'work', 'research', 'aa_tables.json'), 'w'), ensure_ascii=False, indent=0)
    for v in [k for k in out if k.startswith('v')]: print(v, len(out[v]), 'models,', sum(not x['est'] for x in out[v].values()), 'measured')
