// Tier rows: "Passerelle: <Tier> tier (auto|handpicked)" in Claude Code's /model.
// Everything shown here comes from the daemon (docs/TIERS-CONTRACT.md): the GUI never
// reorders candidates, it only displays tiers.candidates and edits tiers.config.
"use strict";

(() => {
  if (typeof I18N === "undefined") window.I18N = { en: {}, fr: {} };
  Object.assign(I18N.en, {
    tr_search: "Search a model or a provider", tr_no_match: "No model of this tier matches.",
    tr_title: "Tiers", tr_sub: "Claude first while your quota lasts, then the best model you can reach, at the effort of each request.",
    tr_view_rows: "/model rows", tr_view_internal: "Internal replacements",
    tr_mode_auto: "Auto", tr_mode_handpicked: "Handpicked",
    tr_effort: "Effort", tr_effort_help: "The order changes with the effort Claude Code asks for.",
    e_max: "Max", e_xhigh: "X-high", e_high: "High", e_medium: "Medium", e_low: "Low", e_minimal: "Minimal", e_none: "None",
    tr_row_label: "{tier} tier", tr_in_model: "Shown in /model", tr_not_in_model: "Not in /model",
    tr_band: "Score {low} to {high}", tr_band_top: "Score {low} and up", tr_band_bottom: "Score below {high}", tr_band_ref: "reference {model} · {score}",
    tr_policy: "Order", pol_best_score: "Best score", pol_value: "Value for money",
    pol_best_score_h: "Highest score at this effort, whatever it costs.",
    pol_value_h: "Score divided by price; free and plan-covered models count as priceless.",
    dir_desc: "Best first", dir_asc: "Worst first", tr_first: "First",
    tr_first_h: "Kinds of access served first, in the order you click them. The others follow, mixed.",
    grp_plan: "Subscriptions", grp_api: "API tokens", grp_free: "Free",
    tr_claude_native: "native, your claude.ai login", tr_claude_off: "Claude first is off",
    st_available: "available", st_paused_until: "paused until {t}", st_pinned: "in use",
    rs_quota_allowance: "quota spent", rs_quota_credits: "credits spent", rs_rate_limited: "rate limited", rs_overloaded: "overloaded",
    rs_auth_failed: "key refused", rs_host_disabled: "host disabled", rs_host_blocked: "provider blocks Claude Code", rs_no_key: "no key",
    rs_no_host: "no host configured", rs_plan_forbids_cli: "plan forbids third-party CLIs", rs_plan_not_owned: "plan not owned",
    rs_no_tools: "no tool calls", rs_context_too_small: "context too small", rs_cli_required: "needs its CLI", rs_unmatched: "not in the catalog", rs_paid_api: "API credits off",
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
    tr_ranking: "Ranking", tr_ranking_src_remote: "from GitHub", tr_ranking_src_cache: "cached copy", tr_ranking_src_bundled: "copy shipped with Claude Passerelle",
    tr_ranking_line: "{date} · {src} · {m} of {n} models reachable", tr_ranking_refresh: "Refresh the ranking", tr_ranking_ok: "Ranking refreshed",
    tr_plans: "My plans", tr_plans_title: "Plans you have", tr_plans_help: "A plan makes its models count as included. Plans proven by a connected account are ticked already.",
    tr_plans_implied: "connected account", tr_plans_cli_no: "forbids third-party CLIs", tr_plans_cli_partial: "third-party CLIs partly allowed",
    tr_confirm: "Ask before", tr_confirm_h: "Before a tier moves to another model, the Claude Code mod asks you, once per session for each kind. Needs the mod.",
    cf_equivalent: "an equivalent model", cf_below: "a lower tier", cf_out: "below every tier",
    tr_paid_api: "API credits", tr_paid_api_h: "Tiers may use models billed per token (OpenRouter, an API key…). Off: they keep to Claude Code, your plans and free models, and never spend credits.",
    tr_enable_rows: "Tier rows in /model", tr_enable_rows_h: "Turn off to keep /model to individual models only.",
    tr_claude_first: "Claude Code models", tr_claude_first_h: "Tier rows use the official Claude model of the tier, on your Claude Code subscription, while its quota lasts. Off: they go straight to the other models.",
    cc_plan: "your subscription", cc_models: "Models", cc_address: "Address", cc_native: "native, your claude.ai login",
    cc_foot_on: "Serves the tier rows while your quota lasts", cc_foot_off: "Off: tier rows go straight to the other models",
    cc_on_done: "Claude Code models are back in the tier rows.", cc_off_done: "Claude Code models are off: tier rows use the other models.",
    tr_partial_hint: "Your {list} plan limits use through third-party CLIs, so auto rows leave its models out. Allow it, or add them to a handpicked row.", tr_partial_allow: "Allow anyway",
    tr_partial: "Plans with CLI limits", tr_partial_h: "Let auto rows use plans whose terms only partly allow third-party CLIs (GitHub Copilot). Plans that forbid them stay out.",
    tr_default_effort: "Default effort", tr_default_effort_h: "Effort assumed when a request does not name one.",
    set_ranking: "Tier rows", s_rk_source: "Ranking", s_rk_source_h: "Claude Passerelle fetches the model ranking from GitHub once a day and falls back to its last copy.",
    s_rk_fetched: "Last fetched", s_rk_fetched_h: "When Claude Passerelle last checked GitHub.", s_rk_matched: "Reachable models", s_rk_matched_h: "Ranking models served by one of your enabled hosts.",
    s_rk_error: "Last error",
    tr_settings: "Tier settings", tr_show_more: "Show {n} more", tr_show_less: "Show fewer",
    ov_rows_title: "Tier rows in /model", ov_rows_sub: "What each row would use now, at {effort} effort.", ov_rows_none: "No tier row in /model.",
    ov_rows_open: "Open tiers", ov_serving: "now: {model}", ov_all_paused: "every candidate is paused", ov_pins: "Conversations",
    md_add_hand: "Add to {tier} tier (handpicked)", md_in_hand: "Remove from {tier} tier (handpicked)", md_rank_tip: "Ranking score at {effort} effort; band {tier}",
    ov_pin_line: "{row} → {model}", ov_quota_card: "Claude Code quota", ov_quota_status: "Status", ov_quota_reset: "Resets",
  });
  Object.assign(I18N.fr, {
    tr_search: "Chercher un modèle ou un fournisseur", tr_no_match: "Aucun modèle de ce tier ne correspond.",
    tr_title: "Tiers", tr_sub: "Claude d'abord tant que ton quota tient, puis le meilleur modèle que tu peux joindre, à l'effort de chaque requête.",
    tr_view_rows: "Lignes /model", tr_view_internal: "Remplacements internes",
    tr_mode_auto: "Auto", tr_mode_handpicked: "Handpicked",
    tr_effort: "Effort", tr_effort_help: "L'ordre change avec l'effort demandé par Claude Code.",
    e_max: "Max", e_xhigh: "Très haut", e_high: "Haut", e_medium: "Moyen", e_low: "Bas", e_minimal: "Minimal", e_none: "Aucun",
    tr_row_label: "Tier {tier}", tr_in_model: "Visible dans /model", tr_not_in_model: "Absent de /model",
    tr_band: "Score de {low} à {high}", tr_band_top: "Score de {low} et plus", tr_band_bottom: "Score sous {high}", tr_band_ref: "référence {model} · {score}",
    tr_policy: "Ordre", pol_best_score: "Meilleur score", pol_value: "Rapport qualité/prix",
    pol_best_score_h: "Le meilleur score à cet effort, quel qu'en soit le prix.",
    pol_value_h: "Score divisé par le prix ; le gratuit et l'inclus dans un abonnement comptent comme sans prix.",
    dir_desc: "Meilleur d'abord", dir_asc: "Pire d'abord", tr_first: "En premier",
    tr_first_h: "Les types d'accès servis en premier, dans l'ordre où tu cliques. Les autres suivent, mélangés.",
    grp_plan: "Abonnements", grp_api: "Jetons API", grp_free: "Gratuits",
    tr_claude_native: "natif, ton login claude.ai", tr_claude_off: "Claude d'abord est désactivé",
    st_available: "disponible", st_paused_until: "en pause jusqu'à {t}", st_pinned: "en service",
    rs_quota_allowance: "quota épuisé", rs_quota_credits: "crédits épuisés", rs_rate_limited: "débit limité", rs_overloaded: "surchargé",
    rs_auth_failed: "clé refusée", rs_host_disabled: "hôte désactivé", rs_host_blocked: "le fournisseur bloque Claude Code", rs_no_key: "clé manquante",
    rs_no_host: "aucun hôte configuré", rs_plan_forbids_cli: "forfait interdit aux CLI tierces", rs_plan_not_owned: "forfait non possédé",
    rs_no_tools: "pas d'appels d'outils", rs_context_too_small: "contexte trop petit", rs_cli_required: "demande sa CLI", rs_unmatched: "absent du catalogue", rs_paid_api: "crédits API coupés",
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
    tr_ranking: "Classement", tr_ranking_src_remote: "depuis GitHub", tr_ranking_src_cache: "copie en cache", tr_ranking_src_bundled: "copie livrée avec Claude Passerelle",
    tr_ranking_line: "{date} · {src} · {m} modèles joignables sur {n}", tr_ranking_refresh: "Actualiser le classement", tr_ranking_ok: "Classement actualisé",
    tr_plans: "Mes forfaits", tr_plans_title: "Tes forfaits", tr_plans_help: "Un forfait fait compter ses modèles comme inclus. Ceux que prouve un compte connecté sont déjà cochés.",
    tr_plans_implied: "compte connecté", tr_plans_cli_no: "interdit aux CLI tierces", tr_plans_cli_partial: "CLI tierces en partie autorisées",
    tr_confirm: "Demander avant", tr_confirm_h: "Avant qu'un tier passe à un autre modèle, le mod Claude Code te demande, une fois par session pour chaque cas. Nécessite le mod.",
    cf_equivalent: "un modèle équivalent", cf_below: "un tier inférieur", cf_out: "sous tous les tiers",
    tr_paid_api: "Crédits API", tr_paid_api_h: "Les tiers peuvent utiliser des modèles facturés au token (OpenRouter, une clé API…). Coupé : ils s'en tiennent à Claude Code, tes forfaits et les modèles gratuits, et ne dépensent jamais de crédits.",
    tr_enable_rows: "Lignes tier dans /model", tr_enable_rows_h: "Désactive pour ne garder que des modèles individuels dans /model.",
    tr_claude_first: "Modèles Claude Code", tr_claude_first_h: "Les lignes tier utilisent le modèle Claude officiel du tier, sur ton abonnement Claude Code, tant que son quota tient. Coupé : elles passent directement aux autres modèles.",
    cc_plan: "ton abonnement", cc_models: "Modèles", cc_address: "Adresse", cc_native: "natif, ton compte claude.ai",
    cc_foot_on: "Sert les lignes tier tant que ton quota tient", cc_foot_off: "Coupé : les lignes tier passent aux autres modèles",
    cc_on_done: "Les modèles Claude Code reviennent dans les lignes tier.", cc_off_done: "Modèles Claude Code coupés : les lignes tier utilisent les autres modèles.",
    tr_partial_hint: "Ton forfait {list} limite l'usage par des CLI tierces : les lignes auto laissent ses modèles de côté. Autorise-le, ou ajoute ses modèles à une ligne handpicked.", tr_partial_allow: "Autoriser quand même",
    tr_partial: "Forfaits limités en CLI", tr_partial_h: "Laisse les lignes auto utiliser les forfaits dont les conditions n'autorisent qu'en partie les CLI tierces (GitHub Copilot). Ceux qui les interdisent restent exclus.",
    tr_default_effort: "Effort par défaut", tr_default_effort_h: "Effort supposé quand une requête n'en précise pas.",
    set_ranking: "Lignes tier", s_rk_source: "Classement", s_rk_source_h: "Claude Passerelle récupère le classement des modèles sur GitHub une fois par jour et garde sa dernière copie en secours.",
    s_rk_fetched: "Dernière vérification", s_rk_fetched_h: "Quand Claude Passerelle a interrogé GitHub pour la dernière fois.", s_rk_matched: "Modèles joignables", s_rk_matched_h: "Modèles du classement servis par un de tes hôtes activés.",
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
const POLICIES = ["best_score", "value"];
const GROUPS = ["plan", "api", "free"];

/** The order controls of a tier: measure, direction, and the kinds of access served first. */
function orderControls(t) {
  const cfg = TS.cfg;
  const policy = POLICIES.includes(cfg.policy[t]) ? cfg.policy[t] : "best_score";
  const dir = cfg.dir?.[t] || "desc";
  const prio = cfg.priority?.[t] || [];
  const set = (key, value) => saveTierConfig({ [key]: { fable: null, opus: null, sonnet: null, haiku: null, ...cfg[key], [t]: value } });
  const dirBtn = el("button", { class: "btn flat sm tr-dir", type: "button", onclick: () => set("dir", dir === "desc" ? "asc" : "desc") },
    icon("down"), _tr("dir_" + dir));
  if (dir === "asc") dirBtn.classList.add("asc");
  return el("div", { class: "tr-order" },
    el("div", { class: "tr-order-line" },
      el("span", { class: "name", text: _tr("tr_policy") }),
      segmented({ value: policy, options: POLICIES.map((p) => ({ value: p, label: _tr("pol_" + p) })), onChange: (v) => set("policy", v) }),
      tipped(dirBtn, _tr("pol_" + policy + "_h"))),
    el("div", { class: "tr-order-line" },
      tipped(el("span", { class: "name", text: _tr("tr_first") }), _tr("tr_first_h")),
      el("div", { class: "tr-groups" }, ...GROUPS.map((g) => {
        const at = prio.indexOf(g);
        return el("button", { class: "tr-group" + (at >= 0 ? " on" : ""), type: "button",
          onclick: () => set("priority", at >= 0 ? prio.filter((x) => x !== g) : [...prio, g]) },
          at >= 0 ? el("span", { class: "tr-group-n", text: String(at + 1) }) : null, _tr("grp_" + g));
      }))));
}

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
    const ask = (t, mode) => call("tiers.candidates", { tier: t, mode, effort: TS.effort }).then(normCands).catch((e) => ({ error: String(e) }));
    const [auto, hand] = await Promise.all([Promise.all(TIER_ROWS.map((t) => ask(t, "auto"))), Promise.all(TIER_ROWS.map((t) => ask(t, "handpicked")))]);
    TS.cands = Object.fromEntries(TIER_ROWS.map((t, i) => [t, auto[i]]));
    TS.hand = Object.fromEntries(TIER_ROWS.map((t, i) => [t, hand[i]]));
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


/** The Tiers screen: per tier, the auto list with a switch per model, and the handpicked list. */
function renderTierScreen() {
  const root = $("page-in");
  if (!TS.cfg || !Object.keys(TS.cands || {}).length) {
    fill(root, pageHead(_tr("tr_title"), _tr("tr_sub"), []), el("div", { class: "calm" }, el("span", { class: "ic" }, icon("route")), el("span", { text: TS.error || "…" })));
    if (!TS.loading) loadTierRows().then(() => { if (page === "tiers") renderPage(); });
    return;
  }
  const cfg = TS.cfg;
  const partial = partialPlanProviders();
  fill(root,
    pageHead(_tr("tr_title"), _tr("tr_sub"), []),
    el("div", { class: "toolbar tr-toolbar" },
      searchBox("tiers", TS.query, _tr("tr_search"), (v) => { TS.query = v; renderPage(); }),
      el("div", { class: "pills tr-efforts", role: "radiogroup", "aria-label": _tr("tr_effort"), "data-tip": _tr("tr_effort_help") },
        ...EFFORTS.map((e) => el("button", {
          type: "button", class: e === TS.effort ? "sel" : "", role: "radio", "aria-checked": String(e === TS.effort),
          onclick: async () => { TS.effort = e; await loadTierRows(); renderPage(); },
        }, _tr("e_" + e)))),
      tipped(toggle({ checked: cfg.paid_api !== false, label: _tr("tr_paid_api"), onChange: (v) => saveTierConfig({ paid_api: v }) }), _tr("tr_paid_api_h")),
      tipped(toggle({ checked: cfg.enabled, label: _tr("tr_enable_rows"), onChange: (v) => saveTierConfig({ enabled: v }) }), _tr("tr_enable_rows_h"))),
    confirmRow(cfg),
    partial.length ? el("div", { class: "hint" },
      icon("alert"),
      el("span", { text: _tr("tr_partial_hint", { list: partial.join(", ") }) }),
      el("button", { class: "btn", type: "button", onclick: () => saveTierConfig({ allow_partial_plans: true }) }, _tr("tr_partial_allow"))) : null,
    el("div", { class: "cards tiers tr-cards" }, ...TIER_ROWS.map(tierCard)));
}

/** Which fallbacks wait for the person's OK, asked by the mod. */
function confirmRow(cfg) {
  const cf = { equivalent: false, below: false, out: false, ...(cfg.confirm || {}) };
  return el("div", { class: "tr-confirm" },
    tipped(el("span", { class: "muted small", text: _tr("tr_confirm") }), _tr("tr_confirm_h")),
    el("div", { class: "pills" }, ...["equivalent", "below", "out"].map((k) => el("button", {
      type: "button", class: cf[k] ? "sel" : "", "aria-pressed": String(!!cf[k]),
      onclick: () => saveTierConfig({ confirm: { ...cf, [k]: !cf[k] } }),
    }, _tr("cf_" + k)))));
}

function tierCard(t) {
  const data = TS.cands[t] || {};
  const hand = TS.hand?.[t] || {};
  const cfg = TS.cfg;
  const off = new Set(cfg.disabled?.[t] || []);
  const b = data.band;
  const bandText = b ? (b.high == null ? _tr("tr_band_top", { low: fmtScore(b.low) }) : b.low == null ? _tr("tr_band_bottom", { high: fmtScore(b.high) }) : _tr("tr_band", { low: fmtScore(b.low), high: fmtScore(b.high) })) : "";
  const setOff = (key, isOff) => {
    const list = [...off].filter((k) => k !== key);
    if (isOff) list.push(key);
    saveTierConfig({ disabled: { fable: [], opus: [], sonnet: [], haiku: [], ...(cfg.disabled || {}), [t]: list } });
  };
  // The rank is the router's, counted before the search filters the list.
  const ranks = new Map();
  let rank = 0;
  for (const c of data.candidates || []) if (!(c.disabled || off.has(c.key))) ranks.set(c.key, ++rank);
  const hit = (c) => matches(TS.query, c.label, c.catalog_label, c.host_label, PROVIDER_NAME[c.provider_key]);
  const list = (data.candidates || []).filter(hit);
  const expanded = TS.expanded?.has(t) || !!TS.query;
  const autoRows = (expanded ? list : list.slice(0, 8)).map((c) => {
    const isOff = c.disabled || off.has(c.key);
    return el("div", { class: "tr-cand sc-cand" + (c.available && !isOff ? "" : " off") + (c.in_band ? "" : " below") },
      el("span", { class: "tr-rank", text: isOff ? "" : String(ranks.get(c.key)) }),
      candWho(c),
      el("span", { class: "tr-score", text: fmtScore(c.score) }),
      isOff ? badge(_tr("sc_off")) : stateBadge(c),
      tipped(toggle({ checked: !isOff, onChange: (v) => setOff(c.key, !v) }), _tr(isOff ? "sc_on_tip" : "sc_off_tip")));
  });
  const claude = data.claude && cfg.claude_first && matches(TS.query, claudeName(data.claude.model), "Claude Code Anthropic") ? el("div", { class: "tr-cand native" + (data.claude.available ? "" : " off") },
    el("span", { class: "tr-rank", text: "0" }),
    el("div", { class: "tr-who" },
      el("div", { class: "tr-name ellipsis", text: claudeName(data.claude.model) }),
      el("div", { class: "muted small ellipsis", text: _tr("tr_claude_native") })),
    el("span"),
    data.claude.available ? badge(_tr("st_available"), "go") : badge(_tr("st_paused_until", { t: fmtAt(data.claude.paused_until) }), "caution")) : null;
  // An empty handpicked list has no row: the daemon would answer with the auto list.
  const handAll = (cfg.handpicked[t] || []).length ? hand.candidates || [] : [];
  const handList = handAll.filter(hit);
  const handRows = handList.map((c) => el("div", { class: "tr-cand sc-cand" + (c.available ? "" : " off") },
    el("span", { class: "tr-rank", text: String(handAll.indexOf(c) + 1) }),
    candWho(c),
    el("span", { class: "tr-score", text: fmtScore(c.score) }),
    stateBadge(c),
    tipped(el("button", { class: "icon-btn", type: "button", "aria-label": _tr("tr_remove"), onclick: () => saveTierConfig({ handpicked: { ...cfg.handpicked, [t]: (cfg.handpicked[t] || []).filter((k) => k !== c.key) } }) }, icon("x")), _tr("tr_remove"))));
  const excluded = (data.excluded || []).filter((x) => x.reason !== "disabled");
  return el("article", { class: "card form-card tr-card" + (cfg.enabled && cfg.auto[t] ? " active" : ""), style: `--hue:${TIER_HUE[t]}` },
    el("div", { class: "c-head" },
      el("div", { class: "avatar", style: `--hue:${TIER_HUE[t]}` }, el("span", { class: "tr-letter", text: TIER_NAME[t][0] })),
      el("div", { class: "c-id" },
        el("div", { class: "c-name ellipsis", text: _tr("sc_tier", { t: TIER_NAME[t] }) }),
        el("div", { class: "c-state" }, b ? tipped(badge(bandText), _tr("tr_band_ref", { model: "Claude " + TIER_NAME[t], score: fmtScore(b.ref_score) })) : null)),
      el("div", { class: "c-top" },
        el("span", { class: "muted small", text: "Auto" }),
        tipped(toggle({ checked: !!cfg.auto[t], onChange: (v) => saveTierConfig({ auto: { ...cfg.auto, [t]: v } }) }), _tr(cfg.auto[t] ? "tr_in_model" : "tr_not_in_model")))),
    el("div", { class: "c-body" },
      orderControls(t),
      el("div", { class: "tr-list" }, claude, ...autoRows,
        list.length > 8 && !TS.query ? el("button", { class: "btn flat sm tr-moreall", type: "button", onclick: () => {
          TS.expanded ||= new Set(); if (expanded) TS.expanded.delete(t); else TS.expanded.add(t); renderPage();
        } }, expanded ? _tr("tr_show_less") : _tr("tr_show_more", { n: list.length - 8 })) : null),
      list.length ? null : el("div", { class: "calm tr-empty" }, el("span", { class: "ic" }, icon(TS.query ? "search" : "alert")), el("span", { text: _tr(TS.query ? "tr_no_match" : "tr_empty_auto") })),
      excluded.length ? el("details", { class: "tr-ex" },
        el("summary", { text: _trn("tr_excluded", excluded.length) }),
        el("div", { class: "tr-ex-list" }, ...dedupe(excluded).map((x) => el("div", { class: "tr-ex-row" },
          el("span", { class: "ellipsis", text: x.label, "data-tip": x.key || x.ranking_id }),
          el("span", { class: "muted small", text: _tr("rs_" + x.reason) }))))) : null,
      el("div", { class: "sc-hand" },
        el("div", { class: "sc-hand-h" },
          el("span", { class: "sc-hand-t", text: _tr("tr_mode_handpicked") }),
          el("span", { class: "muted small", text: _tr(handList.length ? "sc_hand_on" : "sc_hand_empty") }),
          el("button", { class: "btn flat sm", type: "button", onclick: () => openPicker(t) }, icon("plus"), _tr("tr_add"))),
        ...handRows)));
}

function candWho(c) {
  return el("div", { class: "tr-who" },
    el("div", { class: "tr-name ellipsis", text: c.label, "data-tip": c.label, "data-tip-sub": c.key }),
    el("div", { class: "muted small ellipsis" },
      el("span", { text: c.host_label }),
      " · ",
      tipped(el("span", { class: "tr-acc " + c.access, text: c.access === "plan" && c.plan ? `${_tr("acc_plan")} ${c.plan[1] || c.plan.plan || ""}` : _tr("acc_" + c.access) }), cacheTip(c)),
      c.in_band ? null : tipped(el("span", { class: "tr-below", text: " · " + _tr("tr_below") }), _tr("tr_below_tip"))));
}

(() => {
  Object.assign(I18N.en, {
    sc_tier: "{t} tier", sc_off: "off", sc_off_tip: "Take this model out of the tier's auto list", sc_on_tip: "Put this model back in the tier's auto list",
    sc_hand_on: "its own row in /model", sc_hand_empty: "empty: no row in /model",
  });
  Object.assign(I18N.fr, {
    sc_tier: "Tier {t}", sc_off: "désactivé", sc_off_tip: "Retirer ce modèle de la liste auto du tier", sc_on_tip: "Remettre ce modèle dans la liste auto du tier",
    sc_hand_on: "sa propre ligne dans /model", sc_hand_empty: "vide : pas de ligne dans /model",
  });
})();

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
          el("div", { class: "muted small ellipsis", text: `${m.host_label || hostLabel(m.host_id)} · ${_tr("acc_" + m.access)}` })),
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


