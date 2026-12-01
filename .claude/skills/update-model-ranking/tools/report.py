"""Write the run report from work/out/*.json, the research files and the previous dataset
(work/previous/ranking.json, written by `tools/state.py export`).
Usage: python3 -I tools/report.py [--date YYYY-MM-DD] [--lang fr|en]
Writes work/rapport.md (French, default) or work/report.md (English): use the user's language."""
import json, os, sys, collections, datetime, glob, re
# Layout: this script lives in <repo>/.claude/skills/update-model-ranking/tools/. SKILL is the skill
# directory (tools/, config/, template/, reports/, work/); the repo root keeps only .env and data/state.json.
REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))   # = SKILL
ROOT = os.path.join(REPO, 'work')
P = lambda *a: os.path.join(ROOT, *a)
arg = lambda n, d=None: sys.argv[sys.argv.index(n) + 1] if n in sys.argv else d
RUN_DATE = arg('--date', datetime.date.today().isoformat())
LANG = arg('--lang', 'fr')
assert LANG in ('fr', 'en'), '--lang fr|en'
EN = LANG == 'en'
t = lambda fr, en: en if EN else fr
I18N = json.load(open(os.path.join(REPO, 'config', 'i18n_en.json')))
tx = lambda s: I18N.get(s, s) if EN else s   # free texts from the research / config

R = json.load(open(P('out', 'match_report.json')))
rows = json.load(open(P('out', 'ranking.json')))['rows']
plans = json.load(open(P('out', 'plans.json')))['rows']
old = json.load(open(P('previous', 'ranking.json')))['rows'] if os.path.exists(P('previous', 'ranking.json')) else []
AA = json.load(open(P('research', 'aa_tables.json')))
BASE = AA.get('base', 'v4.3.2')
L = []
w = L.append
prov = collections.Counter(r['provider'] for r in rows)
ranked = [r for r in rows if r['order'] is not None]

w(t('# Rapport — classement des modèles pour l’agentique en CLI\n', '# Report — ranking of models for agentic coding in a CLI\n'))
w(t('Relevé du %s. Ce rapport accompagne le tableau de bord : sources, hypothèses, rapprochements douteux et points non vérifiés.\n',
    'Collected on %s. This report goes with the dashboard: sources, assumptions, doubtful matches and unverified points.\n') % RUN_DATE)
w(t('## En bref\n', '## In short\n'))
w(t('- %d lignes (un modèle chez un fournisseur), %d fournisseurs, %d lignes classées, %d en « Non classé ».',
    '- %d rows (one model at one provider), %d providers, %d ranked rows, %d unranked.') % (len(rows), len(prov), len(ranked), len(rows) - len(ranked)))
w(t('- %d plans d’abonnement chez %d fournisseurs.', '- %d subscription plans at %d providers.') % (len(plans), len(set(p['provider_key'] for p in plans))))
w(t('- Lignes par fournisseur : ', '- Rows per provider: ') + ', '.join('%s %d' % (k, v) for k, v in prov.most_common()) + '.')
if R.get('untranslated'):
    w(t('- %d textes sans traduction anglaise (affichés en français sur la page anglaise) : à ajouter dans `config/i18n_en.json`.',
        '- %d texts without an English translation (shown in French on the English page): add them to `config/i18n_en.json`.') % len(R['untranslated']))
w('')

w('## Sources\n')
w('### Artificial Analysis\n')
w(t(AA.get('origin_note', 'Scores Artificial Analysis : voir config/aa.json.'),
    'Base index: Artificial Analysis %s, the current version, read through the official Artificial Analysis API (free key). '
    'Versions v4.3.2 and v5.0.1, shown for information and used to place models without a %s score, are no longer served by the API or the site: '
    'they were read from the public pages archived by the Wayback Machine (`artificialanalysis.ai/leaderboards/models`), whose HTML holds the table data. '
    'For each model, the value kept is the best effort level, and for archived pages, the one from the latest page where it appears.' % (BASE, BASE)) + '\n')
for v, snaps in AA['snapshots'].items():
    w('- **%s** : %s' % (v, ', '.join('[%s](https://web.archive.org/web/%sid_/https://artificialanalysis.ai/leaderboards/models)' % (s[:8], s) for s in snaps)))
w(t('### Benchmarks agentiques\n', '### Agentic benchmarks\n'))
for b in R['bench']:
    w(t('- %s — %s — %d modèles d’ancrage — %s', '- %s — %s — %d anchor models — %s') % (
        b['label'], t('indépendant', 'independent') if b['indep'] else t('déclaré par les éditeurs', 'vendor-reported'), b['n_anchor'], b['source']))
w(t('\n### Fournisseurs\n', '\n### Providers\n'))
w(t('- OpenRouter : `https://openrouter.ai/api/v1/models?supported_parameters=tools` (prix par token convertis en $/M).',
    '- OpenRouter: `https://openrouter.ai/api/v1/models?supported_parameters=tools` (per-token prices converted to $/M).'))
for pk, urls in sorted(R['provider_sources'].items()):
    w('- %s : %s' % (pk, ' · '.join(u for u in urls if u)))
w(t('\nChaque plan garde son URL dans la colonne `source` du jeu « plans ».\n', '\nEach plan keeps its URL in the `source` column of the "plans" dataset.\n'))

w(t('## Méthode et hypothèses\n', '## Method and assumptions\n'))
anchors = ', '.join('%s : %d' % (k, v) for k, v in R.get('anchors', {}).items())
METHOD = [
    ('**Niveau d’effort** : AA publie un score par niveau d’effort (max, xhigh, high…). La page classe au niveau choisi (max par défaut) ; un modèle qui ne publie pas ce niveau prend le niveau supérieur le plus proche, sinon son plus haut. Un score « estimé par AA » n’est retenu que faute de mesure, et il passe la confiance à « Moyenne ».',
     '**Effort level**: AA publishes one score per effort level (max, xhigh, high…). The page ranks at the chosen level (max by default); a model that does not publish it uses the nearest higher level, else its highest. A score "estimated by AA" is used only when nothing is measured, and lowers the confidence to "Medium".'),
    ('**Ordre** : score AA %s (version courante, API officielle) ; à défaut, score v5.0.1 puis v4.3.2 converti à l’échelle %s par régression isotone sur les modèles mesurés dans les deux versions (%s), avec prolongement linéaire aux extrémités ; à défaut, Terminal-Bench / DeepSWE convertis de la même façon (moyenne des benchmarks indépendants, sinon des chiffres déclarés ; un benchmark n’est utilisé qu’avec au moins 6 modèles d’ancrage). Les valeurs converties ne servent qu’à l’ordre et ne sont pas affichées.' % (BASE, BASE, anchors),
     '**Order**: AA %s score (current version, official API); otherwise the v5.0.1, then v4.3.2 score converted to the %s scale by isotonic regression on the models measured in both versions (%s), extended linearly at both ends; otherwise Terminal-Bench / DeepSWE converted the same way (mean of the independent benchmarks, else of the vendor figures; a benchmark is used only with at least 6 anchor models). Converted values only set the order and are never shown.' % (BASE, BASE, anchors)),
    ('**Égalités** : à score égal, les lignes d’un même modèle restent ensemble (gratuit avant payant, puis prix croissant).',
     '**Ties**: at equal score, the rows of one model stay together (free before paid, then by increasing price).'),
    ('**Variantes** : une variante `:free` d’OpenRouter reprend les scores du modèle payant (même identifiant). Les variantes « Contributor » reprennent ceux du modèle de base : même modèle, données partagées contre un tarif réduit.',
     '**Variants**: an OpenRouter `:free` variant takes the paid model’s scores (same id). "Contributor" variants take the base model’s: same model, data shared for a lower price.'),
    ('**Exclusions OpenRouter** : variantes `:batch` (asynchrones, inutilisables en CLI interactive), modèles à sortie image ou audio, classifieur de sécurité.',
     '**OpenRouter exclusions**: `:batch` variants (asynchronous, unusable in an interactive CLI), models with image or audio output, safety classifiers.'),
    ('**Accès** : « Gratuit » = modèle gratuit ou quota gratuit récurrent de l’API. Un crédit d’essai unique ne rend pas un modèle gratuit.',
     '**Access**: "Free" = free model or recurring free API quota. A one-time trial credit does not make a model free.'),
    ('**Plans** : un plan ne rend « Inclus » que les lignes du même fournisseur qu’il couvre. Quand l’éditeur nomme une famille, seules les versions courantes de la famille sont couvertes. Les modèles disponibles seulement par abonnement ont une ligne au prix « Plan uniquement ».',
     '**Plans**: a plan marks as "Included" only the rows of its provider that it covers. When the vendor names a family, only the family’s current versions are covered. Models available only through a subscription get a row priced "Plan only".'),
    ('**Anciens réglages** : un plan enregistré avec la seule clé du fournisseur (`anthropic:ok`) vaut pour le premier plan listé de ce fournisseur (`legacy_first`). Le format courant est `fournisseur.plan:ok|quota`.',
     '**Old settings**: a plan saved with the provider key alone (`anthropic:ok`) applies to that provider’s first listed plan (`legacy_first`). The current format is `provider.plan:ok|quota`.'),
    ('**Prix des modèles gratuits** : chaque ligne gratuite affiche aussi le prix de sa version payante (même fournisseur, sinon OpenRouter, sinon la moins chère ailleurs). Ce prix sert au rapport qualité-prix.',
     '**Price of free models**: each free row also shows its paid version’s price (same provider, else OpenRouter, else the cheapest elsewhere). That price drives value for money.'),
    ('**Paliers Claude** (Fable, Opus, Sonnet, Haiku) : référence = modèle Claude le mieux placé de la famille ; bande = jusqu’à mi-chemin des paliers voisins. Équivalents : 5 au plus dans la bande, classés par rapport qualité-prix ; s’il y en a moins de 3, les plus proches complètent en « repli ».',
     '**Claude tiers** (Fable, Opus, Sonnet, Haiku): reference = best-placed Claude of the family; band = halfway to the neighbouring tiers. Equivalents: up to 5 in band, sorted by value for money; with fewer than 3, the closest models fill in as "fallback".'),
    ('**Qualité-prix** : indice d’ordre ÷ prix mixte (3 parts d’entrée, 1 de sortie), rang parmi les lignes visibles au-dessus du niveau minimum choisi.',
     '**Value for money**: ordering index ÷ blended price (3 parts input, 1 part output), ranked among the visible rows above the chosen minimum level.'),
    ('**Identité d’un modèle** : une ligne n’est rapprochée que par une seule identité pour toutes les sources (identifiant canonique, puis nom, puis identifiant d’API).',
     '**Model identity**: a row is matched through a single identity for every source (canonical id, then name, then API id).'),
    ('**Ex aequo** : un même modèle plusieurs fois d’affilée partage un rang, sans trou, sauf une offre au contexte réduit (moins de la moitié du plus grand contexte connu), classée juste après avec son propre rang.',
     '**Ties in rank**: the same model several times in a row shares one rank, without gaps, except a reduced-context offer (under half of the largest known context), ranked right after with its own rank.'),
    ('**Même modèle sous un autre nom** : un modèle ne reprend les scores d’un autre que si le fournisseur documente qu’il s’agit du même modèle ; confiance au plus « Moyenne ».',
     '**Same model under another name**: a model takes another’s scores only when the provider documents that it is the same model; confidence at most "Medium".'),
    ('**Garde-fous** : un modèle placé sur les seuls chiffres de son éditeur est plafonné à la médiane des scores AA mesurés (au-delà, seuls 10 % de l’excédent comptent) ; un modèle placé via une ancienne version d’AA est ajusté avec les benchmarks indépendants récents (AA compte double).',
     '**Safeguards**: a model placed from vendor figures alone is capped at the median of AA-measured scores (above it only 10% of the excess counts); a model placed from an older AA version is adjusted with recent independent benchmarks (AA counts double).'),
    ('**Langues** : la page est en français et en anglais. Les textes anglais des données viennent du compilateur et de la mémoire de traduction `config/i18n_en.json`.',
     '**Languages**: the page is in French and English. English data texts come from the compiler and the translation memory `config/i18n_en.json`.'),
]
for i, (fr, en) in enumerate(METHOD, 1): w('%d. %s' % (i, t(fr, en)))
w('')

w(t('## Rapprochements douteux (appliqués)\n', '## Doubtful matches (applied)\n'))
seen = set()
d = [m for m in R['match']['doubtful'] if (m['model'], m['aa'], m['version']) not in seen and not seen.add((m['model'], m['aa'], m['version']))]
w(t('| Modèle | Fournisseur | Rapproché de | Version | Motif |', '| Model | Provider | Matched to | Version | Reason |'))
w('|---|---|---|---|---|')
for m in d: w('| %s | %s | %s | %s | %s |' % (m['model'], m['provider'], m['aa'], m['version'], m['kind']))
w('')
w(t('## Non rapprochés\n', '## Unmatched\n'))
w(t('### Avec un nom proche chez AA (non appliqué)\n', '### With a close name at AA (not applied)\n'))
w(t('| Modèle | Fournisseur | Proche v4.3.2 | Proche v5.0.1 |', '| Model | Provider | Close v4.3.2 | Close v5.0.1 |'))
w('|---|---|---|---|')
for m in R['match']['unmatched_near']:
    w('| %s | %s | %s | %s |' % (m['model'], m['provider'], ('%s (%s)' % (m['near_v4'], m['r4'])) if m['near_v4'] else '—', ('%s (%s)' % (m['near_v5'], m['r5'])) if m['near_v5'] else '—'))
w(t('\n### Toujours non classés après recherche ciblée\n', '\n### Still unranked after targeted research\n'))
found = {}
for f in sorted(glob.glob(P('research', 'unranked', 'found_*.json'))):
    for m in json.load(open(f)).get('models', []):
        found[re.sub(r'\s*\(chez [^)]*\)\s*$', '', m['model'])] = m
unr = {}
for r in rows:
    if r['order'] is None: unr.setdefault(r['model'], []).append(r['provider'])
w(t('| Modèle | Fournisseurs | Pourquoi |', '| Model | Providers | Why |'))
w('|---|---|---|')
for mname, provs in sorted(unr.items()):
    fm = found.get(mname) or {}
    why = fm.get('notes') or (t('différent de %s', 'different from %s') % fm['different_from']['model'] if fm.get('different_from')
                              else t('aucune mesure ni chiffre officiel trouvé', 'no measurement or official figure found'))
    w('| %s | %s | %s |' % (mname, ', '.join(sorted(set(provs))), str(why).replace('|', '/').replace('\n', ' ')))
w('')

w(t('## Plans : couverture et limites\n', '## Plans: coverage and limits\n'))
w(t('| Fournisseur | Plan | Prix | Lignes couvertes | CLI tierce | Source |', '| Provider | Plan | Price | Rows covered | Third-party CLI | Source |'))
w('|---|---|---|---|---|---|')
CLI_EN = {'oui': 'yes', 'non': 'no', 'partiel': 'partial', 'Non relevé': 'not found'}
for p in plans:
    w('| %s | %s | %s | %s | %s | %s |' % (p['provider_key'], p.get('plan_en') if EN else p['plan'], p.get('price_en') if EN else p['price'],
                                          t('tous', 'all') if p['covers'] == 'tous' else len(p['covers']),
                                          CLI_EN.get(p['cli_ok'], p['cli_ok']) if EN else p['cli_ok'], p['source']))
w(t('\nCouvertures déduites d’une famille de modèles :\n', '\nCoverage inferred from a model family:\n'))
for f in R['family_used']:
    w('- %s / %s : « %s » → %s' % (f['provider_key'], f['plan'], f['family'], ', '.join(f['rows'])))
w(t('\nNon résolu :\n', '\nUnresolved:\n'))
for u in R['plan_unresolved']:
    w('- %s / %s : %s' % (u['provider_key'], u['plan'], u['why']))
w('')

clis = json.load(open(P('out', 'clis.json')))['rows'] if os.path.exists(P('out', 'clis.json')) else []
if clis:
    w(t('## CLI officielles\n', '## Official CLIs\n'))
    w(t('| Fournisseur | CLI | Plan gratuit | Gratuits seulement par la CLI | Source |', '| Provider | CLI | Free plan | Free models only through the CLI | Source |'))
    w('|---|---|---|---|---|')
    for c in clis:
        w('| %s | %s | %s | %s | %s |' % (c['provider_key'], c['name'], c['free_plan'] or '—', t('oui', 'yes') if c['free_cli_only'] else '—', c['source']))
    res = json.load(open(P('research', 'clis.json'))) if os.path.exists(P('research', 'clis.json')) else {}
    w('')
    for pv in res.get('providers', []):
        if pv.get('notes'): w('- %s : %s' % (pv['provider_key'], pv['notes']))
    w('')
w(t('## Non vérifié\n', '## Not verified\n'))
for src, u in R['unverified']:
    w('- (%s) %s' % (src.replace('.json', ''), u))
w('')

if R.get('untranslated'):
    w(t('## Sans traduction anglaise\n', '## Without an English translation\n'))
    for s in R['untranslated']: w('- %s' % s)
    w('')

w(t('## Changements par rapport à la version précédente\n', '## Changes since the previous version\n'))
newby = {}
for r in rows: newby.setdefault((r['model'], r['provider_key'], r['access'] == 'Gratuit' and r['price'] == 'Gratuit'), r)
w(t('| Modèle | Fournisseur | Champ | Avant | Après |', '| Model | Provider | Field | Before | After |'))
w('|---|---|---|---|---|')
gone = []
for o in old:
    n = newby.get((o['model'], o['provider_key'], o['access'] == 'Gratuit' and o['price'] == 'Gratuit')) or newby.get((o['model'], o['provider_key'], False)) or newby.get((o['model'], o['provider_key'], True))
    if not n: gone.append('%s (%s)' % (o['model'], o['provider'])); continue
    for f in ('aa43', 'aa5', 'price', 'access'):
        if str(o[f]) != str(n[f]): w('| %s | %s | %s | %s | %s |' % (o['model'], o['provider'], f, o[f], n[f]))
w(t('\nEntrées précédentes absentes sous le même nom : ', '\nPrevious entries missing under the same name: ') + (', '.join(gone) if gone else t('aucune', 'none')) + '.\n')

w(t('## Exclusions OpenRouter\n', '## OpenRouter exclusions\n'))
w(', '.join('`%s` (%s)' % (i, why) for i, why in R['or_excluded'] if 'batch' not in why) + '.')
w(t('\n%d variantes `:batch` exclues.', '\n%d `:batch` variants excluded.') % sum(1 for i, why in R['or_excluded'] if 'batch' in why))
name = 'report.md' if EN else 'rapport.md'
open(P(name), 'w').write('\n'.join(L) + '\n')
print(name, len(L), 'lines')
