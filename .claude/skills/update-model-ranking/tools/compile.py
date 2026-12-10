"""Compile the dashboard datasets from the collected sources.

Inputs (work/): dl/or_tools.json, research/aa_tables.json, research/benchmarks.json,
research/group_*.json; config/overrides.json (manual mapping decisions).
Outputs (work/out/): ranking.json, plans.json, mesures.json, clis.json, match_report.json
Usage: python3 -I tools/compile.py [--date YYYY-MM-DD]
"""
import json, re, os, sys, unicodedata, difflib, datetime, glob
# Layout: this script lives in <repo>/.claude/skills/update-model-ranking/tools/. SKILL is the skill
# directory (tools/, config/, template/, reports/, work/); the repo root keeps only .env and data/state.json.
REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))   # = SKILL
ROOT = os.path.join(REPO, 'work')
P = lambda *a: os.path.join(ROOT, *a)
RUN_DATE = sys.argv[sys.argv.index('--date') + 1] if '--date' in sys.argv else datetime.date.today().isoformat()
MOIS = ['janvier', 'février', 'mars', 'avril', 'mai', 'juin', 'juillet', 'août', 'septembre', 'octobre', 'novembre', 'décembre']
def fr_date(iso):
    d = datetime.date.fromisoformat(iso[:10]); return '%d %s %d' % (d.day, MOIS[d.month - 1], d.year)
os.makedirs(P('out'), exist_ok=True)

# ---------------------------------------------------------------- English texts
# The page is bilingual. Texts built here have both versions; free texts that come from the research
# or config/overrides.json (notes, plan prices and names) go through the translation memory
# config/i18n_en.json ({"French text": "English text"}). A missing entry falls back to the French
# text and is listed in match_report.json → untranslated, for the skill to fill.
I18N_PATH = os.path.join(REPO, 'config', 'i18n_en.json')
I18N = json.load(open(I18N_PATH)) if os.path.exists(I18N_PATH) else {}
UNTRANSLATED = set()
FRENCH = re.compile(r"[éèêàùçôîû’«»]|\b(mois|chez|sinon|payant|gratuite?s?|jusqu|puis|modèles?|siège|utilisateurs?|sur devis|non relevé|uniquement|annuel|déclaré|requise?|pour|dans|les|des|avec|sans|parle|selon|ou|et)\b", re.I)
def T(fr):
    """English version of a free French text, from the translation memory."""
    if fr is None or fr == '': return fr
    if isinstance(fr, tuple): return fr[1]
    if fr in I18N: return I18N[fr]
    if FRENCH.search(fr): UNTRANSLATED.add(fr)
    return fr
def FR(x): return x[0] if isinstance(x, tuple) else x
def en_plan_price(s):
    """English plan price: memory first, then the plain "N $/mois" form."""
    if s in I18N: return I18N[s]
    m = re.match(r'^(\d+(?:,\d+)?) ([$€])/mois$', s)
    if m: return m.group(2) + m.group(1).replace(',', '.') + '/month'
    return T(s)

# ---------------------------------------------------------------- names
def ascii_low(s):
    return unicodedata.normalize('NFKD', str(s)).encode('ascii', 'ignore').decode().lower()

def norm(s):
    s = ascii_low(s)
    s = re.sub(r'^[a-z0-9 .\-]{1,30}:\s+', '', s)          # "Anthropic: " vendor prefix
    s = re.sub(r'^[a-z0-9\-_.]+/', '', s)                    # "deepseek-ai/" org prefix
    s = s.replace('*', '')
    s = re.sub(r'\((free|batch)\)', '', s)
    s = re.sub(r'(?<=[a-z]-\d)[-_](?=\d\b)', '.', s)        # "opus-4-6" -> "opus-4.6"
    s = re.sub(r'[\s\-_/:()]+', ' ', s).strip()
    s = re.sub(r'\.(?!\d)|(?<!\d)\.', ' ', s)                # dots that are not decimal points
    s = re.sub(r'\b(\d+)\.0\b', r'\1', s)                    # "2.0" -> "2"
    s = re.sub(r'\bqwen (\d)', r'qwen\1', s)                  # "qwen 3.8" -> "qwen3.8"
    s = re.sub(r'\b(it|instruct)\b$', '', s).strip()
    return re.sub(r'\s+', ' ', s)

def drop_paren(s):
    return re.sub(r'\s*\([^)]*\)\s*$', '', str(s)).strip()

CREATORS = ['dola', 'kimi', 'anthropic', 'openai', 'google', 'meta', 'mistral', 'mistralai', 'tencent', 'nvidia', 'alibaba', 'deepseek',
            'xiaomi', 'z ai', 'zai', 'moonshotai', 'moonshot', 'minimax', 'baidu', 'reflection', 'ibm', 'liquidai', 'liquid',
            'cohere', 'amazon', 'spacexai', 'spacexsi', 'xai', 'x ai', 'stepfun', 'inclusionai', 'microsoft', 'meta llama', 'qwen']

def strip_creator(n):
    for c in sorted(CREATORS, key=len, reverse=True):
        if n.startswith(c + ' ') and len(n) > len(c) + 3:
            return n[len(c) + 1:]
    return n

def claude_order(n):
    # "claude 4.5 opus" -> "claude opus 4.5" ; "opus 5.5" -> "claude opus 5.5"
    m = re.match(r'^claude (\d+(?:\.\d+)?) (opus|sonnet|haiku|fable)\b(.*)$', n)
    if m: n = 'claude %s %s%s' % (m.group(2), m.group(1), m.group(3))
    if re.match(r'^(opus|sonnet|haiku|fable) \d', n): n = 'claude ' + n
    n = re.sub(r'^claude (opus|sonnet|haiku|fable) (\d)\.?(\d)\b', r'claude \1 \2.\3', n)
    return n

def keys_for(name, extra=()):
    """exact keys for a name: normalized, without parenthetical, without creator."""
    out = []
    for c in [name, drop_paren(str(name).replace('*', '').strip()), *extra]:
        if not c: continue
        c = str(c).replace('*', '').strip()
        k = claude_order(norm(c))
        for kk in (k, strip_creator(k)):
            if kk and kk not in out: out.append(kk)
    return out

SIZE = re.compile(r'\b(a?\d+(\.\d+)?[bmt])\b')

def alias_keys(name, extra=()):
    """(key, reason) for doubtful aliases, applied but reported."""
    out = []
    for k in keys_for(name, extra):
        k2 = re.sub(r'\s+', ' ', SIZE.sub('', k)).strip()
        if k2 != k and len(k2) > 3: out.append((k2, 'taille retirée'))
        k3 = re.sub(r'\s+\d{4}$', '', k)
        # Only when the catalogue has a single dated checkpoint of that model.
        if k3 != k and len(k3) > 3 and len(DATED.get(k3, ())) <= 1: out.append((k3, 'suffixe de date retiré'))
        if re.search(r'\bcontributor\b', k): out.append((re.sub(r'\s*\bcontributor\b', '', k).strip(), 'variante Contributor (même modèle, données partagées)'))
        k4 = re.sub(r'\s+1$', '', k)
        if k4 != k and len(k4) > 3: out.append((k4, 'version « 1.0 » retirée'))
    return out

FILLER = {'instruct', 'it'}
_OVR0 = json.load(open(os.path.join(REPO, 'config', 'overrides.json')))
# Dated checkpoints present in the catalogue (OpenRouter + provider research), per undated name.
DATED = {}
def _catalogue_names():
    for m in json.load(open(os.path.join(REPO, 'work', 'dl', 'or_tools.json')))['data']:
        yield re.sub(r'^[^:]{1,40}:\s+', '', m['name'])
    for f in glob.glob(os.path.join(REPO, 'work', 'research', 'group_*.json')):
        for pv in json.load(open(f))['providers']:
            for md in pv.get('models', []): yield md['model']
for _n in _catalogue_names():
    _k = claude_order(norm(drop_paren(_n)))
    _m = re.match(r'^(.*)\s+(\d{4})$', _k)
    if _m:
        for _b in {_m.group(1), strip_creator(_m.group(1))}: DATED.setdefault(_b, set()).add(_m.group(2))
SOURCE_ALIAS = _OVR0.get('source_alias', {})
OVR_PATH = os.path.join(REPO, 'config', 'overrides.json')
OVR = json.load(open(OVR_PATH)) if os.path.exists(OVR_PATH) else {}
SAME = {k: v for k, v in OVR.get('same_model', {}).items()}   # model -> [same model, reason (fr), source]

def tokset(k):
    return ' '.join(sorted(t for t in k.split() if t not in FILLER))

class Index:
    def __init__(self, table):
        self.t = table; self.k = {}
        self.ts = {}
        for name in table:
            if ' + ' in name: continue
            for k in keys_for(name):
                self.k.setdefault(k, name)
                self.ts.setdefault(tokset(k), name)
    def find(self, name, extra=()):
        for k in keys_for(name, extra):
            if k in self.k: return self.k[k], 'exact'
        for k, why in alias_keys(name, extra):
            if k in self.k: return self.k[k], why
        for k in keys_for(name, extra):
            if tokset(k) in self.ts: return self.ts[tokset(k)], 'mêmes mots dans un autre ordre'
        # Explicit aliases from config/overrides.json (source_alias): never guessed, because a bare
        # name and a dated checkpoint are often different models (DeepSeek V4 Pro 0423 vs 0813).
        for target in SOURCE_ALIAS.get(drop_paren(str(name)), []):
            for k in keys_for(target):
                if k in self.k: return self.k[k], 'alias déclaré (' + target + ')'
        return None, None
    def near(self, name):
        k = strip_creator(claude_order(norm(name)))
        best = max(self.k, key=lambda kk: difflib.SequenceMatcher(None, k, kk).ratio())
        r = difflib.SequenceMatcher(None, k, best).ratio()
        return (self.k[best], round(r, 2)) if r >= 0.86 else (None, None)

# ---------------------------------------------------------------- formatting
def fr_num(x, dec=None):
    if dec is None:
        if abs(x - round(x)) < 1e-9: return str(int(round(x)))
        s = ('%.4f' % x).rstrip('0')
        if len(s.split('.')[1]) < 2: s = '%.2f' % x
        return s.replace('.', ',')
    return ('%.*f' % (dec, x)).replace('.', ',')

def en_num(x, dec=None):
    return fr_num(x, dec).replace(',', '.')

def en_price(s):
    """English version of a price text built by this script (memory first, then fixed phrases)."""
    if s in I18N: return I18N[s]
    t = re.sub(r'(\d+(?:,\d+)?) \$', lambda m: '$' + m.group(1).replace(',', '.'), s)
    for a, b in (('Gratuit (aucune version payante relevée)', 'Free (no paid version found)'), ('Gratuit · payant : ', 'Free · paid: '),
                 ('(même fournisseur)', '(same provider)'), ('Quota gratuit · sinon ', 'Free quota · otherwise '),
                 ('Plan Go uniquement', 'Go plan only'), ('(décompte ', '(billed at '), ('Plan uniquement', 'Plan only'),
                 ('Non relevé', 'Not found'), (' jusqu’au ', ' until '), (', puis ', ', then '), (' puis ', ' then ')):
        t = t.replace(a, b)
    t = re.sub(r'\(chez ([^)]*)\)', r'(at \1)', t)
    if t == 'Gratuit': t = 'Free'
    if FRENCH.search(t): UNTRANSLATED.add(s)
    return t

def usd_pair(i, o):
    if i is None or o is None: return None
    return '%s $ · %s $' % (fr_num(i), fr_num(o))

EFFORTS = {'max': 'max', 'xhigh': 'xhigh', 'high': 'high', 'medium': 'medium', 'low': 'low', 'minimal': 'minimal',
           'reasoning': 'mode raisonnement', 'non-reasoning': 'sans raisonnement', 'max effort': 'max'}
EFFORTS_EN = {'mode raisonnement': 'reasoning mode', 'sans raisonnement': 'non-reasoning'}
def effort(variant):
    m = re.search(r'\(([^)]*)\)\s*$', variant or '')
    if not m: return ''
    for p in m.group(1).split(','):
        p = p.strip().lower()
        if p in EFFORTS: return EFFORTS[p]
    return ''

# ---------------------------------------------------------------- AA + mapping
AA = json.load(open(P('research', 'aa_tables.json')))
BASE = AA.get('base', 'v4.3.2')
I4, I5 = Index(AA['v4.3.2']), Index(AA['v5.0.1'])
I52 = Index(AA[BASE]) if BASE in AA else None

def isotonic(points):
    """points [(x,y)] -> monotone non-decreasing fit, returns callable."""
    pts = sorted(points)
    xs = [p[0] for p in pts]; ys = [p[1] for p in pts]
    blocks = [[y, 1, x, x] for x, y in zip(xs, ys)]
    merged = []
    for b in blocks:
        merged.append(b)
        while len(merged) > 1 and merged[-2][0] > merged[-1][0]:
            b2 = merged.pop(); b1 = merged.pop()
            w = b1[1] + b2[1]
            merged.append([(b1[0] * b1[1] + b2[0] * b2[1]) / w, w, b1[2], b2[3]])
    kx = [(b[2] + b[3]) / 2 for b in merged]; ky = [b[0] for b in merged]
    def slope(sub):
        if len(sub) < 2: return 0.3
        mx = sum(p[0] for p in sub) / len(sub); my = sum(p[1] for p in sub) / len(sub)
        num = sum((p[0] - mx) * (p[1] - my) for p in sub); den = sum((p[0] - mx) ** 2 for p in sub) or 1
        return max(num / den, 0.1)
    top = slope(pts[-8:]); bot = slope(pts[:8])
    def f(x):
        if x >= kx[-1]: return ky[-1] + (x - kx[-1]) * top
        if x <= kx[0]: return ky[0] - (kx[0] - x) * bot
        for i in range(1, len(kx)):
            if x <= kx[i]:
                t = (x - kx[i - 1]) / ((kx[i] - kx[i - 1]) or 1)
                return ky[i - 1] + t * (ky[i] - ky[i - 1])
    return f, len(pts)

def anchors(src, dst):
    return [(AA[src][k]['score'], AA[dst][k]['score']) for k in AA[src]
            if k in AA[dst] and not AA[src][k]['est'] and not AA[dst][k]['est']]
# Other AA versions converted to the base version's scale (isotonic regression on models scored in both).
CONV = {v: isotonic(anchors(v, BASE)) for v in ('v5.0.1', 'v4.3.2') if v != BASE}
anchors5 = anchors('v5.0.1', BASE)
n5 = len(anchors5)

# ---------------------------------------------------------------- benchmarks
BM = json.load(open(P('research', 'benchmarks.json')))
BENCH = []   # (label, independent, Index of model->score, raw)
LABELS = {
    ('Terminal-Bench', '4.1'): ('Terminal-Bench 4.1', 1), ('Terminal-Bench', '4.0'): ('Terminal-Bench 4.0', 2),
    ('Terminal-Bench', '3.0'): ('Terminal-Bench 3.0', 6), ('Terminal-Bench', '2.1'): ('Terminal-Bench 2.1', 8),
    ('Terminal-Bench', '2.0'): ('Terminal-Bench 2.0', 9),
}
for b in BM['benchmarks']:
    v = b['version']; name = b['benchmark']
    if name == 'Terminal-Bench': label, prio = LABELS.get((name, v), ('Terminal-Bench ' + v, 9))
    elif name == 'DeepSWE': label, prio = ('DeepSWE ' + v.replace(' (vendor-reported)', ''), 3 if 'vendor' not in v else 7)
    elif name == 'SWE-bench Pro' and re.search(r'v2', v, re.I):
        # V2 (2026-09-22) is a different task set, not comparable with V1: its own labels and fits.
        label, prio = ('SWE-bench Pro V2 ' + ('HARD' if 'hard' in v.lower() else 'public'), 5 if 'hard' in v.lower() else 4)
    elif name == 'SWE-bench Pro': label, prio = ('SWE-bench Pro ' + ('public' if 'Public' in v else 'privé'), 4 if 'Public' in v else 5)
    else: label, prio = ('SWE-bench Verified' + (' (mini-SWE-agent)' if 'Bash' in v else ''), 5 if 'Bash' in v else 9)
    table = {}
    for e in b['entries']:
        if e.get('score') is None or str(e['model']).lower() in ('multiple', 'undisclosed'): continue
        table.setdefault(e['model'], e)
    BENCH.append(dict(label=label, prio=prio, indep=bool(b.get('independent')) and 'vendor' not in v, idx=Index(table), table=table, source=b['source']))
# Benchmark -> base scale: fitted on models measured in the base version when there are at least 6;
# otherwise fitted on an older AA version, then converted to the base scale (benchmarks older than
# the base version have few anchors in it).
def bench_fit(B):
    for ver, idx in ((BASE, I52), ('v5.0.1', I5), ('v4.3.2', I4)):
        pts = []
        for mname, e in B['table'].items():
            a, _ = idx.find(mname)
            if a and not AA[ver][a]['est']: pts.append((e['score'], AA[ver][a]['score']))
        if len(pts) >= 6:
            f = isotonic(pts)[0]
            if ver == BASE: return f, len(pts), ver
            conv = CONV[ver][0]
            return (lambda x, f=f, conv=conv: conv(f(x))), len(pts), ver
    return None, 0, None
# ---- agentic evaluations AA publishes per model on its leaderboard page, including for models
# without a full index (aa_tables.json → evals, built by tools/aa_build.py from tools/fetch_aa.py --live).
AA_EVALS = {'terminalbench-4-1': ('AA Terminal-Bench 4.1', 1), 'terminalbench-hard': ('AA Terminal-Bench Hard', 2),
            'tau2-bench': ('AA τ²-bench Telecom', 4)}
for k, (lab, prio) in AA_EVALS.items():
    _t = {n: dict(model=n, score=e['score'], harness='AA', date=None, note=e['variant']) for n, e in AA.get('evals', {}).get(k, {}).items()}
    if _t:
        BENCH.append(dict(label=lab, prio=prio, indep=True, idx=Index(_t), table=_t, source='https://artificialanalysis.ai/leaderboards/models'))
for B in BENCH:
    B['f'], B['n_anchor'], B['anchor_version'] = bench_fit(B)

# ---- targeted research on unranked models (work/research/unranked/found_*.json, references/unranked-brief.md)
# Scores reuse the calibration of the matching benchmark (same benchmark, same scale); a vendor figure
# stays flagged as declared and falls under the vendor cap. Documented identities feed SAME.
FOUND = []
for _f in sorted(glob.glob(P('research', 'unranked', 'found_*.json'))):
    for _m in json.load(open(_f)).get('models', []):
        _m['model'] = re.sub(r'\s*\(chez [^)]*\)\s*$', '', _m['model'])   # the lists given to agents carry "(chez …)"
        FOUND.append(_m)
def found_label(bn, ver):
    ver = str(ver or '')
    if bn == 'Terminal-Bench' and 'hard' in ver.lower(): return 'AA Terminal-Bench Hard'
    if bn == 'tau2-bench' and 'AA' in ver: return 'AA τ²-bench Telecom'
    if bn == 'Terminal-Bench':
        m = re.search(r'\d+(\.\d+)?', ver)
        return 'Terminal-Bench ' + (m.group(0) if m else '?')
    if bn == 'DeepSWE': return 'DeepSWE v1.1' if '1.1' in ver else 'DeepSWE v1'
    if bn == 'SWE-bench Verified': return 'SWE-bench Verified'
    if bn == 'SWE-bench Pro':
        if re.search(r'v2|hard', ver, re.I): return 'SWE-bench Pro ' + ver
        return 'SWE-bench Pro privé' if 'priv' in ver.lower() else 'SWE-bench Pro public'
    if bn == 'AA Intelligence Index': return 'AA ' + ('v' + ver.lstrip('v') if ver else '?')
    return bn
FOUND_BLOCKS = {}
for m in FOUND:
    for sc in m.get('scores') or []:
        if sc.get('score') is None: continue
        lab = found_label(sc.get('benchmark'), sc.get('version'))
        ind = bool(sc.get('independent'))
        blk = FOUND_BLOCKS.get((lab, ind))
        if blk is None:
            parents = [B for B in BENCH if B['label'] == lab and B['f']]
            parent = next((B for B in parents if B['indep'] == ind), parents[0] if parents else None)
            f = parent['f'] if parent else None
            if lab == 'AA ' + BASE: f = (lambda x: x)            # the base index itself (AA model page, or vendor quoting it)
            blk = dict(label=lab, prio=parent['prio'] if parent else 8, indep=ind, table={}, source='recherche ciblée',
                       f=f, n_anchor=parent['n_anchor'] if parent else 0,
                       anchor_version=BASE if lab == 'AA ' + BASE else (parent['anchor_version'] if parent else None))
            FOUND_BLOCKS[(lab, ind)] = blk
        blk['table'].setdefault(m['model'], dict(model=m['model'], score=sc['score'], harness=sc.get('harness'), date=None, note=sc.get('source')))
    sa = m.get('same_as')
    if sa and sa.get('model') and m['model'] not in SAME and m['model'] not in OVR.get('same_model_rejected', {}):
        SAME[m['model']] = [sa['model'], ('même modèle selon le fournisseur', 'same model according to the provider'), sa.get('source')]
for blk in FOUND_BLOCKS.values():
    blk['idx'] = Index(blk['table'])
    BENCH.append(blk)

# ---------------------------------------------------------------- rows
ROWS = []; MATCH = {'exact': [], 'doubtful': [], 'unmatched_near': [], 'unmatched': []}
SEEN_IDS = set()

def make_id(model, pk, suffix=''):
    base = re.sub(r'-+', '-', re.sub(r'[^a-z0-9]+', '-', ascii_low(model).replace('.', ''))).strip('-')
    i = '%s-%s%s' % (base, pk, suffix); n = 2
    while i in SEEN_IDS: i = '%s-%s%s-%d' % (base, pk, suffix, n); n += 1
    SEEN_IDS.add(i); return i

def score_info(model, extra=(), inherit_from=None, canonical=()):
    """AA + bench info for one model identity: the first candidate (canonical id, then name,
    then other ids) that matches any source is used for every source, so scores never mix
    two different checkpoints."""
    cands = [inherit_from] if inherit_from else [*canonical, model, *extra]
    for c in cands:
        a4, k4 = I4.find(c); a5, k5 = I5.find(c); a52, k52 = I52.find(c)
        benches = []
        for B in BENCH:
            n, k = B['idx'].find(c)
            if n: benches.append((B, B['table'][n], k))
        if a4 or a5 or a52 or benches:
            return dict(a4=a4, k4=k4, a5=a5, k5=k5, a52=a52, k52=k52, benches=benches, via=c)
    return dict(a4=None, k4=None, a5=None, k5=None, a52=None, k52=None, benches=[], via=None)

def add_row(model, provider, pk, access, price, extra_ids=(), notes=(), inherit_from=None, inherit_why=None, row_source=None, canonical=()):
    if inherit_from is None and model in SAME:
        inherit_from, inherit_why = SAME[model][0], SAME[model][1]
    info = score_info(model, extra_ids, inherit_from, canonical)
    twin = access == 'Gratuit' and price == 'Gratuit' and any(r['provider_key'] == pk and norm(r['model']) == norm(model) for r in ROWS)
    rid = make_id(model, pk, '-free' if (access == 'Gratuit' and pk == 'or' and any(x.endswith(':free') for x in extra_ids)) or twin else '')
    r = dict(id=rid, order=None, model=model, provider=provider, provider_key=pk, access=access, price=price,
             aa43=None, aa5=None, confidence='Faible', facts='')
    r['_info'] = info; r['_notes'] = list(notes); r['_inherit'] = (inherit_from, inherit_why); r['_src'] = row_source
    for tag, name, kind in ((BASE, info['a52'], info['k52']), ('v4.3.2', info['a4'], info['k4']), ('v5.0.1', info['a5'], info['k5'])):
        if not name: continue
        rec = dict(row=rid, model=model, provider=provider, aa=name, version=tag, kind=kind if not inherit_from else 'hérité de ' + inherit_from + ' (' + (FR(inherit_why) or '') + ')')
        (MATCH['exact'] if kind == 'exact' and not inherit_from else MATCH['doubtful']).append(rec)
    for B, e, k in info['benches']:
        if k != 'exact' or inherit_from:
            MATCH['doubtful'].append(dict(row=rid, model=model, provider=provider, aa=e['model'], version=B['label'], kind=k if not inherit_from else 'hérité de ' + inherit_from))
    if not info['a4'] and not info['a5'] and not info['a52'] and not info['benches']:
        n4, r4 = I4.near(model); n5, r5 = I5.near(model)
        if n4 or n5: MATCH['unmatched_near'].append(dict(row=rid, model=model, provider=provider, near_v4=n4, r4=r4, near_v5=n5, r5=r5))
        else: MATCH['unmatched'].append(dict(row=rid, model=model, provider=provider))
    ROWS.append(r); return r

# ---- OpenRouter
OR = json.load(open(P('dl', 'or_tools.json')))['data']
OR_EXCLUDED = []
or_names = {}
for m in OR:
    i = m['id']
    if i.endswith(':batch'): OR_EXCLUDED.append((i, 'variante batch (asynchrone)')); continue
    outm = m['architecture']['output_modalities']
    if outm != ['text']: OR_EXCLUDED.append((i, 'sortie ' + '+'.join(outm))); continue
    if 'safeguard' in i: OR_EXCLUDED.append((i, 'classifieur de sécurité')); continue
    if 'voxtral' in i: OR_EXCLUDED.append((i, 'modèle audio (compréhension de la parole)')); continue
    if 'tools' not in m['supported_parameters']: OR_EXCLUDED.append((i, "pas d'appel d'outils")); continue
    or_names[i.replace(':free', '')] = re.sub(r'\s*\((free|batch)\)\s*$', '', re.sub(r'^[^:]{1,40}:\s+', '', m['name'])).strip()
for m in sorted(OR, key=lambda m: m['id']):
    i = m['id']
    if any(i == x[0] for x in OR_EXCLUDED): continue
    name = or_names[i.replace(':free', '')]
    pin = float(m['pricing'].get('prompt') or 0) * 1e6; pout = float(m['pricing'].get('completion') or 0) * 1e6
    free = i.endswith(':free') or (pin == 0 and pout == 0)
    price = 'Gratuit' if free else usd_pair(pin, pout)
    notes = []
    inherit, why = None, None
    slug = i.split('/', 1)[1].replace(':free', '')
    if free and i.endswith(':free'): notes.append(("variante gratuite d'OpenRouter, avec limites de débit", 'OpenRouter free variant, rate-limited'))
    mpro = re.match(r'^(.*) Pro$', name)
    desc = m.get('description') or ''
    if mpro and 'same underlying model' in desc and 'reasoning.mode' in desc:
        inherit, why = mpro.group(1), ('même modèle en mode de raisonnement « pro » selon OpenRouter, non mesuré à part',
                                       'same model in "pro" reasoning mode according to OpenRouter, not measured separately')
    if m.get('expiration_date'):
        _d = datetime.date.fromisoformat(m['expiration_date'])
        notes.append(('retrait annoncé le ' + _d.strftime('%d/%m/%Y'), 'retirement announced for ' + _d.isoformat()))
    add_row(name, 'OpenRouter', 'or', 'Gratuit' if free else 'Payant', price, extra_ids=(slug, i), notes=notes,
            inherit_from=inherit, inherit_why=why, row_source='https://openrouter.ai/' + i.replace(':free', ''))
    ROWS[-1]['_ctx'] = m.get('context_length')
    ROWS[-1]['_up'] = [i]

# ---- direct providers
OLDGEN = set(); GO_ROWS = set()
OR_DISPLAY = {}
OR_BY_SLUG = {k.split('/', 1)[1].lower(): v for k, v in or_names.items()}
for v in or_names.values():
    for k in keys_for(v): OR_DISPLAY.setdefault(k, v)
def display_name(n):
    n = re.sub(r'\s*\([^)]*(h[ée]berg|hosted|Azure|Foundry|reasoning|alias|contributor)[^)]*\)\s*$', '', str(n), flags=re.I).strip()
    for k in keys_for(n):
        if k in OR_DISPLAY: return OR_DISPLAY[k]
    return OVR.get('display', {}).get(n, n)
PROV_NAMES = {}
PLANS_RAW = []; FREE_TIERS = []; UNVERIFIED = []; PROVIDER_SOURCES = {}
KEYMAP = {'opencode': 'oc', 'opencode-zen': 'oc', 'opencode-go': 'oc', 'google-ai-studio': 'google', 'gemini': 'google',
          'microsoft-foundry': 'microsoft', 'azure': 'microsoft', 'z.ai': 'zai', 'z-ai': 'zai', 'kimi': 'moonshot',
          'moonshotai': 'moonshot', 'qwen': 'alibaba', 'alibaba-cloud': 'alibaba', 'alibaba-qwen': 'alibaba', 'x-ai': 'xai', 'github-copilot': 'copilot'}
OVR_PATH = os.path.join(REPO, 'config', 'overrides.json')
OVR = json.load(open(OVR_PATH)) if os.path.exists(OVR_PATH) else {}
for f in sorted(glob.glob(P('research', 'group_*.json'))):
    G = json.load(open(f))
    UNVERIFIED += [(os.path.basename(f), u) for u in G.get('unverified', [])]
    for pv in G['providers']:
        pk = KEYMAP.get(pv['provider_key'], pv['provider_key'])
        pk = OVR.get('provider_key', {}).get(pk, pk)
        pname = OVR.get('provider_name', {}).get(pk, pv['provider'])
        PROV_NAMES[pk] = pname
        PROVIDER_SOURCES.setdefault(pk, set()).add(pv.get('pricing_url') or '')
        if pv.get('free_tier'): FREE_TIERS.append((pk, pv['free_tier']))
        seen = set()
        for md in pv.get('models', []):
            if md.get('tools') is False: continue
            raw = md['model']
            free_suffix = bool(re.search(r'\sFree$', raw))
            raw = re.sub(r'\sFree$', '', raw)
            if re.search(r'\(contributor\)', raw, re.I): raw = re.sub(r'\s*\(contributor\)', ' Contributor', raw, flags=re.I)
            nm = display_name(raw)
            if (pk, norm(nm), md.get('free')) in seen: continue
            seen.add((pk, norm(nm), md.get('free')))
            iu, ou = md.get('input_usd'), md.get('output_usd')
            fr = md.get('free') or 'none'
            paid = usd_pair(iu, ou)
            if paid is None and md.get('price_original'): paid = str(md['price_original'])
            pn0 = str(md.get('price_note') or '')
            if fr == 'free': access, price = 'Gratuit', 'Gratuit'
            elif pk == 'oc' and pn0.startswith('Uniquement via OpenCode Go'):
                access, price = 'Payant', 'Plan Go uniquement' + (' (décompte ' + paid + ')' if paid else '')
            elif fr == 'free-tier' and pk in OVR.get('trial_only', []):
                access, price = 'Payant', paid or 'Non relevé'
            elif fr == 'free-tier': access, price = 'Gratuit', ('Quota gratuit · sinon ' + paid) if paid else 'Gratuit'
            else: access, price = 'Payant', paid or 'Non relevé'
            notes = []
            po = OVR.get('price', {}).get(pk + '|' + nm)
            if po: price = po
            if fr in ('free', 'free-tier') and access == 'Gratuit': notes.append(OVR.get('free_note', {}).get(pk, 'quota gratuit, limites publiées par le fournisseur'))
            elif fr == 'free-tier': notes.append(OVR.get('trial_note', {}).get(pk, 'crédit d’essai unique pour les nouveaux comptes'))
            if md.get('tools') is None: notes.append(('appel d’outils non confirmé par la documentation officielle', 'tool calling not confirmed by the official documentation'))
            if OVR.get('provider_note', {}).get(pk): notes.append(OVR['provider_note'][pk])
            if pk == 'oc' and 'OpenCode Go' in pn0: GO_ROWS.add(nm)
            pn = str(md.get('price_note') or '')
            if re.search(r'deprecated|déprécié|ancienne génération', pn, re.I): notes.append(('ancienne génération chez ce fournisseur', 'older generation at this provider'))
            for frag in re.split(r';\s*', pn):
                frag = re.sub(r'^Deprecated:\s*', '', frag)
                if po and re.search(r"jusqu'au|à partir du", frag): continue
                if re.search(r"jusqu'au|à partir du|redirig|retir|[Dd]isponibilité limitée|[Ii]nscription requise|[Ll]imited-access|[Pp]romotion|promotionnel", frag):
                    notes.append(frag.strip().rstrip('.'))
            OLDGEN.add((pk, nm)) if re.search(r'deprecated|ancienne génération', pn, re.I) else None
            inh = OVR.get('inherit', {}).get(nm)
            if access == 'Gratuit' and free_suffix: nm_id_suffix = '-free'
            canon = re.findall(r'canonical:\s*([\w.\-]+/[\w.\-]+)', pn0)
            for c in canon:
                cn = OR_BY_SLUG.get(c.split('/', 1)[1].lower())
                if cn and norm(cn) != norm(nm) and 'contributor' not in nm.lower():
                    notes.append(('nommé « %s » chez ce fournisseur, identifiant canonique %s' % (md['model'], c),
                                  'named "%s" at this provider, canonical id %s' % (md['model'], c)))
                    nm = cn
            add_row(nm, pname, pk, access, price, extra_ids=tuple(x for x in [md.get('api_id')] if x), notes=notes, canonical=tuple(canon),
                    inherit_from=inh[0] if inh else None, inherit_why=inh[1] if inh else None, row_source=md.get('source'))
            ROWS[-1]['_pnote'] = pn0
            ROWS[-1]['_up'] = [md['api_id']] if md.get('api_id') else []
        for pl in pv.get('plans', []):
            PLANS_RAW.append((pk, pl))

# ---- models reachable only through a plan (or listed only in a plan)
for po in OVR.get('plan_only', []):
    pk = po['pk']; nm = display_name(po['model'])
    if any(r['provider_key'] == pk and norm(r['model']) == norm(nm) for r in ROWS): continue
    add_row(nm, PROV_NAMES.get(pk, pk), pk, 'Payant', po.get('price', 'Non relevé'), notes=[po['note']] if po.get('note') else [],
            row_source=po.get('source'))

# ---- context window per row: OpenRouter API field; direct providers: "contexte 1M" / "262K contexte" in notes
CTX = re.compile(r'(?:contexte\s*:?\s*(\d+(?:[.,]\d+)?)\s*([KM])\b|\b(\d+(?:[.,]\d+)?)\s*([KM])\s+(?:de\s+)?contexte)', re.I)
for r in ROWS:
    if r.get('_ctx'): continue
    for n in [FR(x) for x in r['_notes']] + [r.get('_pnote') or '']:
        m = CTX.search(n)
        if m:
            num, unit = (m.group(1), m.group(2)) if m.group(1) else (m.group(3), m.group(4))
            r['_ctx'] = int(float(num.replace(',', '.')) * (1e6 if unit.upper() == 'M' else 1e3)); break

# ---------------------------------------------------------------- ordering
_base_scores = sorted(x['score'] for x in AA[BASE].values() if not x['est'])
# Vendor-only placements: soft cap at the median of AA-measured base scores (above it only 10 % of
# the excess counts), so vendor claims alone never reach the upper half yet keep their relative order.
CAP = _base_scores[int(0.5 * (len(_base_scores) - 1))]
def soft_cap(x):
    return x if x <= CAP else CAP + 0.1 * (x - CAP)

# ---- effort levels: the page ranks at a chosen effort (dash param `effort`). AA publishes one score per
# effort level (aa_tables.json -> variants); for a requested level a model uses that level, else the nearest
# higher one it has, else its highest one (all lower). 'reasoning' (a bare reasoning mode) ranks with 'high';
# a variant with no level ('default') is used only when the model has nothing else. A provider may cap the
# level it serves (config/overrides.json -> effort_cap: {provider_key: level}).
EFFORT_LEVELS = ['max', 'xhigh', 'high', 'medium', 'low', 'minimal', 'none']
RANK = {'none': 0, 'minimal': 1, 'low': 2, 'medium': 3, 'high': 4, 'reasoning': 4, 'xhigh': 5, 'max': 6}
LEVEL_NAME = {'max': ('max', 'max'), 'xhigh': ('xhigh', 'xhigh'), 'high': ('high', 'high'), 'medium': ('medium', 'medium'),
              'low': ('low', 'low'), 'minimal': ('minimal', 'minimal'), 'none': ('sans raisonnement', 'non-reasoning'),
              'reasoning': ('mode raisonnement', 'reasoning mode'), 'default': ('niveau unique', 'single level')}
EFFORT_CAP = OVR.get('effort_cap', {})
def row_level(r, L):
    cap = EFFORT_CAP.get(r['provider_key'])
    return cap if cap and RANK.get(cap, 9) < RANK[L] else L
def aa_pick(ver, name, L):
    """The AA record of model `name` in version `ver` at requested effort L (see above)."""
    e = AA[ver][name]
    vs = e.get('variants') or [dict(level='default', variant=e['variant'], score=e['score'], est=e['est'])]
    lv = [v for v in vs if v['level'] != 'default'] or vs
    if len(lv) == 1: return lv[0]
    want = RANK[L]
    best = lambda c: sorted(c, key=lambda v: (v['est'], -v['score']))[0]
    exact = [v for v in lv if RANK.get(v['level'], 4) == want]
    if exact: return best(exact)
    higher = [v for v in lv if RANK.get(v['level'], 4) > want]
    if higher:
        lo = min(RANK.get(v['level'], 4) for v in higher)
        return best([v for v in higher if RANK.get(v['level'], 4) == lo])
    hi = max(RANK.get(v['level'], 4) for v in lv)
    return best([v for v in lv if RANK.get(v['level'], 4) == hi])

def model_key(r, L='max'):
    i = r['_info']; L = row_level(r, L)
    # Independent benchmarks fitted directly on the base version (current ones: Terminal-Bench 4.x, DeepSWE v1.1).
    cur = [B['f'](e['score']) for B, e, k in i['benches'] if B['indep'] and B['f'] and B['anchor_version'] == BASE]
    if i['a52']:
        return aa_pick(BASE, i['a52'], L)['score'], 'Élevée', 'base'
    old = None
    if i['a5'] and 'v5.0.1' in CONV:
        old = CONV['v5.0.1'][0](aa_pick('v5.0.1', i['a5'], L)['score']), 'Élevée', 'aa5'
    elif i['a4'] and 'v4.3.2' in CONV:
        e = aa_pick('v4.3.2', i['a4'], L)
        old = CONV['v4.3.2'][0](e['score']), ('Moyenne' if e['est'] else 'Élevée'), 'aa43'
    if old:
        if not cur: return old
        # Older AA version converted, enriched with current independent benchmarks (AA weighs double).
        return (2 * old[0] + sum(cur)) / (2 + len(cur)), old[1], old[2] + '+bench'
    ind = [B['f'](e['score']) for B, e, k in i['benches'] if B['indep'] and B['f']]
    if ind: return sum(ind) / len(ind), 'Moyenne', 'bench'
    ven = [B['f'](e['score']) for B, e, k in i['benches'] if B['f']]
    if ven: return soft_cap(sum(ven) / len(ven)), 'Faible', 'bench-vendor'
    return None, 'Faible', None

for r in ROWS:
    k, conf, basis = model_key(r)
    r['_key'] = k; r['confidence'] = conf; r['_basis'] = basis
    r['_key_e'] = {L: model_key(r, L)[0] for L in EFFORT_LEVELS}
    i = r['_info']
    if i['a4']: r['aa43'] = aa_pick('v4.3.2', i['a4'], 'max')['score']
    if i['a5']: r['aa5'] = aa_pick('v5.0.1', i['a5'], 'max')['score']
    if basis is None and r['_inherit'][0] is None: r['confidence'] = 'Faible'
    if r['_inherit'][0] and basis and r['confidence'] == 'Élevée': r['confidence'] = 'Moyenne'

# ---- score detail: every published measurement behind a row's score at an effort level, labelled, with its
# value on the base scale and whether it counts, plus the formula and the effort used (both languages).
# Shown when hovering the Score. Recomputes the score from the same rules as model_key and asserts it
# matches, so the two never drift.
def score_detail(r, L='max'):
    i = r['_info']; basis = r['_basis']; parts = []; L = row_level(r, L)
    def lab(fr, en): return {'fr': fr, 'en': en}
    used_levels = []
    def aa_part(ver, name, conv_f, used):
        e = aa_pick(ver, name, L)
        ef = effort(e['variant'])
        if used: used_levels.append(e['level'])
        parts.append(dict(l=lab('AA ' + ver + ((' (' + ef + ')') if ef else '') + (', estimé par AA' if e['est'] else ''),
                                'AA ' + ver + ((' (' + EFFORTS_EN.get(ef, ef) + ')') if ef else '') + (', estimated by AA' if e['est'] else '')),
                          v=e['score'], u='', s=round(conv_f(e['score']), 1) if conv_f else None, used=used))
        return e['score']
    if i['a52']: aa_part(BASE, i['a52'], lambda x: x, basis == 'base')
    if i['a5']: aa_part('v5.0.1', i['a5'], CONV['v5.0.1'][0] if 'v5.0.1' in CONV else None, basis in ('aa5', 'aa5+bench'))
    if i['a4']: aa_part('v4.3.2', i['a4'], CONV['v4.3.2'][0] if 'v4.3.2' in CONV else None, basis in ('aa43', 'aa43+bench'))
    used_vals = []
    for B, e, k in sorted(i['benches'], key=lambda t: t[0]['prio']):
        conv = B['f'](e['score']) if B['f'] else None
        used = conv is not None and ((basis in ('aa5+bench', 'aa43+bench') and B['indep'] and B['anchor_version'] == BASE)
                                     or (basis == 'bench' and B['indep']) or basis == 'bench-vendor')
        if used: used_vals.append(conv)
        decl = not B['indep']
        parts.append(dict(l=lab(B['label'] + (' (déclaré)' if decl else ''), B['label'].replace(' privé', ' private') + (' (vendor-reported)' if decl else '')),
                          v=e['score'], u='%', s=round(conv, 1) if conv is not None else None, used=used))
    n = len(used_vals)
    if basis == 'base':
        f = lab('Indice AA %s mesuré' % BASE, 'Measured AA %s index' % BASE); chk = aa_pick(BASE, i['a52'], L)['score']
    elif basis in ('aa5', 'aa43'):
        v = 'v5.0.1' if basis == 'aa5' else 'v4.3.2'
        f = lab('Indice AA %s converti à l’échelle %s (%d modèles mesurés dans les deux)' % (v, BASE, CONV[v][1]),
                'AA %s index converted to the %s scale (%d models measured in both)' % (v, BASE, CONV[v][1]))
        chk = CONV[v][0](aa_pick(v, i['a5' if basis == 'aa5' else 'a4'], L)['score'])
    elif basis in ('aa5+bench', 'aa43+bench'):
        v = 'v5.0.1' if basis == 'aa5+bench' else 'v4.3.2'
        f = lab('(2 × AA %s converti + %d benchmark%s récent%s converti%s) ÷ %d' % (v, n, 's' if n > 1 else '', 's' if n > 1 else '', 's' if n > 1 else '', 2 + n),
                '(2 × converted AA %s + %d converted recent benchmark%s) ÷ %d' % (v, n, 's' if n > 1 else '', 2 + n))
        chk = (2 * CONV[v][0](aa_pick(v, i['a5' if basis == 'aa5+bench' else 'a4'], L)['score']) + sum(used_vals)) / (2 + n)
    elif basis == 'bench':
        f = lab('Moyenne de %d benchmark%s indépendant%s converti%s à l’échelle %s' % (n, 's' if n > 1 else '', 's' if n > 1 else '', 's' if n > 1 else '', BASE),
                'Mean of %d independent benchmark%s converted to the %s scale' % (n, 's' if n > 1 else '', BASE))
        chk = sum(used_vals) / n
    elif basis == 'bench-vendor':
        m = sum(used_vals) / n
        f = lab('Moyenne des chiffres de l’éditeur convertis (%s), plafonnée à la médiane des modèles mesurés par AA (%s) : au-delà, 10 %% de l’excédent' % (fr_num(m, 1), fr_num(CAP, 1)),
                'Mean of the converted vendor figures (%s), capped at the median of AA-measured models (%s): above it, 10%% of the excess' % (en_num(m, 1), en_num(CAP, 1)))
        chk = soft_cap(m)
    else:
        f = lab('Aucune mesure publiée', 'No published measurement'); chk = None
    if chk is not None: assert abs(chk - r['_key_e'][L if L in r['_key_e'] else 'max']) < 1e-6 or abs(chk - model_key(r, L)[0]) < 1e-6, (r['id'], L, chk)
    # Effort actually used: the requested level, or what the model has (and why).
    eff = None
    if used_levels:
        u = used_levels[0]
        un = LEVEL_NAME.get(u, (u, u))
        if u == L or (u == 'default'):
            eff = lab('Effort : ' + un[0], 'Effort: ' + un[1]) if u != 'default' else lab('Un seul niveau d’effort publié', 'A single effort level published')
        else:
            ln = LEVEL_NAME[L]
            eff = lab('Effort : %s (pas de %s publié pour ce modèle)' % (un[0], ln[0]), 'Effort: %s (no %s published for this model)' % (un[1], ln[1]))
        cap = EFFORT_CAP.get(r['provider_key'])
        if cap and RANK.get(cap, 9) < 6:
            eff['fr'] += ' · plafonné à %s chez ce fournisseur' % LEVEL_NAME[cap][0]; eff['en'] += ' · capped at %s at this provider' % LEVEL_NAME[cap][1]
    inh = None
    if r['_inherit'][0]:
        why = r['_inherit'][1]
        inh = lab('Mesures de %s (%s)' % (r['_inherit'][0], FR(why)), 'Measurements of %s (%s)' % (r['_inherit'][0], T(why)))
    return {'f': f, 'p': parts, 'inh': inh, 'eff': eff}
for r in ROWS:
    d0 = score_detail(r)
    r['_detail'] = json.dumps(d0, ensure_ascii=False)
    # Other effort levels: only where the detail differs from the default (max) one.
    de = {}
    for L in EFFORT_LEVELS[1:]:
        dl = score_detail(r, L)
        if dl != d0: de[L] = dl
    r['_detail_e'] = json.dumps(de, ensure_ascii=False) if de else None

# ---- reduced context: a row whose known context is under half of the same model's largest known
# context elsewhere is a reduced offer; it keeps its own rank, right after the full offers.
def ident0(r):
    i = r['_info']; n = i['a52'] or i['a4'] or i['a5']
    return 'aa:' + n if n else 'n:' + norm(r['model'])
ctx_max = {}
for r in ROWS:
    if r.get('_ctx'): ctx_max[ident0(r)] = max(ctx_max.get(ident0(r), 0), r['_ctx'])
for r in ROWS:
    mx = ctx_max.get(ident0(r))
    r['_reduit'] = bool(r.get('_ctx') and mx and r['_ctx'] < 0.5 * mx)
    r['_ctxmax'] = mx

def fmt_ctx(x):
    return ('%gM' % round(x / 1e6, 1)) if x >= 1e6 else '%dK' % round(x / 1e3)

def price_val(r):
    m = re.findall(r'([\d,]+) \$', r['price'])
    return sum(float(x.replace(',', '.')) for x in m[-2:]) if m else 9e9
ranked = [r for r in ROWS if r['_key'] is not None]
# Equal scores: keep each model's rows together (best model first: free, then cheapest), so the same
# model is never split by another one and the page's "same model in a row = same rank" rule holds.
best_of = {}
for r in ROWS:
    if r['_key'] is None: continue
    k = (r['_key'], r['model']); b = (0 if r['access'] == 'Gratuit' else 1, price_val(r))
    best_of[k] = min(best_of.get(k, b), b)
ranked.sort(key=lambda r: (-r['_key'], best_of[(r['_key'], r['model'])], r['model'], r['_reduit'], 0 if r['access'] == 'Gratuit' else 1, price_val(r), r['provider']))
for n, r in enumerate(ranked, 1): r['order'] = n

# ---------------------------------------------------------------- facts (French + English)
def facts(r):
    """(French, English) facts of one row, items joined by ' · ': what changes the reader's choice beside
    the score (context, access, availability). Scores and how they make the score are in mesures.detail."""
    out = []
    if r['_reduit']:
        out.append(('contexte réduit ici : %s (jusqu’à %s ailleurs)' % (fmt_ctx(r['_ctx']), fmt_ctx(r['_ctxmax'])),
                    'reduced context here: %s (up to %s elsewhere)' % (fmt_ctx(r['_ctx']), fmt_ctx(r['_ctxmax']))))
    for n in r['_notes']:
        if FR(n).startswith('free:') or FR(n).startswith('price:'): continue
        out.append((FR(n), T(n)))
    cap = lambda s: s[0].upper() + s[1:] if s else s
    return cap(' · '.join(x[0] for x in out)), cap(' · '.join(x[1] for x in out))
for r in ROWS: r['facts'], r['_facts_en'] = facts(r)

print('rows', len(ROWS), 'ranked', len(ranked), 'base', BASE, 'anchors', {v: c[1] for v, c in CONV.items()})
for B in BENCH: print('bench', B['label'], '(indépendant)' if B['indep'] else '(déclaré)', 'anchors', B['n_anchor'], ('mapped via %s' % B['anchor_version']) if B['f'] else 'NOT mapped', len(B['table']), 'entries')

# ---------------------------------------------------------------- plans
def first_num(s):
    m = re.search(r'(\d+(?:[.,]\d+)?)', str(s or '').replace(' ', '').replace(' ', ''))
    return float(m.group(1).replace(',', '.')) if m else None

FAMILY_USED = []
def resolve_cover(pk, name, plan):
    """ranking ids of provider pk matching a model name from a plan's cover list."""
    name = re.sub(r'\sFree$', '', name)
    names = [name]
    m = re.match(r'^(.*?)\s*\+\s*(.+)$', name)
    if m: names = [m.group(1), m.group(1) + ' ' + m.group(2)]
    cands = [r for r in ROWS if r['provider_key'] == pk]
    hits = []
    for n in names:
        extra = [x for e in re.findall(r'\(([^)]*)\)', n) for x in re.split(r'[,;]', e) if x.strip()]
        want = set(keys_for(n, extra)) | set(keys_for(display_name(n), extra))
        hits += [r['id'] for r in cands if want & set(keys_for(r['model'])) and r['id'] not in hits]
    if hits: return hits
    fam = re.sub(r'^(famille|derniers modeles|modeles) ', '', norm(drop_paren(name)))
    cur = [r for r in cands if (pk, r['model']) not in OLDGEN and 'contributor' not in r['model'].lower()]
    fh = [r['id'] for r in cur if any((' ' + fam + ' ') in (' ' + k + ' ') for k in keys_for(r['model']))]
    if fh: FAMILY_USED.append(dict(provider_key=pk, plan=plan, family=name, rows=[r['model'] for r in cur if r['id'] in fh]))
    return fh

PLAN_ROWS = []; PLAN_UNRESOLVED = []
by_prov = {}
for pk, pl in PLANS_RAW: by_prov.setdefault(pk, []).append(pl)
for pk, pls in by_prov.items():
    if not any(r['provider_key'] == pk for r in ROWS):
        PLAN_UNRESOLVED.append(dict(provider_key=pk, plan='*', why='fournisseur sans ligne de modèle : plans non repris')); continue
    named = {pl['plan']: pl for pl in pls}
    def cover_names(pl, depth=0):
        o = OVR.get('plan_covers', {}).get(pk + '|' + pl['plan'])
        if o is not None: return o
        out = []
        for n in pl.get('covers') or []:
            m = re.match(r'^idem (.+)$', n.strip(), re.I) or re.search(r'\(comme (.+?)\)', n)
            if m and depth < 3:
                ref = next((q for q in pls if m.group(1).strip().lower() in q['plan'].lower()), None)
                if ref: out += cover_names(ref, depth + 1); continue
            out.append(n)
        return out
    rows_out = []
    for pl in pls:
        if pl.get('covers_all'): covers = 'tous'
        else:
            ids = []
            for n in cover_names(pl):
                if n.strip().lower() in ('auto',) or re.search(r'\bimage\b', n, re.I): continue
                if re.search(r'non list', n, re.I):
                    PLAN_UNRESOLVED.append(dict(provider_key=pk, plan=pl['plan'], why='modèles couverts non listés par le fournisseur : ' + n)); continue
                h = resolve_cover(pk, n, pl['plan'])
                if h: ids += [x for x in h if x not in ids]
                else: PLAN_UNRESOLVED.append(dict(provider_key=pk, plan=pl['plan'], why='modèle couvert sans ligne : ' + n))
            if pk == 'oc' and 'Go' in pl['plan']:
                ids += [r['id'] for r in ROWS if r['provider_key'] == 'oc' and r['model'] in GO_ROWS and r['access'] != 'Gratuit' and r['id'] not in ids]
            covers = ids
        price = pl.get('price') or 'Non relevé'
        rows_out.append(dict(provider_key=pk, plan=pl['plan'], price=price, covers=covers,
                             cli_ok=pl.get('cli_ok') or 'Non relevé', source=pl.get('source') or 'Non relevé',
                             plan_en=T(pl['plan']), price_en='Not found' if price == 'Non relevé' else en_plan_price(price)))
    legacy = OVR.get('legacy_first', {}).get(pk)
    def sort_key(r):
        v = first_num(r['price'])
        return (0 if legacy and r['plan'] == legacy else 1, 1 if v == 0 else 0, v if v is not None else 9e9)
    rows_out.sort(key=sort_key)
    PLAN_ROWS += rows_out

# ---------------------------------------------------------------- official CLIs (work/research/clis.json, references/cli-brief.md)
# A CLI can be marked as installed on the page: its free plan then counts as active (unless the reader chose
# another plan, or none), and the free models of its provider that are usable only through it count as free.
CLI_PATH = P('research', 'clis.json')
CLI_RES = json.load(open(CLI_PATH)) if os.path.exists(CLI_PATH) else {'providers': []}
CLI_ROWS = []; CLI_ONLY = {}; CLI_NONE = []
_plan_names = {(p['provider_key'], p['plan']) for p in PLAN_ROWS}
for pv in CLI_RES.get('providers', []):
    pk = KEYMAP.get(pv['provider_key'], pv['provider_key'])
    if not any(r['provider_key'] == pk for r in ROWS): continue
    if not pv.get('clis'): CLI_NONE.append(pk)
    for c in pv.get('clis') or []:
        fp = c.get('free_plan') if (pk, c.get('free_plan')) in _plan_names else None
        fu = c.get('free_use') or ''
        CLI_ROWS.append(dict(key=c['key'], name=c['name'], provider_key=pk, url=c.get('url') or 'Non relevé',
                             install=c.get('install') or '', free_use=fu, free_use_en=T(fu) if fu else '',
                             free_plan=fp, free_cli_only=c.get('free_models_cli_only') is True, source=c.get('source') or 'Non relevé'))
        if c.get('free_models_cli_only') is True: CLI_ONLY.setdefault(pk, c['key'])
        for pl in PLAN_ROWS:
            if fp and pl['provider_key'] == pk and pl['plan'] == fp: pl['cli'] = c['key']

# ---------------------------------------------------------------- numeric prices, reference price for free rows
PAIR = re.compile(r'([\d]+(?:,[\d]+)?) \$ · ([\d]+(?:,[\d]+)?) \$')
def num_pair(price):
    m = PAIR.search(price or '')
    return (float(m.group(1).replace(',', '.')), float(m.group(2).replace(',', '.'))) if m else None
def ident(r):
    i = r['_info']
    n = i['a52'] or i['a4'] or i['a5']
    return 'aa:' + n if n else 'n:' + norm(r['model'])
for r in ROWS:
    r['_pin'] = num_pair(r['price']); r['_psrc'] = 'ce fournisseur' if r['_pin'] else None
    if r['_pin'] and r['price'].startswith('Plan Go'): r['_psrc'] = 'décompte du plan Go'
for r in ROWS:
    if r['_pin'] or r['price'] != 'Gratuit': continue
    same = [x for x in ROWS if x is not r and ident(x) == ident(r) and x['_pin'] and x['access'] != 'Gratuit' and 'contributor' not in x['model'].lower()]
    pick = next((x for x in same if x['provider_key'] == r['provider_key']), None) \
        or next((x for x in same if x['provider_key'] == 'or'), None) \
        or (min(same, key=lambda x: sum(x['_pin'])) if same else None)
    if pick:
        r['_pin'] = pick['_pin']
        where = 'même fournisseur' if pick['provider_key'] == r['provider_key'] else 'chez ' + pick['provider']
        r['_psrc'] = 'version payante, ' + where
        r['price'] = 'Gratuit · payant : %s (%s)' % (usd_pair(*pick['_pin']), where)
    else:
        r['price'] = 'Gratuit (aucune version payante relevée)'
BASIS = {'base': 'AA ' + BASE, 'aa43': 'AA v4.3.2 convertie', 'aa5': 'AA v5.0.1 convertie',
         'aa43+bench': 'AA v4.3.2 convertie + benchmarks récents', 'aa5+bench': 'AA v5.0.1 convertie + benchmarks récents', 'bench': 'benchmarks indépendants convertis', 'bench-vendor': 'benchmarks déclarés convertis'}
def price_parts(price):
    """(main, sub) of a price text built above, in French and English: the main figure, then the condition in small."""
    m = re.match(r'^Gratuit · payant : (.+) \((.+)\)$', price)
    if m:
        w = m.group(2)
        fr = (m.group(1), 'prix de la version payante (%s)' % w)
        en = (en_price(m.group(1)), 'price of the paid version (%s)' % ('same provider' if w == 'même fournisseur' else re.sub(r'^chez ', 'at ', w)))
        return fr, en
    m = re.match(r'^Quota gratuit · sinon (.+)$', price)
    if m: return (m.group(1), 'au-delà du quota gratuit'), (en_price(m.group(1)), 'beyond the free quota')
    m = re.match(r'^Plan Go uniquement \(décompte (.+)\)$', price)
    if m: return (m.group(1), 'plan Go uniquement, décompté à ce prix'), (en_price(m.group(1)), 'Go plan only, counted at this price')
    if price == 'Gratuit (aucune version payante relevée)': return ('Gratuit', 'aucune version payante relevée'), ('Free', 'no paid version found')
    m = re.match(r'^(.+? \$ · .+? \$) (jusqu’au .+)$', price)
    if m: return (m.group(1), m.group(2)), (en_price(m.group(1)), en_price(' ' + m.group(2)).strip())
    return (price, ''), (en_price(price), '')
MESURES = []
for r in ROWS:
    pin = r['_pin']
    blend = round((3 * pin[0] + pin[1]) / 4, 4) if pin else None
    MESURES.append(dict(id=r['id'], perf=round(r['_key'], 1) if r['_key'] is not None else None, base=BASIS.get(r['_basis']),
                        aa502=aa_pick(BASE, r['_info']['a52'], 'max')['score'] if r['_info']['a52'] else None,
                        perf_e=json.dumps({L: (round(r['_key_e'][L], 1) if r['_key_e'][L] is not None else None) for L in EFFORT_LEVELS}),
                        detail_e=r['_detail_e'],
                        contexte=r.get('_ctx'), reduit=r['_reduit'],
                        prix_entree=pin[0] if pin else None, prix_sortie=pin[1] if pin else None, prix_mixte=blend, prix_source=r['_psrc'],
                        facts_en=r['_facts_en'], price_en=en_price(r['price']), detail=r['_detail'],
                        price_parts=json.dumps(dict(zip(('fr', 'en'), price_parts(r['price']))), ensure_ascii=False),
                        via_cli=CLI_ONLY.get(r['provider_key']) if r['access'] == 'Gratuit' else None))

# ---------------------------------------------------------------- outputs
PUB = [{k: r[k] for k in ('id', 'order', 'model', 'provider', 'provider_key', 'access', 'price', 'aa43', 'aa5', 'confidence', 'facts')}
       for r in sorted(ROWS, key=lambda r: (r['order'] is None, r['order'] or 0, r['model'], r['provider']))]
snaps = AA.get('snapshots', {})
span_txt = ' ; '.join('%s du %s au %s' % (v, fr_date(x[0][:4] + '-' + x[0][4:6] + '-' + x[0][6:8]), fr_date(x[-1][:4] + '-' + x[-1][4:6] + '-' + x[-1][6:8])) for v, x in snaps.items() if x)
meta = [
    {'label': 'Méthode', 'value': "Ordre établi le %s. Base : indice Artificial Analysis %s (meilleur niveau d'effort mesuré). Sans score %s : score v5.0.1 (%d modèles d'ancrage), sinon v4.3.2, converti à l'échelle %s par régression isotone ; sinon Terminal-Bench, DeepSWE, SWE-bench convertis de même. Sans mesure : order null." % (fr_date(RUN_DATE), BASE, BASE, n5, BASE)},
    {'label': 'Sources des scores', 'value': 'Artificial Analysis : API officielle pour %s ; pages publiques archivées par la Wayback Machine (leaderboards/models) pour %s. Terminal-Bench (tbench.ai), SWE-bench (swebench.com), SWE-bench Pro (labs.scale.com), DeepSWE (deepswe.datacurve.ai).' % (BASE, span_txt)},
    {'label': 'Prix', 'value': "Dollars par million de tokens d'entrée puis de sortie, tarif standard, relevés le %s sur l'API OpenRouter et les pages tarifaires officielles. « Non relevé » : aucune source officielle trouvée. Un modèle gratuit affiche aussi le prix de sa version payante." % fr_date(RUN_DATE)},
]
json.dump({'rows': PUB, 'meta': meta}, open(P('out', 'ranking.json'), 'w'), ensure_ascii=False, indent=1)
json.dump({'rows': sorted(MESURES, key=lambda m: m['id']), 'meta': [
    {'label': 'perf', 'value': "Indice d'ordre à l'échelle AA %s : score %s tel quel (aa502) ; sinon score v5.0.1, v4.3.2 ou benchmarks agentiques convertis par régression isotone (voir base). Sert à l'ordre, aux paliers et au rapport qualité-prix." % (BASE, BASE)},
    {'label': 'detail', 'value': "JSON : formule (f), mesures publiées (p : libellé l, valeur v, unité u, valeur convertie à l'échelle de base s, used = compte dans le score) et héritage (inh), en français et en anglais. Affiché au survol du score."},
    {'label': 'perf_e, detail_e', 'value': "JSON : score par niveau d'effort (max, xhigh, high, medium, low, minimal, none) et détail du score là où il diffère de celui du niveau max. Un modèle sans le niveau demandé prend le niveau supérieur le plus proche, sinon son plus haut."},
    {'label': 'price_parts', 'value': "JSON {fr: [montant, condition], en: [...]} : le prix affiché en deux lignes."},
    {'label': 'facts_en, price_en', 'value': "Repères (facts) et prix (price) du jeu ranking, en anglais, pour la page en anglais."},
    {'label': 'prix_mixte', 'value': "Prix mixte en $ par million de tokens : 3 parts d'entrée pour 1 de sortie. Pour un modèle gratuit, prix de sa version payante (prix_source)."}]},
    open(P('out', 'mesures.json'), 'w'), ensure_ascii=False, indent=1)
json.dump({'rows': PLAN_ROWS, 'meta': [{'label': 'Sources', 'value': 'Pages officielles des fournisseurs, relevées le %s (URL dans la colonne source).' % fr_date(RUN_DATE)}]},
          open(P('out', 'plans.json'), 'w'), ensure_ascii=False, indent=1)
json.dump({'rows': CLI_ROWS, 'meta': [{'label': 'Sources', 'value': "CLI officielles des fournisseurs (pages et dépôts officiels, URL dans source), relevées le %s. free_plan : plan gratuit utilisable par la CLI ; free_cli_only : les modèles gratuits du fournisseur ne sont utilisables que par cette CLI. Sans CLI officielle : %s." % (fr_date(RUN_DATE), ', '.join(sorted(CLI_NONE)) or 'aucun')}]},
          open(P('out', 'clis.json'), 'w'), ensure_ascii=False, indent=1)
json.dump(dict(untranslated=sorted(UNTRANSLATED), match=MATCH, or_excluded=OR_EXCLUDED, plan_unresolved=PLAN_UNRESOLVED, family_used=FAMILY_USED, unverified=UNVERIFIED,
               free_tiers=FREE_TIERS, provider_sources={k: sorted(v) for k, v in PROVIDER_SOURCES.items()},
               anchors5=anchors5, anchors={v: c[1] for v, c in CONV.items()}, bench=[dict(label=B['label'], indep=B['indep'], n_anchor=B['n_anchor'], source=B['source']) for B in BENCH]),
          open(P('out', 'match_report.json'), 'w'), ensure_ascii=False, indent=1, default=str)
# ---------------------------------------------------------------- export for Passerelle (docs/TIERS-CONTRACT.md §1)
# One slim file the Passerelle daemon fetches: upstream ids to match its catalog, scores per effort as
# real JSON, access and prices, plans, CLIs and the providers' prompt-cache rules (config/cache.json).
CONF = {'Élevée': 'high', 'Moyenne': 'medium', 'Faible': 'low'}
CLI_OK = {'oui': 'yes', 'partiel': 'partial', 'non': 'no'}
def _access(r):
    if r['access'] != 'Gratuit': return 'paid'
    return 'free_quota' if r['price'].startswith('Quota gratuit') else 'free'
_mes = {m['id']: m for m in MESURES}
_tier_ref = {}
for t, pat in (('fable', r'^Claude Fable 5\.2$'), ('opus', r'^Claude Opus 5\.5$'), ('sonnet', r'^Claude Sonnet 5\.5$'), ('haiku', r'^Claude Haiku 5\.5$')):
    _tier_ref[t] = next((r['id'] for r in ROWS if r['provider_key'] == 'anthropic' and re.match(pat, r['model'])), None)
_claude_id = {t: next((u for u in (next((r for r in ROWS if r['id'] == i), {}).get('_up') or [])), None) for t, i in _tier_ref.items()}
CACHE_PATH = os.path.join(REPO, 'config', 'cache.json')
CACHE = json.load(open(CACHE_PATH)).get('rows', []) if os.path.exists(CACHE_PATH) else []
PASSERELLE = dict(
    version=1, updated_at=RUN_DATE, efforts=EFFORT_LEVELS, tiers=_tier_ref, claude=_claude_id,
    models=[dict(id=r['id'], name=r['model'], provider_key=r['provider_key'], upstream=r.get('_up') or [],
                 perf_e=json.loads(_mes[r['id']]['perf_e']) if r['_key'] is not None else None,
                 confidence=CONF.get(r['confidence'], 'low'), access=_access(r),
                 price_mixed=_mes[r['id']]['prix_mixte'], price_in=_mes[r['id']]['prix_entree'], price_out=_mes[r['id']]['prix_sortie'],
                 context=r.get('_ctx'), via_cli=_mes[r['id']]['via_cli'])
            for r in sorted(ROWS, key=lambda r: r['id'])],
    plans=[dict(provider_key=p['provider_key'], plan=p['plan'], plan_en=p['plan_en'], price=p['price'], price_en=p['price_en'],
                covers='all' if p['covers'] == 'tous' else p['covers'], cli_ok=CLI_OK.get(p['cli_ok'], 'unknown'), cli=p.get('cli'))
           for p in PLAN_ROWS],
    clis=[dict(key=c['key'], name=c['name'], provider_key=c['provider_key'], free_plan=c['free_plan'], free_cli_only=c['free_cli_only'])
          for c in CLI_ROWS],
    cache=CACHE)
json.dump(PASSERELLE, open(P('out', 'passerelle.json'), 'w'), ensure_ascii=False, indent=1)
print('passerelle.json', len(PASSERELLE['models']), 'models,', sum(1 for m in PASSERELLE['models'] if m['upstream']), 'with an upstream id,',
      len(CACHE), 'cache rules; tiers', _tier_ref)
print('plans', len(PLAN_ROWS), 'unresolved', len(PLAN_UNRESOLVED), 'untranslated', len(UNTRANSLATED), '(config/i18n_en.json)')
