// Offline check of the page's calcs and row grouping against compiled data.
// Usage: node tools/check_page.js [template/index.html] [work/out]
// Runs the calcs (paliers, ranked, equivalents, resume) under several settings and
// fails (exit 1) on a throw or a broken invariant.
const fs = require('fs');
const path = require('path');
const repo = path.dirname(__dirname);
const tpl = process.argv[2] || path.join(repo, 'template', 'index.html');
const outDir = process.argv[3] || path.join(repo, 'work', 'out');
const html = fs.readFileSync(tpl, 'utf8');
const src = (html.match(/<script>([\s\S]*?)<\/script>/) || [])[1];
const load = (n) => {
  const p = path.join(outDir, n + '.json');
  if (fs.existsSync(p)) return JSON.parse(fs.readFileSync(p, 'utf8')).rows;
  return JSON.parse(fs.readFileSync(path.join(repo, '..', '..', '..', 'data', 'state.json'), 'utf8')).data[n].rows;
};
const ranking = load('ranking'), plans = load('plans'), mesures = load('mesures');
const MES = Object.fromEntries(mesures.map((m) => [m.id, m]));
const R0 = Object.fromEntries(ranking.map((r) => [r.id, r]));
let params = {};
const calcs = {};
global.dash = { calc: (id, o) => { calcs[id] = o; }, params: () => params, draw: () => {}, onData: () => {}, data: () => ({ status: 'loading', data: [] }), colors: [], setParams: () => {} };
global.document = { querySelectorAll: () => [], createElement: () => ({}), addEventListener: () => {} };
global.window = { addEventListener: () => {} };
global.claude = { use: () => Promise.resolve(null) };
eval(src);
let fail = 0;
const ok = (cond, msg) => { if (!cond) { fail++; console.log('FAIL', msg); } };
// Bilingual page: both dictionaries have the same keys; every row and plan has its English texts.
const I = global.window.rkI18n || {};
ok(I.fr && I.en, 'i18n dictionaries present');
if (I.fr && I.en) {
  Object.keys(I.fr).forEach((k) => ok(k in I.en, 'i18n key missing in en: ' + k));
  Object.keys(I.en).forEach((k) => ok(k in I.fr, 'i18n key missing in fr: ' + k));
}
ranking.forEach((r) => ok(MES[r.id] && MES[r.id].price_en && (!r.facts || MES[r.id].facts_en), 'English facts/price missing for ' + r.id));
plans.forEach((p) => ok(p.plan_en && p.price_en, 'English name/price missing for plan ' + p.plan));
// Score detail: valid JSON with a formula in both languages; a ranked row's score counts at least one measurement.
ranking.forEach((r) => {
  const m = MES[r.id] || {};
  let d = null;
  try { d = JSON.parse(m.detail); } catch (e) { d = null; }
  ok(d && d.f && d.f.fr && d.f.en && Array.isArray(d.p), 'score detail missing or invalid for ' + r.id);
  if (d && r.order !== null) ok(d.p.some((x) => x.used), 'ranked row without a counted measurement: ' + r.id);
  if (d) d.p.forEach((x) => ok(x.l && x.l.fr && x.l.en && typeof x.v === 'number', 'bad measurement in the detail of ' + r.id));
});
['access', 'confidence'].forEach((f) => [...new Set(ranking.map((r) => r[f]))].forEach((v) => ok(I.en && v in I.en, 'no English label for ' + f + ' ' + v)));
[...new Set(plans.map((p) => p.cli_ok))].forEach((v) => ok(I.en && v in I.en, 'no English label for cli_ok ' + v));
ok((html.match(/lang="fr"/g) || []).length === (html.match(/lang="en"/g) || []).length, 'as many French as English static blocks');
const ids = new Set(ranking.map((r) => r.id));
ok(ids.size === ranking.length, 'unique ids');
plans.forEach((p) => { if (Array.isArray(p.covers)) p.covers.forEach((c) => ok(ids.has(c), 'plan ' + p.plan + ' covers unknown id ' + c)); });
const providers = [...new Set(ranking.map((r) => r.provider_key))];
const scenarios = [
  { name: 'defaults', p: { gratuits: '', masques: '', plans: '', plans_actifs: 'oui', tri: 'perf', niveau: 'haiku', effort: 'max' } },
  { name: 'legacy plans', p: { gratuits: '', masques: '', plans: 'anthropic:ok,mistral:quota,oc:ok', plans_actifs: 'oui', tri: 'perf', niveau: 'haiku' } },
  { name: 'free only, qp', p: { gratuits: providers.join(','), masques: '', plans: '', plans_actifs: 'oui', tri: 'qp', niveau: 'sonnet' } },
  { name: 'plans off', p: { gratuits: '', masques: 'or', plans: 'anthropic.max:ok', plans_actifs: 'non', tri: 'qp', niveau: 'aucun' } },
  { name: 'ref openai', p: { gratuits: '', masques: '', plans: '', plans_actifs: 'oui', tri: 'qp', niveau: 'terra', effort: 'max', ref: 'openai' } },
  { name: 'clis none', p: { gratuits: '', masques: '', plans: '', plans_actifs: 'oui', tri: 'perf', niveau: 'haiku', effort: 'max', clis: '', clis_actifs: 'oui' } },
  { name: 'clis all', p: { gratuits: '', masques: '', plans: '', plans_actifs: 'oui', tri: 'perf', niveau: 'haiku', effort: 'max', clis: 'ALLCLIS', clis_actifs: 'oui' } },
  { name: 'effort low', p: { gratuits: '', masques: '', plans: '', plans_actifs: 'oui', tri: 'perf', niveau: 'haiku', effort: 'low' } },
  { name: 'effort none, qp', p: { gratuits: '', masques: '', plans: '', plans_actifs: 'oui', tri: 'qp', niveau: 'sonnet', effort: 'none' } },
];
const clisData = (() => { try { return load('clis'); } catch (e) { return []; } })();
const allClis = clisData.map((c) => c.key).join(',');
for (const sc of scenarios) {
  params = Object.assign({}, sc.p, sc.p.clis === 'ALLCLIS' ? { clis: allClis } : {});
  try {
    const pal = calcs.paliers.fn(ranking, mesures);
    const rk = calcs.ranked.fn(ranking, plans, mesures, pal);
    const eq = calcs.equivalents.fn(rk, ranking, mesures, pal);
    const res = calcs.resume.fn(ranking);
    const acc = {}; rk.forEach((r) => { acc[r.effective_access] = (acc[r.effective_access] || 0) + 1; });
    const perTier = {}; eq.forEach((e) => { perTier[e.palier] = (perTier[e.palier] || 0) + 1; });
    console.log(sc.name.padEnd(14), 'rows', rk.length, JSON.stringify(acc), 'tiers', JSON.stringify(perTier), 'qp ranked', rk.filter((r) => r.value_rank).length);
    ok(pal.length === 4, sc.name + ': 4 reference tiers');
    const fam = global.window.rkFamilies[sc.p.ref || 'anthropic'];
    pal.forEach((pl, i) => { ok(fam.of(pl.model, pl.palier), sc.name + ': tier ' + pl.palier + ' reference ' + pl.model); if (i) ok(pal[i - 1].perf >= pl.perf, sc.name + ': tiers sorted by score'); });
    eq.forEach((e) => ok(!fam.member(R0[e.id].model), sc.name + ': reference family model offered as equivalent ' + e.id));
    Object.keys(perTier).forEach((t) => ok(perTier[t] >= 3 || rk.length < 3, sc.name + ': tier ' + t + ' has >= 3 models'));
    // Equivalents come first, by value for money (no price last); replis after.
    pal.forEach((pl) => {
      const items = eq.filter((e) => e.palier === pl.palier);
      const firstRepli = items.findIndex((e) => e.statut === 'repli');
      ok(firstRepli < 0 || items.slice(firstRepli).every((e) => e.statut === 'repli'), sc.name + ': replis after equivalents in ' + pl.palier);
      const v = items.filter((e) => e.statut !== 'repli').map((e) => (e.valeur === null || e.valeur === undefined ? -1 : e.valeur));
      ok(v.every((x, i) => !i || v[i - 1] >= x), sc.name + ': ' + pl.palier + ' equivalents sorted by value');
      items.forEach((e) => ok(String(e.lignes || '').split(',').includes(e.id) && String(e.lignes).split(',').every((id) => R0[id] && R0[id].model === R0[e.id].model), sc.name + ': ' + pl.palier + ' rows of ' + e.id));
    });
    ok(res[0].lignes === ranking.length, sc.name + ': resume');
    // Ex aequo: the same model several times in a row shares one rank; ranks have no gaps.
    const R = Object.fromEntries(ranking.map((r) => [r.id, r]));
    const ranks = rk.filter((k) => k.global_rank !== null);
    ranks.forEach((k, i) => {
      if (!i) return ok(k.global_rank === 1, sc.name + ': first rank is 1');
      const a = ranks[i - 1], ra = R[a.id], rb = R[k.id];
      const red = (id) => !!(MES[id] || {}).reduit;
      const same = ra.model === rb.model && red(a.id) === red(k.id);
      ok(k.global_rank === a.global_rank + (same ? 0 : 1), sc.name + ': dense rank at ' + rb.model + ' (' + rb.provider + ')');
    });
    // Scores at the chosen effort never increase along the ranked order.
    const eff = sc.p.effort || 'max';
    const pf = (id) => global.window.rkPerfOf(MES[id], eff);
    ranks.forEach((k, i) => { if (i) ok(pf(ranks[i - 1].id) >= pf(k.id) - 1e-9, sc.name + ': score order at ' + R[k.id].model); });
    // A model never reappears after another model in the ranked order (its rows stay together).
    const seenModels = new Set(); let prevModel = null;
    ranks.forEach((k) => { const m = R[k.id].model + ((MES[k.id] || {}).reduit ? ' (réduit)' : ''); if (m !== prevModel) { ok(!seenModels.has(m), sc.name + ': ' + m + ' split by another model'); seenModels.add(m); prevModel = m; } });
    console.log(''.padEnd(14), 'distinct ranks', new Set(ranks.map((k) => k.global_rank)).size, 'for', ranks.length, 'ranked rows');
    if (sc.p.plans_actifs === 'non') ok(!acc['Inclus dans ton plan'], sc.name + ': no plan inclusion when plans are off');
    // CLIs: a free row that needs a CLI is free only when that CLI is installed; a free plan of an installed CLI counts.
    rk.forEach((k) => {
      const via = (MES[k.id] || {}).via_cli;
      if (!via || R[k.id].access !== 'Gratuit') return;
      const on = (params.clis || '').split(',').includes(via);
      ok(k.effective_access === (on ? 'Gratuit' : 'CLI requise'), sc.name + ': CLI-only free row ' + k.id);
    });
    if (sc.p.clis === 'ALLCLIS') plans.filter((p) => p.cli).forEach((p) => {
      const c = Array.isArray(p.covers) ? p.covers : [];
      c.slice(0, 3).forEach((id) => { const k = rk.find((x) => x.id === id); if (k && R[id].access !== 'Gratuit') ok(k.effective_access === 'Inclus dans ton plan', sc.name + ': free plan of an installed CLI covers ' + id); });
    });
  } catch (e) { fail++; console.log('THROW', sc.name, e.stack); }
}
console.log(fail ? fail + ' failure(s)' : 'all checks passed');
process.exit(fail ? 1 : 0);
