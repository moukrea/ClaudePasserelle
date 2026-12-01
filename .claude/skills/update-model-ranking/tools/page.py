"""Build the dashboard page from template/index.html, for both targets:
- standalone (default): a full HTML document with template/standalone/ (runtime + styles), served by
  tools/serve.py or exported as a static folder;
- claude.ai artifact (on request): the template alone, as files/index.html (tools/build_publish.py).
Both get the run date filled in French and English."""
import json, os, datetime

SKILL = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
STATE = os.path.join(os.path.dirname(os.path.dirname(os.path.dirname(SKILL))), 'data', 'state.json')   # repo root
DATASETS = ('ranking', 'plans', 'mesures', 'clis')
MOIS = ['janvier', 'février', 'mars', 'avril', 'mai', 'juin', 'juillet', 'août', 'septembre', 'octobre', 'novembre', 'décembre']
MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December']


def date_fr(iso):
    d = datetime.date.fromisoformat(iso[:10]); return '%d %s %d' % (d.day, MOIS[d.month - 1], d.year)


def date_en(iso):
    d = datetime.date.fromisoformat(iso[:10]); return '%d %s %d' % (d.day, MONTHS[d.month - 1], d.year)


def template(iso):
    """template/index.html with the run date filled in both languages."""
    text = open(os.path.join(SKILL, 'template', 'index.html'), encoding='utf-8').read()
    return text.replace('__DATE_FR__', date_fr(iso)).replace('__DATE_EN__', date_en(iso))


def _script_json(obj):
    return json.dumps(obj, ensure_ascii=False).replace('</', '<\\/')


def standalone(iso, title, params):
    """Full HTML document: frame, styles, runtime, page; data is fetched from data/<id>.json."""
    base = os.path.join(SKILL, 'template', 'standalone')
    css = open(os.path.join(base, 'base.css'), encoding='utf-8').read()
    js = open(os.path.join(base, 'runtime.js'), encoding='utf-8').read()
    return ('<!doctype html>\n<html lang="fr">\n<head>\n<meta charset="utf-8">\n'
            '<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">\n'
            '<link rel="icon" href="data:image/svg+xml,%%3Csvg xmlns=%%27http://www.w3.org/2000/svg%%27 viewBox=%%270 0 16 16%%27%%3E%%3Crect x=%%271%%27 y=%%279%%27 width=%%274%%27 height=%%276%%27 fill=%%27%%23b5793f%%27/%%3E%%3Crect x=%%276%%27 y=%%273%%27 width=%%274%%27 height=%%2712%%27 fill=%%27%%23d4a72c%%27/%%3E%%3Crect x=%%2711%%27 y=%%276%%27 width=%%274%%27 height=%%279%%27 fill=%%27%%23a3a8b3%%27/%%3E%%3C/svg%%3E">\n'
            '<title>%s</title>\n<style>\n%s</style>\n<script>window.RK_DEFAULT_PARAMS = %s;</script>\n<script>\n%s</script>\n'
            '</head>\n<body>\n<main class="rk-site">\n%s\n</main>\n<script>rkBoot(%s);</script>\n</body>\n</html>\n') % (
        title.replace('<', '&lt;'), css, _script_json(params), js, template(iso), _script_json(list(DATASETS)))


def load(preview=False):
    """(datasets, run date, title, default params) from data/state.json, or work/out/ with preview."""
    st = json.load(open(STATE, encoding='utf-8')) if os.path.exists(STATE) else {}
    data = {n: st.get('data', {}).get(n) for n in DATASETS}
    iso = st.get('updated_at') or datetime.date.today().isoformat()
    if preview:
        for n in DATASETS:
            p = os.path.join(SKILL, 'work', 'out', n + '.json')
            if os.path.exists(p): data[n] = json.load(open(p, encoding='utf-8'))
        iso = datetime.date.today().isoformat()
    dash = st.get('dash', {})
    title = dash.get('meta', {}).get('title') or 'Classement des modèles pour l’agentique en CLI'
    return data, iso, title, dash.get('params', {})
