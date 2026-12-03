// Tier rows: "Passerelle: <Tier> tier (auto|handpicked)" in Claude Code's /model.
// Everything shown here comes from the daemon (docs/TIERS-CONTRACT.md): the GUI never
// reorders candidates, it only displays tiers.candidates and edits tiers.config.
"use strict";

(() => {
  if (typeof I18N === "undefined") window.I18N = { en: {}, fr: {} };
  Object.assign(I18N.en, {
    tr_title: "Tiers", tr_sub: "Claude first while your quota lasts, then the best model you can reach, at the effort of each request.",
    tr_view_rows: "/model rows", tr_view_internal: "Internal replacements",
    tr_mode_auto: "Auto", tr_mode_handpicked: "Handpicked",
    tr_effort: "Effort", tr_effort_help: "The order changes with the effort Claude Code asks for.",
    e_max: "Max", e_xhigh: "X-high", e_high: "High", e_medium: "Medium", e_low: "Low", e_minimal: "Minimal", e_none: "None",
    tr_row_label: "{tier} tier", tr_in_model: "Shown in /model", tr_not_in_model: "Not in /model",
    tr_band: "Score {low} to {high}", tr_band_top: "Score {low} and up", tr_band_bottom: "Score below {high}", tr_band_ref: "reference {model} · {score}",
    tr_policy: "Order", pol_free_first: "Free and plan first", pol_best_score: "Best score", pol_value: "Value for money",
    pol_free_first_h: "Free, then included in a plan you have, then paid per token; best score first in each group.",
    pol_best_score_h: "Highest score at this effort, whatever it costs.",
    pol_value_h: "Score divided by price, free models first, like the ranking page.",
    tr_claude_native: "native, your claude.ai login", tr_claude_off: "Claude first is off",
    st_available: "available", st_paused_until: "paused until {t}", st_pinned: "in use",
    rs_quota_allowance: "quota spent", rs_quota_credits: "credits spent", rs_rate_limited: "rate limited", rs_overloaded: "overloaded",
    rs_auth_failed: "key refused", rs_host_disabled: "host disabled", rs_host_blocked: "provider blocks Claude Code", rs_no_key: "no key",
    rs_no_host: "no host configured", rs_plan_forbids_cli: "plan forbids third-party CLIs", rs_plan_not_owned: "plan not owned",
    rs_no_tools: "no tool calls", rs_context_too_small: "context too small", rs_cli_required: "needs its CLI", rs_unmatched: "not in the catalog",
    acc_free: "free", acc_free_quota: "free quota", acc_plan: "plan", acc_paid: "credits",
    tr_below: "below the band", tr_below_tip: "Fewer than 3 reachable models in this band: the nearest ones below fill the list.",
    tr_empty_auto: "No reachable model in this band. Connect a host or declare a plan.",
    tr_empty_hand: "Pick the models for this tier; the ranking orders them at each effort.",
    tr_add: "Pick models", tr_remove: "Remove from this tier", tr_excluded: "{n} left out", tr_excluded_one: "1 left out", tr_excluded_other: "{n} left out",
    tr_pick_title: "{tier} tier · handpicked models", tr_pick_sub: "Scores at {effort} effort. The tier a model falls in can change with the effort.",
    tr_pick_search: "Search a model or a host", tr_pick_band: "in {tier}", tr_pick_none: "below Haiku",
    tr_save: "Save", tr_cancel: "Cancel", tr_saved: "Tier rows saved and applied to Claude Code",
    tr_retry: "Try again now", tr_retried: "Pause lifted",
    tr_claude_quota: "Claude Code quota", tr_quota_none: "No Claude Code response seen yet.",
    q_allowed: "available", q_allowed_warning: "almost spent", q_rejected: "spent",
    q_five_hour: "5 hours", q_seven_day: "Week", q_resets: "resets {t}", q_used: "{p} % used",
    tr_ranking: "Ranking", tr_ranking_src_remote: "from GitHub", tr_ranking_src_cache: "cached copy", tr_ranking_src_bundled: "copy shipped with Passerelle",
    tr_ranking_line: "{date} · {src} · {m} of {n} models reachable", tr_ranking_refresh: "Refresh the ranking", tr_ranking_ok: "Ranking refreshed",
    tr_plans: "My plans", tr_plans_title: "Plans you have", tr_plans_help: "A plan makes its models count as included. Plans proven by a connected account are ticked already.",
    tr_plans_implied: "connected account", tr_plans_cli_no: "forbids third-party CLIs", tr_plans_cli_partial: "third-party CLIs partly allowed",
    tr_enable_rows: "Tier rows in /model", tr_enable_rows_h: "Turn off to keep /model to individual models only.",
    tr_claude_first: "Claude Code models", tr_claude_first_h: "Tier rows use the official Claude model of the tier, on your Claude Code subscription, while its quota lasts. Off: they go straight to the other models.",
    cc_plan: "your subscription", cc_models: "Models", cc_address: "Address", cc_native: "native, your claude.ai login",
    cc_foot_on: "Serves the tier rows while your quota lasts", cc_foot_off: "Off: tier rows go straight to the other models",
    cc_on_done: "Claude Code models are back in the tier rows.", cc_off_done: "Claude Code models are off: tier rows use the other models.",
    tr_partial_hint: "Your {list} plan limits use through third-party CLIs, so auto rows leave its models out. Allow it, or add them to a handpicked row.", tr_partial_allow: "Allow anyway",
    tr_partial: "Plans with CLI limits", tr_partial_h: "Let auto rows use plans whose terms only partly allow third-party CLIs (GitHub Copilot). Plans that forbid them stay out.",
    tr_default_effort: "Default effort", tr_default_effort_h: "Effort assumed when a request does not name one.",
    set_ranking: "Tier rows", s_rk_source: "Ranking", s_rk_source_h: "Passerelle fetches the model ranking from GitHub once a day and falls back to its last copy.",
    s_rk_fetched: "Last fetched", s_rk_fetched_h: "When Passerelle last checked GitHub.", s_rk_matched: "Reachable models", s_rk_matched_h: "Ranking models served by one of your enabled hosts.",
    s_rk_error: "Last error",
    tr_settings: "Tier settings", tr_show_more: "Show {n} more", tr_show_less: "Show fewer",
    ov_rows_title: "Tier rows in /model", ov_rows_sub: "What each row would use now, at {effort} effort.", ov_rows_none: "No tier row in /model.",
    ov_rows_open: "Open tiers", ov_serving: "now: {model}", ov_all_paused: "every candidate is paused", ov_pins: "Conversations",
    md_add_hand: "Add to {tier} tier (handpicked)", md_in_hand: "Remove from {tier} tier (handpicked)", md_rank_tip: "Ranking score at {effort} effort; band {tier}",
    ov_pin_line: "{row} → {model}", ov_quota_card: "Claude Code quota", ov_quota_status: "Status", ov_quota_reset: "Resets",
  });
  Object.assign(I18N.fr, {
    tr_title: "Tiers", tr_sub: "Claude d'abord tant que ton quota tient, puis le meilleur modèle que tu peux joindre, à l'effort de chaque requête.",
    tr_view_rows: "Lignes /model", tr_view_internal: "Remplacements internes",
    tr_mode_auto: "Auto", tr_mode_handpicked: "Handpicked",
    tr_effort: "Effort", tr_effort_help: "L'ordre change avec l'effort demandé par Claude Code.",
    e_max: "Max", e_xhigh: "Très haut", e_high: "Haut", e_medium: "Moyen", e_low: "Bas", e_minimal: "Minimal", e_none: "Aucun",
    tr_row_label: "Tier {tier}", tr_in_model: "Visible dans /model", tr_not_in_model: "Absent de /model",
    tr_band: "Score de {low} à {high}", tr_band_top: "Score de {low} et plus", tr_band_bottom: "Score sous {high}", tr_band_ref: "référence {model} · {score}",
    tr_policy: "Ordre", pol_free_first: "Gratuit et forfait d'abord", pol_best_score: "Meilleur score", pol_value: "Rapport qualité/prix",
    pol_free_first_h: "Gratuit, puis inclus dans un forfait que tu as, puis payé au token ; le meilleur score d'abord dans chaque groupe.",
    pol_best_score_h: "Le meilleur score à cet effort, quel qu'en soit le prix.",
    pol_value_h: "Score divisé par le prix, le gratuit en tête, comme la page du classement.",
    tr_claude_native: "natif, ton login claude.ai", tr_claude_off: "Claude d'abord est désactivé",
    st_available: "disponible", st_paused_until: "en pause jusqu'à {t}", st_pinned: "en service",
    rs_quota_allowance: "quota épuisé", rs_quota_credits: "crédits épuisés", rs_rate_limited: "débit limité", rs_overloaded: "surchargé",
    rs_auth_failed: "clé refusée", rs_host_disabled: "hôte désactivé", rs_host_blocked: "le fournisseur bloque Claude Code", rs_no_key: "clé manquante",
    rs_no_host: "aucun hôte configuré", rs_plan_forbids_cli: "forfait interdit aux CLI tierces", rs_plan_not_owned: "forfait non possédé",
    rs_no_tools: "pas d'appels d'outils", rs_context_too_small: "contexte trop petit", rs_cli_required: "demande sa CLI", rs_unmatched: "absent du catalogue",
    acc_free: "gratuit", acc_free_quota: "quota gratuit", acc_plan: "forfait", acc_paid: "crédits",
    tr_below: "sous le palier", tr_below_tip: "Moins de 3 modèles joignables dans ce palier : les plus proches en dessous complètent la liste.",
    tr_empty_auto: "Aucun modèle joignable dans ce palier. Connecte un hôte ou déclare un forfait.",
    tr_empty_hand: "Choisis les modèles de ce tier ; le classement les ordonne à chaque effort.",
    tr_add: "Choisir des modèles", tr_remove: "Retirer de ce tier", tr_excluded: "{n} écartés", tr_excluded_one: "1 écarté", tr_excluded_other: "{n} écartés",
    tr_pick_title: "Tier {tier} · modèles choisis", tr_pick_sub: "Scores à l'effort {effort}. Le palier d'un modèle peut changer avec l'effort.",
    tr_pick_search: "Chercher un modèle ou un hôte", tr_pick_band: "palier {tier}", tr_pick_none: "sous Haiku",
    tr_save: "Enregistrer", tr_cancel: "Annuler", tr_saved: "Lignes tier enregistrées et appliquées à Claude Code",
    tr_retry: "Réessayer maintenant", tr_retried: "Pause levée",
    tr_claude_quota: "Quota Claude Code", tr_quota_none: "Aucune réponse de Claude Code observée pour l'instant.",
    q_allowed: "disponible", q_allowed_warning: "presque épuisé", q_rejected: "épuisé",
    q_five_hour: "5 heures", q_seven_day: "Semaine", q_resets: "reprise {t}", q_used: "{p} % utilisé",
    tr_ranking: "Classement", tr_ranking_src_remote: "depuis GitHub", tr_ranking_src_cache: "copie en cache", tr_ranking_src_bundled: "copie livrée avec Passerelle",
    tr_ranking_line: "{date} · {src} · {m} modèles joignables sur {n}", tr_ranking_refresh: "Actualiser le classement", tr_ranking_ok: "Classement actualisé",
    tr_plans: "Mes forfaits", tr_plans_title: "Tes forfaits", tr_plans_help: "Un forfait fait compter ses modèles comme inclus. Ceux que prouve un compte connecté sont déjà cochés.",
    tr_plans_implied: "compte connecté", tr_plans_cli_no: "interdit aux CLI tierces", tr_plans_cli_partial: "CLI tierces en partie autorisées",
    tr_enable_rows: "Lignes tier dans /model", tr_enable_rows_h: "Désactive pour ne garder que des modèles individuels dans /model.",
    tr_claude_first: "Modèles Claude Code", tr_claude_first_h: "Les lignes tier utilisent le modèle Claude officiel du tier, sur ton abonnement Claude Code, tant que son quota tient. Coupé : elles passent directement aux autres modèles.",
    cc_plan: "ton abonnement", cc_models: "Modèles", cc_address: "Adresse", cc_native: "natif, ton compte claude.ai",
    cc_foot_on: "Sert les lignes tier tant que ton quota tient", cc_foot_off: "Coupé : les lignes tier passent aux autres modèles",
    cc_on_done: "Les modèles Claude Code reviennent dans les lignes tier.", cc_off_done: "Modèles Claude Code coupés : les lignes tier utilisent les autres modèles.",
    tr_partial_hint: "Ton forfait {list} limite l'usage par des CLI tierces : les lignes auto laissent ses modèles de côté. Autorise-le, ou ajoute ses modèles à une ligne handpicked.", tr_partial_allow: "Autoriser quand même",
    tr_partial: "Forfaits limités en CLI", tr_partial_h: "Laisse les lignes auto utiliser les forfaits dont les conditions n'autorisent qu'en partie les CLI tierces (GitHub Copilot). Ceux qui les interdisent restent exclus.",
    tr_default_effort: "Effort par défaut", tr_default_effort_h: "Effort supposé quand une requête n'en précise pas.",
    set_ranking: "Lignes tier", s_rk_source: "Classement", s_rk_source_h: "Passerelle récupère le classement des modèles sur GitHub une fois par jour et garde sa dernière copie en secours.",
    s_rk_fetched: "Dernière vérification", s_rk_fetched_h: "Quand Passerelle a interrogé GitHub pour la dernière fois.", s_rk_matched: "Modèles joignables", s_rk_matched_h: "Modèles du classement servis par un de tes hôtes activés.",
    s_rk_error: "Dernière erreur",
    tr_settings: "Réglages des tiers", tr_show_more: "Voir {n} de plus", tr_show_less: "Voir moins",
    ov_rows_title: "Lignes tier dans /model", ov_rows_sub: "Ce que chaque ligne utiliserait maintenant, à l'effort {effort}.", ov_rows_none: "Aucune ligne tier dans /model.",
    ov_rows_open: "Ouvrir les tiers", ov_serving: "maintenant : {model}", ov_all_paused: "tous les candidats sont en pause", ov_pins: "Conversations",
    md_add_hand: "Ajouter au tier {tier} (handpicked)", md_in_hand: "Retirer du tier {tier} (handpicked)", md_rank_tip: "Score du classement à l'effort {effort} ; palier {tier}",
    ov_pin_line: "{row} → {model}", ov_quota_card: "Quota Claude Code", ov_quota_status: "État", ov_quota_reset: "Reprise",
  });
})();

const _tr = (k, v = {}) => {
  if (typeof tr === "function") return tr(k, v);
  const s = (I18N.fr && I18N.fr[k]) ?? (I18N.en && I18N.en[k]) ?? k;
  return s.replace(/\{(\w+)\}/g, (_, x) => (v[x] ?? ""));
};
const _trn = (base, n, v = {}) => (typeof trn === "function" ? trn(base, n, v) : _tr(n === 1 ? base + "_one" : base + "_other", { n, ...v }));
const _locale = () => (typeof lang !== "undefined" && lang === "en" ? "en-GB" : "fr-FR");

const TIER_ROWS = ["fable", "opus", "sonnet", "haiku"];
const TIER_NAME = { fable: "Fable", opus: "Opus", sonnet: "Sonnet", haiku: "Haiku" };
const TIER_HUE = { fable: "#d4a017", opus: "#7055f0", sonnet: "#0d8c9c", haiku: "#11905e" };
const EFFORTS = ["max", "xhigh", "high", "medium", "low", "minimal", "none"];
const POLICIES = ["free_first", "best_score", "value"];

const TS = { view: "rows", mode: "auto", effort: null, cfg: null, cands: {}, quota: null, ranking: null, loading: false, error: null };

function fmtScore(x) { return x == null ? "—" : Number(x).toLocaleString(_locale(), { minimumFractionDigits: 1, maximumFractionDigits: 1 }); }
function fmtAt(ms) {
  if (!ms) return "—";
  const d = new Date(ms), now = new Date();
  const opts = d.toDateString() === now.toDateString() ? { hour: "2-digit", minute: "2-digit" } : { weekday: "short", hour: "2-digit", minute: "2-digit" };
  return d.toLocaleString(_locale(), opts);
}

/** "OpenAI: GPT-6 Astra" or "Anthropic Claude Fable 5.2" → the model's own name. */
function cleanLabel(label) {
  return String(label || "").replace(/^[^:]{1,40}:\s+/, "").replace(/^(Anthropic|OpenAI|Google|xAI|Mistral AI|Mistral|Meta|DeepSeek|Alibaba|Moonshot AI|MiniMax|Z\.ai)\s+(?=\S)/i, "");
}

/** Fills fields a daemon may not send yet: availability comes with the router's pauses. */
function normCands(d) {
  if (!d) return d;
  d.candidates = (d.candidates || []).map((c) => ({ available: true, pinned_sessions: 0, ...c, label: cleanLabel(c.label), host_label: c.host_label || hostLabel(c.host_id) }));
  d.excluded = (d.excluded || []).map((x) => ({ ...x, label: cleanLabel(x.label) }));
  return d;
}

/** Providers whose plan the user owns but that auto rows skip because the plan limits third-party CLIs. */
function partialPlanProviders() {
  if (TS.mode !== "auto" || TS.cfg?.allow_partial_plans) return [];
  const out = new Map();
  for (const d of Object.values(TS.cands || {})) {
    for (const x of d?.excluded || []) {
      if (x.reason !== "plan_forbids_cli") continue;
      const prov = x.provider_key || x.ranking_id.split("-").pop();
      out.set(prov, PROVIDER_NAME[prov] || prov);
    }
  }
  return [...out.values()];
}

const PROVIDER_NAME = { copilot: "GitHub Copilot", oc: "OpenCode", or: "OpenRouter", xai: "Grok", openai: "ChatGPT", mistral: "Mistral", google: "Google", anthropic: "Anthropic" };

async function loadTierRows() {
  TS.loading = true;
  try {
    const [cfg, quota, ranking, plans] = await Promise.all([call("tiers.config.get"), call("quota.status").catch(() => null), call("ranking.status").catch(() => null), call("plans.get").catch(() => null)]);
    TS.cfg = cfg; TS.quota = quota; TS.ranking = ranking; TS.plans = plans;
    if (!TS.effort) TS.effort = cfg.default_effort || "high";
    const res = await Promise.all(TIER_ROWS.map((t) => call("tiers.candidates", { tier: t, mode: TS.mode, effort: TS.effort }).then(normCands).catch((e) => ({ error: String(e) }))));
    TS.cands = Object.fromEntries(TIER_ROWS.map((t, i) => [t, res[i]]));
    TS.error = null;
  } catch (e) {
    TS.error = String(e);
  }
  TS.loading = false;
}

/** Saves the tier settings, then rewrites /model so rows appear or go at once. */
async function setTierConfig(config) {
  const saved = await call("tiers.config.set", { config });
  await call("picker.apply");
  return saved;
}

async function saveTierConfig(patch) {
  const config = { ...TS.cfg, ...patch };
  await act(async () => {
    TS.cfg = await setTierConfig(config);
    await loadTierRows();
    renderPage();
  }, _tr("tr_saved"));
}

const renderInternalTiers = renderTiers;
// eslint-disable-next-line no-global-assign
renderTiers = function renderTierPage() {
  const root = $("page-in");
  const view = segmented({
    value: TS.view,
    options: [{ value: "rows", label: _tr("tr_view_rows") }, { value: "internal", label: _tr("tr_view_internal") }],
    onChange: (v) => { TS.view = v; renderPage(); },
  });
  if (TS.view === "internal") {
    renderInternalTiers();
    root.prepend(el("div", { class: "tr-viewbar" }, view));
    return;
  }
  if (!TS.cfg && !TS.loading) {
    fill(root, pageHead(_tr("tr_title"), _tr("tr_sub"), []), el("div", { class: "calm" }, el("span", { class: "ic" }, icon("route")), el("span", { text: "…" })));
    loadTierRows().then(() => { if (page === "tiers") renderPage(); });
    return;
  }
  if (TS.error && !TS.cfg) {
    fill(root, pageHead(_tr("tr_title"), _tr("tr_sub"), []), el("div", { class: "hint" }, icon("alert"), el("span", { text: TS.error })));
    return;
  }
  const head = pageHead(_tr("tr_title"), _tr("tr_sub"), [
    TS.plans ? headBtn("key", _tr("tr_plans"), () => openPlans()) : null,
    headBtn("refresh", _tr("tr_ranking_refresh"), () => act(async () => { TS.ranking = await call("ranking.refresh"); await loadTierRows(); renderPage(); }, _tr("tr_ranking_ok"))),
    headBtn("gear", _tr("tr_settings"), () => openTierSettings()),
  ]);
  const controls = el("div", { class: "toolbar tr-toolbar" },
    view,
    segmented({
      value: TS.mode,
      options: [{ value: "auto", label: _tr("tr_mode_auto") }, { value: "handpicked", label: _tr("tr_mode_handpicked") }],
      onChange: async (v) => { TS.mode = v; await loadTierRows(); renderPage(); },
    }),
    el("div", { class: "pills tr-efforts", role: "radiogroup", "aria-label": _tr("tr_effort"), "data-tip": _tr("tr_effort_help") },
      ...EFFORTS.map((e) => el("button", {
        type: "button", class: e === TS.effort ? "sel" : "", role: "radio", "aria-checked": String(e === TS.effort),
        onclick: async () => { TS.effort = e; await loadTierRows(); renderPage(); },
      }, _tr("e_" + e)))),
  );
  const partial = partialPlanProviders();
  const partialHint = partial.length ? el("div", { class: "hint" },
    icon("alert"),
    el("span", { text: _tr("tr_partial_hint", { list: partial.join(", ") }) }),
    el("button", { class: "btn", type: "button", onclick: () => saveTierConfig({ allow_partial_plans: true }) }, _tr("tr_partial_allow"))) : null;
  fill(root, head, statusStrip(), controls, partialHint,
    TS.cfg.enabled ? null : el("div", { class: "hint" }, icon("alert"), el("span", { text: _tr("tr_not_in_model") + " · " + _tr("tr_enable_rows_h") })),
    el("div", { class: "cards tiers tr-cards" }, ...TIER_ROWS.map(tierRowCard)));
};

function statusStrip() {
  const q = TS.quota?.anthropic;
  const r = TS.ranking;
  const meter = (label, w) => {
    if (!w) return null;
    const p = Math.round((w.utilization || 0) * 100);
    const h = p >= 90 ? 8 : p >= 75 ? 35 : 150;
    return el("div", { class: "meter tr-q" },
      el("div", { class: "m-top" }, el("span", { class: "m-name", text: label }), el("span", { class: "m-val" }, `${p}`, el("small", { text: " %" }))),
      el("div", { class: "track" }, el("div", { class: "fill", style: `width:${Math.max(1.5, Math.min(100, p))}%;--h:${h}` })),
      el("div", { class: "muted small", text: _tr("q_resets", { t: fmtAt(w.resets_at) }) }));
  };
  const qState = q?.status ? badge(_tr("q_" + q.status), q.status === "allowed" ? "go dot" : q.status === "rejected" ? "warn" : "caution") : badge("—");
  const quotaCard = el("article", { class: "card plain tr-strip tr-status" },
    el("div", { class: "tr-strip-head" },
      el("div", { class: "avatar", style: "--hue:#e0532d" }, icon("spark")),
      el("div", { class: "c-id" }, el("div", { class: "c-name", text: _tr("tr_claude_quota") }), el("div", { class: "c-state" }, qState)),
      q?.status === "rejected" ? el("button", { class: "btn sm", type: "button", onclick: () => retry("anthropic") }, icon("refresh"), _tr("tr_retry")) : null),
    q?.status ? el("div", { class: "tr-qs" }, meter(_tr("q_five_hour"), q.five_hour), meter(_tr("q_seven_day"), q.seven_day))
      : el("p", { class: "muted small", text: _tr("tr_quota_none") }));
  const rankLine = r ? el("div", { class: "tr-rankline muted small" },
    icon("activity"),
    el("span", { text: _tr("tr_ranking") + " · " + _tr("tr_ranking_line", { date: r.updated_at, src: _tr("tr_ranking_src_" + r.source), m: r.matched, n: r.models }) }),
    r.error ? badge(r.error, "warn") : null) : null;
  quotaCard.append(rankLine || "");
  return quotaCard;
}

function stateBadge(c) {
  if (c.available) return c.pinned_sessions ? badge(_tr("st_pinned"), "acc dot") : badge(_tr("st_available"), "go");
  const why = c.reason ? _tr("rs_" + c.reason) : "";
  return tipped(badge(c.paused_until ? _tr("st_paused_until", { t: fmtAt(c.paused_until) }) : why, c.reason === "auth_failed" ? "warn" : "caution"), why);
}

function cacheTip(c) {
  const k = c.cache;
  if (!k) return null;
  const bits = [k.mode, k.ttl_s ? `TTL ${Math.round(k.ttl_s / 60)} min` : null, k.effort_breaks === true ? "effort → cache lost" : k.effort_breaks === false ? "effort keeps cache" : null].filter(Boolean);
  return "Cache · " + bits.join(" · ");
}

function tierRowCard(t) {
  const data = TS.cands[t] || {};
  const cfg = TS.cfg;
  const auto = TS.mode === "auto";
  const shown = cfg.enabled && (auto ? cfg.auto[t] : (cfg.handpicked[t] || []).length > 0);
  const b = data.band;
  const bandText = b ? (b.high == null ? _tr("tr_band_top", { low: fmtScore(b.low) }) : b.low == null ? _tr("tr_band_bottom", { high: fmtScore(b.high) }) : _tr("tr_band", { low: fmtScore(b.low), high: fmtScore(b.high) })) : "";
  const list = data.candidates || [];
  const rowToggle = auto ? toggle({ checked: !!cfg.auto[t], onChange: (v) => saveTierConfig({ auto: { ...cfg.auto, [t]: v } }) }) : null;
  const head = el("div", { class: "c-head" },
    el("div", { class: "avatar", style: `--hue:${TIER_HUE[t]}` }, el("span", { class: "tr-letter", text: TIER_NAME[t][0] })),
    el("div", { class: "c-id" },
      el("div", { class: "c-name ellipsis", text: `Passerelle: ${TIER_NAME[t]} tier (${auto ? "auto" : "handpicked"})`, "data-tip": shown ? _tr("tr_in_model") : _tr("tr_not_in_model") }),
      el("div", { class: "c-state" },
        badge(shown ? _tr("tr_in_model") : _tr("tr_not_in_model"), shown ? "acc" : ""),
        b ? tipped(badge(bandText), _tr("tr_band_ref", { model: "Claude " + TIER_NAME[t], score: fmtScore(b.ref_score) })) : null)),
    rowToggle ? el("div", { class: "c-top" }, tipped(rowToggle, shown ? _tr("tr_in_model") : _tr("tr_not_in_model"))) : null);

  const policyRow = auto ? el("div", { class: "fact tr-policy" },
    el("span", { class: "name", text: _tr("tr_policy") }),
    select({
      value: cfg.policy[t],
      options: POLICIES.map((p) => ({ value: p, label: _tr("pol_" + p), help: _tr("pol_" + p + "_h") })),
      onChange: (v) => saveTierConfig({ policy: { ...cfg.policy, [t]: v } }),
    })) : null;

  const claude = data.claude;
  const claudeRow = claude ? el("div", { class: "tr-cand native" + (claude.available ? "" : " off") },
    el("span", { class: "tr-rank", text: "0" }),
    el("div", { class: "tr-who" },
      el("div", { class: "tr-name ellipsis", text: claudeName(claude.model), "data-tip": claude.model }),
      el("div", { class: "muted small ellipsis", text: _tr("tr_claude_native") })),
    el("span", { class: "tr-score muted", text: "" }),
    claude.available ? badge(_tr("st_available"), "go") : tipped(badge(_tr("st_paused_until", { t: fmtAt(claude.paused_until) }), "caution"), claude.reason ? _tr("rs_" + claude.reason) : ""),
  ) : null;

  const expanded = TS.expanded?.has(t);
  const shownList = expanded ? list : list.slice(0, 8);
  const rows = shownList.map((c, i) => {
    const more = el("button", { class: "icon-btn tr-more", type: "button", "aria-label": "Options" }, icon("more"));
    more.onclick = (e) => {
      e.stopPropagation();
      menu(more, [
        !c.available ? { label: _tr("tr_retry"), icon: "refresh", onClick: () => retry(c.key) } : null,
        !auto ? { label: _tr("tr_remove"), icon: "trash", danger: true, onClick: () => saveTierConfig({ handpicked: { ...cfg.handpicked, [t]: cfg.handpicked[t].filter((k) => k !== c.key) } }) } : null,
        { label: c.key, icon: "box", onClick: () => copyText(c.key) },
      ]);
    };
    return el("div", { class: "tr-cand" + (c.available ? "" : " off") + (c.in_band ? "" : " below") },
      el("span", { class: "tr-rank", text: String(i + 1) }),
      el("div", { class: "tr-who" },
        el("div", { class: "tr-name ellipsis", text: c.label, "data-tip": c.label, "data-tip-sub": c.key }),
        el("div", { class: "muted small ellipsis" },
          el("span", { text: c.host_label }),
          " · ",
          tipped(el("span", { class: "tr-acc " + c.access, text: c.access === "plan" && c.plan ? `${_tr("acc_plan")} ${c.plan.plan}` : _tr("acc_" + c.access) }), cacheTip(c)),
          c.in_band ? null : tipped(el("span", { class: "tr-below", text: " · " + _tr("tr_below") }), _tr("tr_below_tip")))),
      el("span", { class: "tr-score", text: fmtScore(c.score) }),
      stateBadge(c),
      more);
  });

  const empty = !list.length ? el("div", { class: "calm tr-empty" }, el("span", { class: "ic" }, icon(auto ? "alert" : "plus")), el("span", { text: _tr(auto ? "tr_empty_auto" : "tr_empty_hand") })) : null;
  const excluded = data.excluded || [];
  const exDetails = excluded.length ? el("details", { class: "tr-ex" },
    el("summary", { text: _trn("tr_excluded", excluded.length) }),
    el("div", { class: "tr-ex-list" }, ...dedupe(excluded).map((x) => el("div", { class: "tr-ex-row" },
      el("span", { class: "ellipsis", text: x.label, "data-tip": x.key || x.ranking_id }),
      el("span", { class: "muted small", text: _tr("rs_" + x.reason) }))))) : null;

  const foot = el("div", { class: "c-foot" },
    exDetails || el("span"),
    !auto ? el("button", { class: "btn flat sm", type: "button", onclick: () => openPicker(t) }, icon("plus"), _tr("tr_add")) : null);

  return el("article", { class: "card form-card tr-card" + (shown ? " active" : ""), style: `--hue:${TIER_HUE[t]}` },
    head,
    el("div", { class: "c-body" }, policyRow, el("div", { class: "tr-list" }, claudeRow, ...rows,
      list.length > 8 ? el("button", { class: "btn flat sm tr-moreall", type: "button", onclick: () => {
        TS.expanded ||= new Set(); if (expanded) TS.expanded.delete(t); else TS.expanded.add(t); renderPage();
      } }, expanded ? _tr("tr_show_less") : _tr("tr_show_more", { n: list.length - 8 })) : null), empty),
    foot);
}

/** "claude-opus-5-5" → "Claude Opus 5.5". */
function claudeName(id) {
  const m = /^claude-([a-z]+)-(\d+)(?:-(\d+))?/.exec(id || "");
  return m ? `Claude ${m[1][0].toUpperCase()}${m[1].slice(1)} ${m[2]}${m[3] ? "." + m[3] : ""}` : id;
}

function dedupe(xs) {
  const seen = new Set();
  return xs.filter((x) => { const k = x.label + "|" + x.reason; if (seen.has(k)) return false; seen.add(k); return true; });
}

async function retry(key) {
  await act(async () => { TS.quota = await call("quota.clear", { key }); await loadTierRows(); renderPage(); }, _tr("tr_retried"));
}

async function openPicker(t) {
  let models = [];
  try { models = (await call("tiers.models", { effort: TS.effort })).map((m) => ({ ...m, label: cleanLabel(m.label) })); } catch (e) { toast(String(e), "bad"); return; }
  const chosen = new Set(TS.cfg.handpicked[t] || []);
  const search = el("input", { type: "search", placeholder: _tr("tr_pick_search"), class: "tr-search" });
  const list = el("div", { class: "tr-pick-list" });
  const paint = () => {
    const q = search.value.trim().toLowerCase();
    const rows = models.filter((m) => !q || (m.label + " " + (m.host_label || m.host_id)).toLowerCase().includes(q))
      .sort((a, b) => (b.tier === t) - (a.tier === t) || (b.score ?? -1) - (a.score ?? -1));
    fill(list, ...rows.slice(0, 120).map((m) => {
      const cb = toggle({ checked: chosen.has(m.key), onChange: (v) => { if (v) chosen.add(m.key); else chosen.delete(m.key); } });
      return el("div", { class: "tr-pick" + (m.tier === t ? " here" : "") },
        cb,
        el("div", { class: "tr-who" },
          el("div", { class: "tr-name ellipsis", text: m.label, "data-tip-sub": m.key }),
          el("div", { class: "muted small ellipsis", text: `${m.host_label || m.host_id} · ${_tr("acc_" + m.access)}` })),
        badge(m.tier ? _tr("tr_pick_band", { tier: TIER_NAME[m.tier] }) : _tr("tr_pick_none"), m.tier === t ? "acc" : ""),
        el("span", { class: "tr-score", text: fmtScore(m.score) }));
    }));
  };
  search.addEventListener("input", paint);
  paint();
  modal({
    title: _tr("tr_pick_title", { tier: TIER_NAME[t] }),
    wide: true,
    body: el("div", { class: "tr-picker" }, el("p", { class: "muted small", text: _tr("tr_pick_sub", { effort: _tr("e_" + TS.effort) }) }), search, list),
    actions: [
      { label: _tr("tr_cancel") },
      { label: _tr("tr_save"), primary: true, onClick: () => saveTierConfig({ handpicked: { ...TS.cfg.handpicked, [t]: [...chosen] } }) },
    ],
  });
}

async function openPlans() {
  let p;
  try { p = await call("plans.get"); } catch (e) { toast(String(e), "bad"); return; }
  const owned = new Set(p.owned.map((x) => x.provider_key + "|" + x.plan));
  const implied = new Set(p.implied.map((x) => x.provider_key + "|" + x.plan));
  const byProv = {};
  for (const pl of p.available) (byProv[pl.provider_key] ||= []).push(pl);
  const en = typeof lang !== "undefined" && lang === "en";
  const body = el("div", { class: "tr-plans" },
    el("p", { class: "muted small", text: _tr("tr_plans_help") }),
    ...Object.entries(byProv).sort(([a], [b]) => a.localeCompare(b)).map(([pk, pls]) => el("div", { class: "tr-plan-group" },
      el("div", { class: "tr-plan-prov", text: pk }),
      ...pls.map((pl) => {
        const k = pk + "|" + pl.plan;
        const isImplied = implied.has(k);
        const cb = toggle({ checked: owned.has(k) || isImplied, disabled: isImplied, onChange: (v) => { if (v) owned.add(k); else owned.delete(k); } });
        const warn = pl.cli_ok === "no" ? _tr("tr_plans_cli_no") : pl.cli_ok === "partial" ? _tr("tr_plans_cli_partial") : "";
        return el("div", { class: "tr-plan" },
          cb,
          el("span", { class: "tr-name", text: en ? pl.plan_en || pl.plan : pl.plan }),
          el("span", { class: "muted small", text: en ? pl.price_en || pl.price : pl.price }),
          isImplied ? badge(_tr("tr_plans_implied"), "go") : warn ? badge(warn, pl.cli_ok === "no" ? "warn" : "caution") : null);
      }))));
  modal({
    title: _tr("tr_plans_title"), wide: true, body,
    actions: [
      { label: _tr("tr_cancel") },
      { label: _tr("tr_save"), primary: true, onClick: () => act(async () => {
        await call("plans.set", { owned: [...owned].map((k) => { const [provider_key, plan] = k.split("|"); return { provider_key, plan }; }) });
        await loadTierRows(); renderPage();
      }, _tr("tr_saved")) },
    ],
  });
}

function openTierSettings() {
  const cfg = { ...TS.cfg };
  const body = el("div", { class: "pane" },
    settingsRow(_tr("tr_enable_rows"), _tr("tr_enable_rows_h"), toggle({ checked: cfg.enabled, onChange: (v) => { cfg.enabled = v; } })),
    settingsRow(_tr("tr_claude_first"), _tr("tr_claude_first_h"), toggle({ checked: cfg.claude_first, onChange: (v) => { cfg.claude_first = v; } })),
    settingsRow(_tr("tr_partial"), _tr("tr_partial_h"), toggle({ checked: cfg.allow_partial_plans, onChange: (v) => { cfg.allow_partial_plans = v; } })),
    settingsRow(_tr("tr_default_effort"), _tr("tr_default_effort_h"), select({ value: cfg.default_effort || "high", options: EFFORTS.map((e) => ({ value: e, label: _tr("e_" + e) })), onChange: (v) => { cfg.default_effort = v; } })),
  );
  modal({
    title: _tr("tr_settings"), body,
    actions: [{ label: _tr("tr_cancel") }, { label: _tr("tr_save"), primary: true, onClick: () => saveTierConfig({ enabled: cfg.enabled, claude_first: cfg.claude_first, allow_partial_plans: cfg.allow_partial_plans, default_effort: cfg.default_effort }) }],
  });
}


// ---------- overview pieces (used by renderOverview in app.js) ----------
const OV = { at: 0, cfg: null, quota: null, cands: {}, pins: [], loading: false };

async function loadOverviewTiers(force = false) {
  if (OV.loading || (!force && Date.now() - OV.at < 15000)) return false;
  OV.loading = true;
  try {
    const [cfg, quota, pins, ranking] = await Promise.all([call("tiers.config.get"), call("quota.status").catch(() => null), call("sessions.pins").catch(() => []), call("ranking.status").catch(() => null)]);
    const effort = cfg.default_effort || "high";
    const rows = TIER_ROWS.filter((t) => cfg.enabled && cfg.auto[t]);
    const res = await Promise.all(rows.map((t) => call("tiers.candidates", { tier: t, mode: "auto", effort }).then(normCands).catch(() => null)));
    Object.assign(OV, { cfg, quota, pins, ranking, cands: Object.fromEntries(rows.map((t, i) => [t, res[i]])), at: Date.now() });
    const claude = {};
    for (const [i, t] of rows.entries()) if (res[i]?.claude?.model) claude[t] = res[i].claude.model;
    if (Object.keys(claude).length) OV.claude = claude;
  } catch { OV.cfg = null; }
  OV.loading = false;
  return true;
}

/** Overview card: the Claude Code quota the router reads from Anthropic's headers. */
function quotaOverviewCard() {
  const q = OV.quota?.anthropic;
  const w = q && (q.claim === "seven_day" ? q.seven_day : q.five_hour);
  const pct = (x) => x ? `${Math.round((x.utilization || 0) * 100)} %` : "—";
  return overviewCard({
    iconName: "spark", hue: "#e0532d", title: _tr("ov_quota_card"),
    badges: [q?.status ? badge(_tr("q_" + q.status), q.status === "allowed" ? "go dot" : q.status === "rejected" ? "warn" : "caution") : badge("—")],
    body: el("div", { class: "facts" },
      fact(_tr("q_five_hour"), pct(q?.five_hour)),
      fact(_tr("q_seven_day"), pct(q?.seven_day)),
      fact(_tr("ov_quota_reset"), w ? fmtAt(w.resets_at) : "—"),
      fact(_tr("tr_ranking"), OV.ranking?.updated_at || "—"),
    ),
    foot: q?.status === "rejected"
      ? el("button", { class: "btn flat", type: "button", onclick: () => retry("anthropic").then(() => loadOverviewTiers(true)).then(renderPage) }, icon("refresh"), _tr("tr_retry"))
      : el("button", { class: "btn flat", type: "button", onclick: () => go("tiers") }, icon("route"), _tr("ov_rows_open")),
  });
}

/** Overview panel: each (auto) tier row and the model it would serve now. */
function tierRowsOverview() {
  if (!OV.cfg) return null;
  const effort = OV.cfg.default_effort || "high";
  const rows = Object.entries(OV.cands);
  const body = rows.length ? rows.map(([t, d]) => {
    const first = d?.claude?.available ? { label: claudeName(d.claude.model), host_label: _tr("tr_claude_native"), native: true }
      : (d?.candidates || []).find((c) => c.available);
    return el("div", { class: "prow tr-ov" },
      el("div", { style: "min-width:0" },
        el("div", { class: "model-name ellipsis", text: `Passerelle: ${TIER_NAME[t]} tier (auto)` }),
        el("div", { class: "muted small ellipsis", text: first ? _tr("ov_serving", { model: first.label }) + " · " + first.host_label : _tr("ov_all_paused") })),
      first ? badge(first.native ? "Claude" : _tr("acc_" + first.access), first.native ? "acc" : first.access === "paid" ? "" : "go") : badge(_tr("ov_all_paused"), "caution"),
      el("span", { class: "tr-score", text: first && !first.native ? fmtScore(first.score) : "" }));
  }) : [el("div", { class: "prow tr-ov" }, el("span", { class: "muted", text: _tr("ov_rows_none") }))];
  const rowName = (row) => { const m = /(?:tier\/|claude-tier-)(\w+)-(auto|handpicked)$/.exec(row || ""); return m ? `${TIER_NAME[m[1]]} (${m[2]})` : row; };
  const pinModel = (key) => key === "native" || key === "anthropic" ? "Claude" : (typeof modelByKey === "function" && modelByKey(key)?.label) || key.split("/").slice(1).join("/");
  const pins = [...(OV.pins || [])].sort((a, b) => (b.last_used || 0) - (a.last_used || 0)).slice(0, 5)
    .map((p) => el("div", { class: "muted small ellipsis", text: _tr("ov_pin_line", { row: rowName(p.row), model: cleanLabel(pinModel(p.key)) }) + " · " + fmtAt(p.last_used) }));
  return [
    el("div", { class: "sec-row" },
      el("h2", { class: "sec", text: _tr("ov_rows_title") }),
      el("span", { class: "muted small", text: _tr("ov_rows_sub", { effort: _tr("e_" + effort) }) })),
    el("div", { class: "panel" }, ...body),
    pins.length ? el("div", { class: "tr-pins" }, el("div", { class: "tr-pins-h", text: _tr("ov_pins") }), ...pins) : null,
  ];
}


// ---------- models page pieces (used by renderModels in app.js) ----------
const RANK = { at: 0, effort: null, map: new Map(), cfg: null, loading: false };

async function loadRankMap(force = false) {
  if (RANK.loading || (!force && Date.now() - RANK.at < 60000)) return false;
  RANK.loading = true;
  try {
    const cfg = await call("tiers.config.get");
    const effort = cfg.default_effort || "high";
    const models = await call("tiers.models", { effort });
    Object.assign(RANK, { cfg, effort, map: new Map(models.map((m) => [m.key, m])), at: Date.now() });
  } catch { /* the daemon predates tier rows: no chip */ }
  RANK.loading = false;
  return true;
}

/** Score and band chip for a catalog model, from the ranking. */
function rankChip(key) {
  const m = RANK.map.get(key);
  if (!m || m.score == null) return null;
  const tierName = m.tier ? TIER_NAME[m.tier] : _tr("tr_pick_none");
  return tipped(badge(m.tier ? `${TIER_NAME[m.tier]} · ${fmtScore(m.score)}` : fmtScore(m.score), m.tier ? "acc" : ""), _tr("md_rank_tip", { effort: _tr("e_" + RANK.effort), tier: tierName }));
}

/** Menu entries that add a model to, or remove it from, each handpicked tier. */
function handpickMenuItems(key) {
  if (!RANK.cfg) return [];
  return ["sep", ...TIER_ROWS.map((t) => {
    const inside = (RANK.cfg.handpicked[t] || []).includes(key);
    return {
      label: _tr(inside ? "md_in_hand" : "md_add_hand", { tier: TIER_NAME[t] }), icon: inside ? "trash" : "plus",
      onClick: () => act(async () => {
        const list = RANK.cfg.handpicked[t] || [];
        const handpicked = { ...RANK.cfg.handpicked, [t]: inside ? list.filter((k) => k !== key) : [...list, key] };
        RANK.cfg = await setTierConfig({ ...RANK.cfg, handpicked });
        TS.cfg = RANK.cfg; OV.at = 0;
      }, _tr("tr_saved")),
    };
  })];
}


// ---------- settings pane (used by openSettings in app.js) ----------
const SP = { cfg: null, ranking: null, loading: false, error: null };

/** The "Tier rows" settings pane: ranking source and the tier-row switches, saved at once. */
function rankingPane(repaint) {
  if (!SP.cfg && !SP.loading && !SP.error) {
    SP.loading = true;
    Promise.all([call("tiers.config.get"), call("ranking.status").catch(() => null)])
      .then(([cfg, ranking]) => Object.assign(SP, { cfg, ranking }))
      .catch((e) => { SP.error = String(e); })
      .finally(() => { SP.loading = false; repaint(); });
  }
  if (SP.error) return [el("div", { class: "hint" }, icon("alert"), el("span", { text: SP.error }))];
  if (!SP.cfg) return [el("div", { class: "calm" }, el("span", { class: "ic" }, icon("route")), el("span", { text: "…" }))];
  const save = (patch) => act(async () => {
    SP.cfg = await setTierConfig({ ...SP.cfg, ...patch });
    TS.cfg = SP.cfg; RANK.cfg = SP.cfg; TS.cands = {}; OV.at = 0; RANK.at = 0;
    repaint(); if (page === "tiers" || page === "overview") { if (page === "tiers") await loadTierRows(); renderPage(); }
  }, _tr("tr_saved"));
  const r = SP.ranking;
  return [
    settingsRow(_tr("s_rk_source"), _tr("s_rk_source_h"), el("div", { class: "caps" },
      r ? badge(`${r.updated_at} · ${_tr("tr_ranking_src_" + r.source)}`, r.source === "remote" ? "go" : "") : badge("—"),
      el("button", { class: "btn", type: "button", onclick: () => act(async () => { SP.ranking = await call("ranking.refresh"); TS.ranking = SP.ranking; RANK.at = 0; repaint(); }, _tr("tr_ranking_ok")) }, icon("refresh"), _tr("tr_ranking_refresh"))), { stack: true }),
    r ? settingsRow(_tr("s_rk_fetched"), _tr("s_rk_fetched_h"), el("span", { class: "mono", text: r.fetched_at ? fmtAt(r.fetched_at) : "—" })) : null,
    r ? settingsRow(_tr("s_rk_matched"), _tr("s_rk_matched_h"), el("span", { class: "mono", text: `${r.matched} / ${r.models}` })) : null,
    r?.error ? settingsRow(_tr("s_rk_error"), "", badge(r.error, "warn")) : null,
    settingsRow(_tr("tr_enable_rows"), _tr("tr_enable_rows_h"), toggle({ checked: SP.cfg.enabled, onChange: (v) => save({ enabled: v }) })),
    settingsRow(_tr("tr_claude_first"), _tr("tr_claude_first_h"), toggle({ checked: SP.cfg.claude_first, onChange: (v) => save({ claude_first: v }) })),
    settingsRow(_tr("tr_partial"), _tr("tr_partial_h"), toggle({ checked: SP.cfg.allow_partial_plans, onChange: (v) => save({ allow_partial_plans: v }) })),
    settingsRow(_tr("tr_default_effort"), _tr("tr_default_effort_h"), select({ value: SP.cfg.default_effort || "high", options: EFFORTS.map((e) => ({ value: e, label: _tr("e_" + e) })), onChange: (v) => save({ default_effort: v }) })),
  ];
}

/**
 * Hosts page: Claude Code as one provider among the others. Its switch is
 * `claude_first`: off, no tier row asks the Claude Code subscription.
 */
function claudeCodeHostCard() {
  const cfg = OV.cfg;
  if (!cfg) return null;
  const on = !!cfg.claude_first;
  const q = OV.quota?.anthropic;
  const meter = (label, x) => hostMeter(label, x ? Math.round((x.utilization || 0) * 100) : 0, x ? 100 : 0, "—");
  const names = Object.values(OV.claude || {}).map(claudeName).join(", ") || "Fable, Opus, Sonnet, Haiku";
  return el("article", { class: "card" + (on ? " plain" : ""), style: "--hue:#e0532d" },
    el("div", { class: "c-head" },
      el("div", { class: "avatar", style: "--hue:#e0532d" }, icon("spark")),
      el("div", { class: "c-id" },
        el("div", { class: "c-name ellipsis", text: "Claude Code" }),
        el("div", { class: "c-state" },
          badge(on ? tr("in_service") : tr("disabled"), on ? "go dot" : ""),
          badge(_tr("cc_plan")),
          q?.status ? badge(_tr("q_" + q.status), q.status === "allowed" ? "go" : q.status === "rejected" ? "warn" : "caution") : null,
        ),
      ),
      el("div", { class: "c-top" },
        tipped(toggle({ checked: on, label: "", onChange: () => toggleClaudeCode(!on) }), on ? tr("disable") : tr("enable")),
        menuButton([
          { label: _tr("set_ranking"), icon: "gear", onClick: () => openSettings("ranking") },
          { label: _tr("tr_title"), icon: "route", onClick: () => go("tiers") },
        ])),
    ),
    el("div", { class: "c-body" },
      meter(_tr("q_five_hour"), q?.five_hour),
      meter(_tr("q_seven_day"), q?.seven_day),
      el("div", { class: "fact" },
        el("span", { class: "name", text: _tr("cc_models") }),
        el("span", { class: "ellipsis", text: names, "data-tip": names })),
    ),
    el("div", { class: "c-foot" },
      el("span", { class: "muted", text: _tr(on ? "cc_foot_on" : "cc_foot_off") })),
  );
}

async function toggleClaudeCode(on) {
  await act(async () => {
    const cfg = OV.cfg || await call("tiers.config.get");
    const saved = await setTierConfig({ ...cfg, claude_first: on });
    OV.cfg = saved; OV.at = 0; TS.cfg = null; TS.cands = {};
    await loadOverviewTiers(true);
    renderPage();
  }, _tr(on ? "cc_on_done" : "cc_off_done"));
}

function menuButton(items) {
  const button = el("button", { class: "icon-btn", type: "button", "aria-label": tr("options") }, icon("more"));
  button.onclick = (e) => { e.stopPropagation(); menu(button, items); };
  return button;
}
