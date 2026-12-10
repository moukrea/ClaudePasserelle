// The Providers and Models screens, and the "add a provider" flow.
// Providers: every provider with its switch, its state as the router learnt it
// (limits, resets, refused keys), its credits when the provider tells, and a probe.
// Models: the ranking, best first, with the providers you have that serve each model,
// and the switch that puts a model in Claude Code's /model next to the tier rows.
"use strict";

(() => {
  Object.assign(I18N.en, {
    ad_custom: "Other (OpenAI compatible)",
    pv_plan: "Access", pv_no_plan: "None", pv_acc_key: "API key · per token", pv_acc_key_h: "No plan: the provider bills each token", pv_acc_oauth: "Connected account", pv_acc_oauth_h: "No plan: what the account allows", pv_acc_cli: "CLI sign-in", pv_acc_cli_h: "No plan: the CLI's own session", pv_acc_signin: "Sign-in needed", pv_acc_signin_h: "No plan: sign in from this row first", pv_acc_free: "No key · free models", pv_acc_free_h: "No plan: the free models only", pv_acc_needkey: "API key needed", pv_acc_needkey_h: "No plan: even the free models need a (free) key from this provider", pv_no_plan_h: "Free models and API tokens only",
    pv_plan_saved: "{p}: subscription saved",
    pv_search: "Search a provider", pv_none: "No provider matches.", ad_search: "Search a provider or a plan", ad_none_found: "No provider matches.",
    pv_free_n_one: "1 free model", pv_free_n_other: "{n} free models",
    pv_free_tip: "Models this provider serves at no cost (free, free quota or a free plan).",
    pv_plan_forbidden: "Forbids third-party CLIs: Claude Passerelle cannot use it",
    ad_choose_way: "Your plan", ad_way: "Sign-in", ad_free: "free",
    ad_n_plans_one: "1 plan to choose from", ad_n_plans_other: "{n} plans to choose from", ad_free_short_one: "1 free", ad_free_short_other: "{n} free", ad_plans_short_one: "1 plan", ad_plans_short_other: "{n} plans",
    ad_n_accounts_one: "Already added", ad_n_accounts_other: "Already added {n} times",
    ad_w_key: "API key", ad_w_key_h: "Paid per token, plus the free models", ad_w_free: "Free",
    ad_w_zen_free: "Zen, free", ad_w_zen_free_h: "No account: the free models, with OpenCode's daily limit",
    ad_w_zen_key: "Zen, API key", ad_w_or_free_h: "A free account key: the :free models, 50 requests a day", ad_key_needed: "This provider needs a key, even for its free models: create one for free, then paste it here.",
    ad_w_copilot_free_h: "GitHub Free: 0x models with your Copilot account",
    ad_w_antigravity_h: "Gemini and more through Antigravity's own sign-in, free", ad_w_gemini_key: "Gemini API key",
    ad_w_gemini_cli_h: "The Gemini CLI's own Google sign-in, free with its Code Assist quota",
    ad_w_codex_cli: "Codex CLI session", ad_w_codex_cli_h: "Adopt the ChatGPT login the Codex CLI already holds",
    ad_w_grok_cli: "Grok Build session", ad_w_grok_cli_h: "Adopt the xAI sign-in the Grok CLI holds (after `grok login --oauth`; its Cursor login cannot serve third-party tools)",
    ad_w_vibe_cli: "Mistral Vibe session", ad_w_vibe_cli_h: "Adopt the Mistral sign-in the Vibe CLI already holds (its API key or OIDC session)",
    ad_w_oc_cli: "OpenCode account", ad_w_oc_cli_h: "Adopt the account the OpenCode CLI already signed in, for Zen and Go",
    pv_plan_no_api: "Plan without API access", pv_plan_no_api_why: "{p} does not allow API access on its plan: this account cannot work here.", pv_plan_no_api_sync: "No API access on this plan: {p}",
    pv_plan_no_api_grok: "Your free X plan does not let Grok Build serve third-party tools: SuperGrok / X Premium+ or an xAI API key is required.",
    ad_added_fail_plan_grok: "Grok Build added, but your free X plan does not let it serve third-party tools: SuperGrok / X Premium+ or an xAI API key is required.",
    ad_added_fail_plan: "{p} added, but its plan gives no API access: the account cannot work here.",
    ad_w_oauth_h: "Sign in with your account",
    ad_plan_own: "This plan has its own address: Claude Passerelle uses it, so requests count against the plan, not per token.",
    ad_plan_key: "The plan's key (not the plain API key)",
    ad_w_anthropic_h: "Paid per token, separate from the Claude account Claude Code uses: it takes over when your quota runs out", ad_w_local: "Local server",
    ad_none: "Nothing to fill in: the free models work without an account.",
    pv_sub: "Who answers when Claude Code asks. Claude Passerelle remembers limits and tries again by itself.",
    pv_add: "Add a provider", pv_sync_all: "Sync all", pv_plans: "My subscriptions",
    pv_ok: "Working", pv_off: "Off", pv_needs_key: "Key missing", pv_needs_signin: "Sign-in needed", pv_auth: "Key refused",
    pv_limited: "Limit reached", pv_busy_one: "1 model slowed down", pv_busy_other: "{n} models slowed down",
    pv_back_at: "back at {t}", pv_retry_at: "retried around {t}",
    pv_back_tip: "The provider gave this time. Claude Passerelle uses it again then.",
    pv_retry_tip: "The provider gave no time: Claude Passerelle tries again then, and waits longer each time it is refused again.",
    pv_test: "Test", pv_test_ok: "{p} answers ({ms} ms): back in service", pv_test_bad: "{p} does not answer: {e}",
    pv_cleared: "Claude Code is back in the lists",
    pv_credits: "Credits", pv_spent: "Spent", pv_free_acct: "free account", pv_last_error: "Last refusal",
    pv_synced: "synced {t}", pv_add_key: "Add the key", pv_reconnect: "Reconnect", pv_connect: "Connect",
    pv_cc_plan: "your Claude subscription", pv_cc_models: "Models", pv_cc_on: "Each tier tries Claude first while your quota lasts.",
    pv_cc_off: "Off: tier rows skip Claude Code's own models.", pv_cc_on_done: "Claude Code is back in the tiers", pv_cc_off_done: "Claude Code left the tiers",
    pv_q5: "5 hours", pv_q7: "7 days", pv_resets: "resets {t}",
    pv_empty: "Add a provider to give Claude Code more models.",
    ad_title: "Add a provider", ad_back: "Back", ad_sub: "Pick a provider, then your plan: the right sign-in follows. Add one again for a second account.",
    ad_g_sub: "With a subscription", ad_g_key: "With an API key", ad_g_local: "Local or other",
    ad_oauth: "Claude Passerelle opens {p}'s sign-in in your browser. Come back here once signed in.",
    ad_cli: "Sign in with the CLI first: Claude Passerelle adopts that session.",
    ad_connect: "Sign in", ad_key: "API key", ad_key_get: "Get a key", ad_key_opt: "API key (optional: free models work without)",
    ad_url: "Address", ad_name: "Name", ad_add: "Add", ad_custom_url: "Base URL (OpenAI compatible)",
    ad_added: "{p} added: {models}", ad_added_fail: "{p} added, but its models did not load: {e}",
    md_sub: "Every model, best to worst at effort {e}. Switch on “/model” to add one to Claude Code's model picker, next to the tier rows.",
    md_available: "Available to me", md_all: "All", md_free: "Free only", md_search: "Search a model",
    md_unranked: "Not in the ranking", md_none: "No model matches.", md_unavailable: "none of your providers",
    md_in_picker_one: "1 model in /model", md_in_picker_other: "{n} models in /model",
    md_added: "{m} added to /model", md_removed: "{m} removed from /model", md_ranking: "Ranking of {d}",
    md_refresh: "Refresh the ranking", md_effort: "Effort", md_ctx: "context", md_price: "$/M tokens",
    md_pick_tip: "Show this model in Claude Code's /model", md_more: "Show {n} more",
    md_h_model: "Model", md_h_where: "In /model, through",
  });
  Object.assign(I18N.fr, {
    ad_custom: "Autre (compatible OpenAI)",
    pv_plan: "Accès", pv_no_plan: "Aucun", pv_acc_key: "Clé API · au token", pv_acc_key_h: "Pas de forfait : le fournisseur facture chaque token", pv_acc_oauth: "Compte connecté", pv_acc_oauth_h: "Pas de forfait : ce que le compte permet", pv_acc_cli: "Connexion du CLI", pv_acc_cli_h: "Pas de forfait : la session du CLI", pv_acc_signin: "Connexion requise", pv_acc_signin_h: "Pas de forfait : connectez-vous d’abord depuis cette ligne", pv_acc_free: "Sans clé · modèles gratuits", pv_acc_free_h: "Pas de forfait : les modèles gratuits seulement", pv_acc_needkey: "Clé API requise", pv_acc_needkey_h: "Pas de forfait : même les modèles gratuits demandent une clé (gratuite) chez ce fournisseur", pv_no_plan_h: "Modèles gratuits et jetons d’API seulement",
    pv_plan_saved: "{p} : abonnement enregistré",
    pv_search: "Chercher un fournisseur", pv_none: "Aucun fournisseur ne correspond.", ad_search: "Chercher un fournisseur ou un abonnement", ad_none_found: "Aucun fournisseur ne correspond.",
    pv_free_n_one: "1 modèle gratuit", pv_free_n_other: "{n} modèles gratuits",
    pv_free_tip: "Les modèles que ce fournisseur sert sans payer (gratuits, quota gratuit ou abonnement gratuit).",
    pv_plan_forbidden: "Interdit aux CLI tierces : Claude Passerelle ne peut pas s’en servir",
    ad_choose_way: "Votre formule", ad_way: "Connexion", ad_free: "gratuit",
    ad_n_plans_one: "1 abonnement au choix", ad_n_plans_other: "{n} abonnements au choix", ad_free_short_one: "1 gratuit", ad_free_short_other: "{n} gratuits", ad_plans_short_one: "1 abonnement", ad_plans_short_other: "{n} abonnements",
    ad_n_accounts_one: "Déjà ajouté", ad_n_accounts_other: "Déjà ajouté {n} fois",
    ad_w_key: "Clé d’API", ad_w_key_h: "Payé au jeton, plus les modèles gratuits", ad_w_free: "Gratuit",
    ad_w_zen_free: "Zen, gratuit", ad_w_zen_free_h: "Sans compte : les modèles gratuits, avec la limite quotidienne d’OpenCode",
    ad_w_zen_key: "Zen, clé d’API", ad_w_or_free_h: "La clé d’un compte gratuit : les modèles :free, 50 requêtes par jour", ad_key_needed: "Ce fournisseur demande une clé, même pour ses modèles gratuits : créez-en une gratuitement, puis collez-la ici.",
    ad_w_copilot_free_h: "GitHub Free : les modèles 0x avec votre compte Copilot",
    ad_w_antigravity_h: "Gemini et d’autres via la connexion d’Antigravity, gratuit", ad_w_gemini_key: "Clé d’API Gemini",
    ad_w_gemini_cli_h: "La connexion Google du Gemini CLI, gratuite avec son quota Code Assist",
    ad_w_codex_cli: "Session Codex CLI", ad_w_codex_cli_h: "Reprend la connexion ChatGPT déjà faite dans le Codex CLI",
    ad_w_grok_cli: "Session Grok Build", ad_w_grok_cli_h: "Reprend la connexion xAI du CLI Grok (après `grok login --oauth` ; sa connexion Cursor ne sert pas aux outils tiers)",
    ad_w_vibe_cli: "Session Mistral Vibe", ad_w_vibe_cli_h: "Reprend la connexion Mistral déjà faite dans le CLI Vibe (sa clé d’API ou sa session OIDC)",
    ad_w_oc_cli: "Compte OpenCode", ad_w_oc_cli_h: "Reprend le compte déjà connecté dans le CLI OpenCode, pour Zen et Go",
    pv_plan_no_api: "Formule sans accès API", pv_plan_no_api_why: "{p} ne donne pas d’accès API sur sa formule : ce compte ne peut pas servir ici.", pv_plan_no_api_sync: "Pas d’accès API sur cette formule : {p}",
    pv_plan_no_api_grok: "Votre formule X gratuite n’ouvre pas l’accès de Grok Build aux outils tiers : il faut SuperGrok / X Premium+ ou une clé API xAI.",
    ad_added_fail_plan_grok: "Grok Build ajouté, mais votre formule X gratuite ne lui ouvre pas l’accès aux outils tiers : il faut SuperGrok / X Premium+ ou une clé API xAI.",
    ad_added_fail_plan: "{p} ajouté, mais sa formule ne donne pas d’accès API : ce compte ne peut pas servir ici.",
    ad_w_oauth_h: "Connexion avec votre compte",
    ad_plan_own: "Cet abonnement a sa propre adresse : Claude Passerelle l’utilise, pour que les requêtes comptent sur l’abonnement et non au jeton.",
    ad_plan_key: "La clé de l’abonnement (pas la clé d’API classique)",
    ad_w_anthropic_h: "Payé au jeton, distinct du compte Claude de Claude Code : prend le relais quand votre quota est épuisé", ad_w_local: "Serveur local",
    ad_none: "Rien à remplir : les modèles gratuits marchent sans compte.",
    pv_sub: "Qui répond quand Claude Code demande. Claude Passerelle retient les limites et réessaie tout seul.",
    pv_add: "Ajouter un fournisseur", pv_sync_all: "Tout synchroniser", pv_plans: "Mes abonnements",
    pv_ok: "Opérationnel", pv_off: "Désactivé", pv_needs_key: "Clé manquante", pv_needs_signin: "Connexion requise", pv_auth: "Clé refusée",
    pv_limited: "Limite atteinte", pv_busy_one: "1 modèle ralenti", pv_busy_other: "{n} modèles ralentis",
    pv_back_at: "reprise à {t}", pv_retry_at: "nouvel essai vers {t}",
    pv_back_tip: "Le fournisseur a donné cette heure : Claude Passerelle le réutilise à ce moment-là.",
    pv_retry_tip: "Le fournisseur n’a pas donné d’heure : Claude Passerelle réessaie à ce moment-là, et attend plus longtemps à chaque nouveau refus.",
    pv_test: "Tester", pv_test_ok: "{p} répond ({ms} ms) : remis en service", pv_test_bad: "{p} ne répond pas : {e}",
    pv_cleared: "Claude Code est de retour dans les listes",
    pv_credits: "Crédits", pv_spent: "Dépensé", pv_free_acct: "compte gratuit", pv_last_error: "Dernier refus",
    pv_synced: "synchronisé {t}", pv_add_key: "Ajouter la clé", pv_reconnect: "Reconnecter", pv_connect: "Connecter",
    pv_cc_plan: "votre abonnement Claude", pv_cc_models: "Modèles", pv_cc_on: "Chaque tier essaie Claude d’abord, tant que votre quota le permet.",
    pv_cc_off: "Désactivé : les lignes tier sautent les modèles de Claude Code.", pv_cc_on_done: "Claude Code revient dans les tiers", pv_cc_off_done: "Claude Code a quitté les tiers",
    pv_q5: "5 heures", pv_q7: "7 jours", pv_resets: "remise à zéro {t}",
    pv_empty: "Ajoutez un fournisseur pour donner plus de modèles à Claude Code.",
    ad_title: "Ajouter un fournisseur", ad_back: "Retour", ad_sub: "Choisissez un fournisseur, puis votre formule : la bonne connexion suit. Ajoutez-le à nouveau pour un second compte.",
    ad_g_sub: "Avec un abonnement", ad_g_key: "Avec une clé d’API", ad_g_local: "En local ou autre",
    ad_oauth: "Claude Passerelle ouvre la connexion de {p} dans votre navigateur. Revenez ici une fois connecté.",
    ad_cli: "Connectez-vous d’abord dans le CLI : Claude Passerelle reprend cette session.",
    ad_connect: "Se connecter", ad_key: "Clé d’API", ad_key_get: "Obtenir une clé", ad_key_opt: "Clé d’API (facultative : les modèles gratuits marchent sans)",
    ad_url: "Adresse", ad_name: "Nom", ad_add: "Ajouter", ad_custom_url: "URL de base (compatible OpenAI)",
    ad_added: "{p} ajouté : {models}", ad_added_fail: "{p} ajouté, mais ses modèles n’ont pas chargé : {e}",
    md_sub: "Tous les modèles, du meilleur au pire à l’effort {e}. Activez « /model » pour en ajouter un au sélecteur de Claude Code, à côté des lignes tier.",
    md_available: "Disponibles chez moi", md_all: "Tous", md_free: "Gratuits seulement", md_search: "Chercher un modèle",
    md_unranked: "Hors classement", md_none: "Aucun modèle ne correspond.", md_unavailable: "chez aucun de vos fournisseurs",
    md_in_picker_one: "1 modèle dans /model", md_in_picker_other: "{n} modèles dans /model",
    md_added: "{m} ajouté à /model", md_removed: "{m} retiré de /model", md_ranking: "Classement du {d}",
    md_refresh: "Rafraîchir le classement", md_effort: "Effort", md_ctx: "contexte", md_price: "$/M jetons",
    md_pick_tip: "Afficher ce modèle dans le /model de Claude Code", md_more: "Voir {n} de plus",
    md_h_model: "Modèle", md_h_where: "Dans /model, via",
  });
})();

const openUrl = (url) => invoke("open_url", { url }).catch((e) => toast(String(e), "bad"));

// ---------- Providers ----------
const PV = { list: null, at: 0, loading: false, query: "", busy: new Set() };

async function loadProviders(force = false) {
  if (PV.loading || (!force && PV.list && Date.now() - PV.at < 10000)) return false;
  PV.loading = true;
  try { PV.list = await call("providers.status"); PV.at = Date.now(); } catch { /* offline: the shell says so */ }
  PV.loading = false;
  return true;
}

function renderProviders() {
  if (!PV.list) {
    fill($("page-in"), pageHead(tr("tab_hosts"), tr("pv_sub"), []), el("div", { class: "calm" }, el("span", { class: "ic" }, icon("server")), el("span", { text: "…" })));
    loadProviders(true).then(() => { if (page === "hosts") renderPage(); });
    return;
  }
  const hosts = PV.list.filter((p) => p.id !== "claude-code");
  const list = el("div", { class: "pv-list" + (S.state?.native_only ? " native-only" : "") });
  const paint = () => {
    const shown = PV.list.filter((p) => matches(PV.query, p.id === "claude-code" ? "Claude Code Anthropic" : p.label,
      p.kind, p.provider_key, p.plan, p.base_url, PROVIDER_NAME[p.provider_key]));
    fill(list, shown.length ? shown.map((p) => p.id === "claude-code" ? claudeCodeRow(p) : providerRow(p))
      : el("div", { class: "calm" }, el("span", { class: "ic" }, icon("search")), el("span", { text: tr("pv_none") })));
  };
  paint();
  fill($("page-in"),
    pageHead(tr("tab_hosts"), tr("pv_sub"), [
      headBtn("refresh", tr("pv_sync_all"), () => syncAllHosts()),
      el("button", { class: "btn ink", type: "button", onclick: () => addProviderFlow() }, icon("plus"), tr("pv_add")),
    ]),
    S.state?.native_only ? el("div", { class: "pv-native" }, icon("alert"), el("span", { text: tr("pv_native_only") }),
      el("button", { class: "btn", type: "button", onclick: () => setNativeOnly(false) }, tr("pv_native_only_go"))) : null,
    el("div", { class: "toolbar sc-toolbar" }, searchBox("providers", PV.query, tr("pv_search"), (v) => { PV.query = v; paint(); })),
    list,
    hosts.length ? null : el("button", { class: "calm act", type: "button", onclick: () => addProviderFlow() },
      el("span", { class: "ic" }, icon("plus")), el("span", { text: tr("pv_empty") })),
  );
}

/** The state badge, with the reset time and whether the provider gave it. */
function providerState(p) {
  const when = p.until ? (p.reset_known ? tr("pv_back_at", { t: fmtAt(p.until) }) : tr("pv_retry_at", { t: fmtAt(p.until) })) : "";
  const tip = [p.until ? tr(p.reset_known ? "pv_back_tip" : "pv_retry_tip") : "", p.last_error || ""].filter(Boolean).join("\n\n");
  switch (p.state) {
    case "ok": return badge(tr("pv_ok"), "go dot");
    case "off": return badge(tr("pv_off"));
    case "needs_key": return badge(tr(oauthKind(p.kind) || p.auth === "oauth" ? "pv_needs_signin" : "pv_needs_key"), "caution");
    case "auth": return tipped(badge(`${tr("pv_auth")} · ${when}`, "warn"), tip);
    case "plan_no_api": return tipped(badge(tr("pv_plan_no_api"), "warn"),
      [p.kind === "grok" ? tr("pv_plan_no_api_grok") : "", p.last_error || ""].filter(Boolean).join("\n\n"));
    case "limited": return tipped(badge(`${tr("pv_limited")} · ${when}`, "caution"), tip);
    case "busy": return tipped(badge(`${trn("pv_busy", p.paused_models || 1)} · ${when}`, "caution"), tip);
    default: return null;
  }
}

function meterRow(label, value, total, right, sub) {
  const pct = total ? Math.min(100, Math.max(1.5, (value / total) * 100)) : 0;
  const h = total && value / total >= 0.9 ? 8 : total && value / total >= 0.75 ? 35 : 150;
  return el("div", { class: "meter" + (total ? "" : " off") },
    el("div", { class: "m-top" }, el("span", { class: "m-name", text: label }), el("span", { class: "m-val", text: right })),
    el("div", { class: "track" }, total ? el("div", { class: "fill", style: `width:${pct}%;--h:${h}` }) : null),
    sub ? el("div", { class: "muted small", text: sub }) : null);
}

/** "12 free models", green, or nothing. */
const freeBadge = (n) => n ? tipped(badge(trn("pv_free_n", n), "go"), tr("pv_free_tip")) : null;
const planName = (pl) => (lang === "en" ? pl.plan_en || pl.plan : pl.plan);
const planPrice = (pl) => (lang === "en" ? pl.price_en || pl.price : pl.price) || "";

function claudeCodeRow(p) {
  const q = p.quota || {};
  const win = (label, w) => w
    ? meterRow(label, Math.round((w.utilization || 0) * 100), 100, `${Math.round((w.utilization || 0) * 100)} %`, w.resets_at ? tr("pv_resets", { t: fmtAt(w.resets_at) }) : "")
    : meterRow(label, 0, 0, "—");
  return el("article", { class: "pv-row pv-cc" + (p.enabled ? "" : " off") },
    providerAvatar("claude_code"),
    el("div", { class: "pv-id" },
      el("div", { class: "pv-name", text: "Claude Code" }),
      el("div", { class: "pv-state" }, providerState(p), el("span", { class: "muted small", text: tr(p.enabled ? "pv_cc_on" : "pv_cc_off") }))),
    el("div", { class: "pv-meters" }, win(tr("pv_q5"), q.five_hour), win(tr("pv_q7"), q.seven_day)),
    el("div", { class: "pv-actions" },
      p.state === "limited" ? el("button", { class: "btn flat sm", type: "button", onclick: () => probeProvider(p) }, icon("play"), tr("pv_test")) : null,
      tipped(toggle({ checked: p.enabled, onChange: (v) => toggleClaudeCode(v) }), p.enabled ? tr("disable") : tr("enable"))));
}

function providerRow(p) {
  const c = p.credits;
  const money = (x) => x == null ? "—" : `$${dec(Number(x).toFixed(2))}`;
  const facts = [p.models ? trn("n_models", p.models) : tr("not_synced")];
  if (c) facts.push(c.limit != null ? `${tr("pv_credits")} ${money(c.remaining)} / ${money(c.limit)}` : `${tr("pv_spent")} ${money(c.usage)}`);
  const oauth = oauthKind(p.kind);
  // A host adopted from Mistral Vibe's own CLI, or one whose default sign-in
  // is a CLI session; Copilot, ChatGPT and Grok also offer a browser login.
  const vibe = !!p.vibe;
  // A Mistral host on a Vibe plan is reached through the Vibe CLI's own
  // sign-in, whether or not it was added that way.
  const vibeHost = vibe || (p.kind === "mistral" && /^Vibe\b/.test(p.plan || ""));
  const cli = vibe || (p.kind === "open_code" && p.auth === "oauth") || (oauth && (oauth.start || "").endsWith(".import"));
  // Codex, Grok, Vibe and OpenCode also have a CLI login the add flow can
  // adopt; keep it reachable once the row exists, next to the browser
  // reconnect.
  const cliImport = p.kind === "openai" ? "auth.openai.import"
    : p.kind === "grok" ? "auth.grok.import"
    : p.kind === "open_code" ? "auth.opencode.import"
    : vibeHost ? "auth.mistral.import" : null;
  const cliLabel = p.kind === "openai" ? "ad_w_codex_cli" : p.kind === "grok" ? "ad_w_grok_cli" : p.kind === "open_code" ? "ad_w_oc_cli" : "ad_w_vibe_cli";
  const cliName = p.kind === "mistral" ? "Mistral Vibe" : p.kind === "open_code" ? "OpenCode" : undefined;
  // An OAuth host with no session yet shows "needs key": its fix is that
  // host's sign-in, not an API key field. A refused API key keeps its own
  // fix below (an OAuth host's vault entry is its session, so `auth` says
  // which one this row holds).
  const signIn = p.state === "needs_key" || p.state === "auth";
  const fix = (vibeHost || p.kind === "open_code") && signIn
    ? el("button", { class: "btn flat sm", type: "button", onclick: () => oauthHost({ id: p.id, kind: p.kind, method: cliImport, label: cliName }) }, icon("key"), tr("pv_connect"))
    : oauth && (p.auth === "oauth" || !p.has_key) && signIn
    ? el("button", { class: "btn flat sm", type: "button", onclick: () => oauthHost(p) }, icon("key"), tr(p.auth === "oauth" ? "pv_reconnect" : "pv_connect"))
    : p.state === "needs_key" || (p.state === "auth" && p.auth === "vault")
      ? el("button", { class: "btn flat sm", type: "button", onclick: () => editHostModal(p) }, icon("key"), tr("pv_add_key"))
      : null;
  // Every plan of the provider is listed; those that forbid third-party CLIs
  // stay visible, greyed, with the reason, rather than missing.
  const plans = p.plans || [];
  const acc = p.auth === "oauth" ? "pv_acc_oauth" : cli ? "pv_acc_cli" : oauth && !p.has_key ? "pv_acc_signin" : p.auth === "none" || (!p.has_key && p.kind === "open_code") ? "pv_acc_free" : !p.has_key ? "pv_acc_needkey" : "pv_acc_key";
  const plan = plans.length ? select({
    value: p.plan || "",
    // Either the account is reached as it is (an API key billed per token, a
    // connected account, no key) or through one plan: never both.
    options: [{ value: "", label: tr(acc), help: tr(acc + "_h") },
      ...plans.map((pl) => ({
        value: pl.plan, label: planName(pl) + (pl.free ? ` · ${tr("ad_free")}` : ""),
        help: pl.cli_ok === "no" ? tr("pv_plan_forbidden") : planPrice(pl), disabled: pl.cli_ok === "no",
      }))],
    onChange: (v) => setHostPlan(p, v),
  }) : el("span", { class: "muted small", text: tr(acc) });
  const busy = PV.busy.has(p.id);
  return el("article", { class: "pv-row" + (p.enabled ? "" : " off") + (busy ? " busy" : ""), "aria-busy": String(busy) },
    providerAvatar(p.kind, p.provider_key),
    el("div", { class: "pv-id" },
      el("div", { class: "pv-name ellipsis", text: p.label, "data-tip": p.label, "data-tip-sub": p.base_url || null }),
      el("div", { class: "pv-state" }, providerState(p), freeBadge(p.free_models), el("span", { class: "muted small ellipsis", text: facts.join(" · ") }))),
    el("div", { class: "pv-plan" }, el("span", { class: "muted small", text: tr("pv_plan") }), plan),
    el("div", { class: "pv-actions" },
      busy ? el("span", { class: "spinner", "aria-label": tr("pv_working") }) : null,
      fix,
      p.enabled && p.models && p.state !== "needs_key" && p.state !== "plan_no_api" ? tipped(el("button", { class: "icon-btn", type: "button", "aria-label": tr("pv_test"), onclick: () => probeProvider(p) }, icon("play")), tr("pv_test")) : null,
      tipped(toggle({ checked: p.enabled, onChange: () => toggleHost(p) }), p.enabled ? tr("disable") : tr("enable")),
      menuButton([
        { label: tr("edit"), icon: "gear", onClick: () => editHostModal(p) },
        { label: tr("sync"), icon: "refresh", onClick: () => syncHost(p.id) },
        cliImport ? { label: tr(cliLabel), icon: "key", onClick: () => oauthHost({ id: p.id, kind: p.kind, method: cliImport, label: cliName }) } : null,
        oauth ? { label: tr("pv_reconnect"), icon: "key", onClick: () => oauthHost(p) } : null,
        "sep",
        { label: tr("delete"), icon: "trash", danger: true, onClick: () => removeHost(p) },
      ].filter(Boolean))));
}

async function setHostPlan(p, plan) {
  await act(async () => {
    await call("hosts.update", { id: p.id, plan: plan || null });
    await call("picker.apply").catch(() => null);
    TS.cands = {}; TS.cfg = null; MS.data = null;
    await loadProviders(true);
    if (page === "hosts") renderPage();
  }, tr("pv_plan_saved", { p: p.label }));
}

async function probeProvider(p) {
  await act(async () => {
    const out = await call("providers.probe", { id: p.id });
    if (out.cleared) toast(tr("pv_cleared"));
    else if (out.ok) toast(tr("pv_test_ok", { p: p.label, ms: out.latency_ms ?? "?" }));
    // Still at its limit: a state, not an error; its models stay in the tiers, paused.
    else if (out.limited) toast(out.until ? tr("pv_test_limited_until", { p: p.label, t: fmtAt(out.until) })
      : out.error ? tr("pv_test_limited_why", { p: p.label, e: shortError(out.error) }) : tr("pv_test_limited", { p: p.label }));
    else toast(tr("pv_test_bad", { p: p.label, e: shortError(out.error || (out.status ? `HTTP ${out.status}` : "?")) }), "bad");
    await loadProviders(true);
    TS.cands = {}; TS.cfg = null;
    if (page === "hosts") renderPage();
  });
}

/** A provider's error in a sentence: the daemon already unwraps the JSON; this trims the rest. */
function shortError(e) {
  let text = typeof e === "string" ? e : (e && (e.message || e.error?.message)) || JSON.stringify(e);
  text = String(text).replace(/\s*\(?https?:\/\/\S+\)?/g, "").replace(/\s+/g, " ").trim();
  return text.length > 140 ? text.slice(0, 137) + "…" : text;
}

async function toggleClaudeCode(on) {
  await act(async () => {
    const cfg = await call("tiers.config.get");
    TS.cfg = await setTierConfig({ ...cfg, claude_first: on });
    TS.cands = {};
    await loadProviders(true);
    renderPage();
  }, tr(on ? "pv_cc_on_done" : "pv_cc_off_done"));
}

function menuButton(items) {
  const button = el("button", { class: "icon-btn", type: "button", "aria-label": tr("options") }, icon("more"));
  button.onclick = (e) => { e.stopPropagation(); menu(button, items); };
  return button;
}

// ---------- Add a provider ----------
// One entry per provider. Its ways in are its plans (free ones included) and the
// plain API key; each way says how to sign in. Adding the same provider again
// makes a second account, under its own name.
const KEY_URLS = {
  anthropic: "https://console.anthropic.com/settings/keys", or: "https://openrouter.ai/settings/keys", openai: "https://platform.openai.com/api-keys",
  mistral: "https://console.mistral.ai/api-keys", oc: "https://opencode.ai/auth",
  deepseek: "https://platform.deepseek.com/api_keys", google: "https://aistudio.google.com/apikey",
  groq: "https://console.groq.com/keys", xai: "https://console.x.ai", cohere: "https://dashboard.cohere.com/api-keys",
  nvidia: "https://build.nvidia.com", zai: "https://z.ai/manage-apikey/apikey-list", moonshot: "https://platform.moonshot.ai/console/api-keys",
  minimax: "https://www.minimax.io/platform/user-center/basic-information/interface-key", cerebras: "https://cloud.cerebras.ai",
};
const PRESET_PK = { "alibaba-qwen": "alibaba", "microsoft-foundry": "microsoft" };

/** The providers offered, with a `ways` builder: (plans of that provider) → ways in. */
function addProviders() {
  const preset = (key) => (S.presets || []).find((p) => p.key === key);
  const keyWay = (extra = {}) => ({ id: "key", label: tr("ad_w_key"), help: tr("ad_w_key_h"), flow: "key", ...extra });
  // Plans that forbid third-party CLIs are shown greyed with the reason, not hidden.
  const planWays = (plans, flow) => (plans || []).map((pl) => ({
    // A plan reached by key needs that key, free plan or not: the plan only
    // says what the key may use.
    id: "plan:" + pl.plan, plan: pl.plan, label: planName(pl), flow, free: !!pl.free, needsKey: flow === "key", keyUrl: pl.key_url, own: !!pl.base_url,
    disabled: pl.cli_ok === "no",
    help: pl.cli_ok === "no"
      ? tr(pl.provider_key === "xai" ? "pv_plan_no_api_grok" : "pv_plan_forbidden")
      : planPrice(pl),
  }));
  const list = [
    { pk: "oc", label: "OpenCode", kind: "open_code", ways: (pls) => [
      { id: "oc-cli", label: tr("ad_w_oc_cli"), name: "OpenCode", help: tr("ad_w_oc_cli_h"), flow: "cli", auth: "auth.opencode.import", free: true },
      { id: "zen-free", label: tr("ad_w_zen_free"), help: tr("ad_w_zen_free_h"), flow: "none", free: true },
      keyWay({ label: tr("ad_w_zen_key"), help: tr("ad_w_key_h") }),
      ...planWays(pls, "key")] },
    // The API key only: Claude subscriptions are Claude Code's own sign-in.
    { pk: "anthropic", label: "Anthropic API", kind: "custom_anthropic", preset: "anthropic", ways: () => [keyWay({ help: tr("ad_w_anthropic_h") })] },
    { pk: "or", label: "OpenRouter", kind: "openrouter", ways: () => [
      { id: "free", label: tr("ad_w_free"), help: tr("ad_w_or_free_h"), flow: "key", free: true, needsKey: true, keyUrl: "https://openrouter.ai/settings/keys" }, keyWay()] },
    { pk: "copilot", label: "GitHub Copilot", kind: "copilot", ways: (pls) => [
      { id: "copilot-free", label: tr("ad_w_free"), help: tr("ad_w_copilot_free_h"), flow: "oauth", free: true },
      ...planWays(pls, "oauth")] },
    { pk: "openai", label: "OpenAI · ChatGPT", kind: "openai", ways: (pls) => [
      { id: "codex-cli", label: tr("ad_w_codex_cli"), name: "Codex CLI", help: tr("ad_w_codex_cli_h"), flow: "cli", auth: "auth.openai.import", free: true },
      ...planWays(pls, "oauth"), keyWay()] },
    { pk: "xai", label: "xAI · Grok", kind: "grok", ways: (pls) => [
      { id: "grok-cli", label: tr("ad_w_grok_cli"), name: "Grok Build", help: tr("ad_w_grok_cli_h"), flow: "cli", auth: "auth.grok.import", free: true },
      ...planWays(pls, "oauth"), ...(preset("xai") ? [keyWay({ kind: "custom_openai", preset: "xai" })] : [])] },
    { pk: "mistral", label: "Mistral", kind: "mistral", ways: (pls) => [
      { id: "vibe-cli", label: tr("ad_w_vibe_cli"), name: "Mistral Vibe", help: tr("ad_w_vibe_cli_h"), flow: "cli", auth: "auth.mistral.import", vibe: true, free: true },
      // A Vibe plan's key comes from the CLI and bills that subscription only
      // with `metadata.call_source`; a plain Mistral API key never gets it.
      ...planWays(pls, "key").map((w) => ({ ...w, vibe: /^Vibe\b/.test(w.plan || "") })),
      keyWay()] },
    { pk: "google", label: "Google", kind: "antigravity", ways: (pls) => [
      { id: "antigravity", label: "Antigravity", name: "Antigravity", help: tr("ad_w_antigravity_h"), flow: "cli", free: true },
      { id: "gemini-cli", label: "Gemini CLI", name: "Gemini CLI", help: tr("ad_w_gemini_cli_h"), flow: "cli", kind: "gemini_cli", free: true },
      ...(preset("google") ? [keyWay({ kind: "custom_openai", preset: "google", label: tr("ad_w_gemini_key") })] : []),
      ...planWays(pls, "cli")] },
    { pk: "tencent", label: "Tencent · CodeBuddy", kind: "codebuddy", ways: (pls) => [
      { id: "codebuddy", label: "CodeBuddy Code", help: tr("ad_w_oauth_h"), flow: "oauth" },
      ...planWays(pls, "key").map((w) => ({ ...w, kind: "custom_openai", preset: "tencent" })),
      ...(preset("tencent") ? [keyWay({ kind: "custom_openai", preset: "tencent" })] : [])] },
  ];
  const taken = new Set(["anthropic", "xai", "google", "tencent"]);
  for (const p of S.presets || []) {
    if (taken.has(p.key)) continue;
    const pk = PRESET_PK[p.key] || p.key;
    list.push({ pk, label: p.label, kind: p.kind, preset: p.key, base: p.base_url, ways: (pls) => [...planWays(pls, "key"), keyWay()] });
  }
  list.push(
    { pk: "ollama", label: "Ollama", kind: "ollama", local: true, ways: () => [{ id: "url", label: tr("ad_w_local"), help: "http://localhost:11434", flow: "url", base: "http://localhost:11434", free: true }] },
    { pk: "custom", label: tr("ad_custom"), kind: "custom_openai", local: true, ways: () => [{ id: "custom", label: tr("ad_custom"), help: tr("ad_custom_url"), flow: "custom" }] });
  return list;
}

async function addProviderFlow() {
  const pg = await call("plans.get").catch(() => ({}));
  const plans = pg.available || [];
  const free = (pk) => (pg.free_models || {})[pk] || 0;
  const plansOf = (pk) => plans.filter((pl) => pl.provider_key === pk);
  const accounts = (pk) => (PV.list || []).filter((h) => h.provider_key === pk).length;
  const body = el("div", { class: "ad-flow" });
  const m = modal({ title: tr("ad_title"), body, wide: true });
  const providers = addProviders();
  let query = "";
  const grid = el("div", { class: "ad-list" });
  const pick = () => { fill(body,
    el("p", { class: "muted small", text: tr("ad_sub") }),
    searchBox("add", query, tr("ad_search"), (v) => { query = v; paintGrid(); }),
    grid); paintGrid(); requestAnimationFrame(() => body.querySelector(".sc-search")?.focus()); };
  const paintGrid = () => {
    const shown = providers.filter((pv) => matches(query, pv.label, pv.pk, pv.preset, ...plansOf(pv.pk).map((pl) => planName(pl))));
    fill(grid, shown.length ? shown.map(tile) : el("div", { class: "calm" }, el("span", { class: "ic" }, icon("search")), el("span", { text: tr("ad_none_found") })));
  };
  const tile = (pv) => {
      const ways = pv.ways(plansOf(pv.pk));
      const n = accounts(pv.pk);
      const nPlans = ways.filter((w) => w.plan && !w.disabled).length;
      return el("button", { class: "ad-prov", type: "button", onclick: () => step(pv, ways) },
        providerAvatar(pv.kind, pv.pk),
        el("div", { class: "ad-prov-id" },
          el("span", { class: "ad-prov-name" }, el("span", { class: "ellipsis", text: pv.label }),
            n ? tipped(el("span", { class: "ad-added" }, icon("check"), n > 1 ? String(n) : null), trn("ad_n_accounts", n)) : null),
          // One line of plain text: free models first (in green), then the plans.
          el("span", { class: "ad-prov-sub ellipsis" },
            // Both fit only in their short forms: "12 free · 3 plans".
            free(pv.pk) ? el("span", { class: "ad-free-txt", text: trn(nPlans ? "ad_free_short" : "pv_free_n", free(pv.pk)) }) : null,
            free(pv.pk) && nPlans ? " · " : null,
            nPlans ? trn(free(pv.pk) ? "ad_plans_short" : "ad_n_plans", nPlans) : null,
            !free(pv.pk) && !nPlans ? tr("ad_w_key") : null)),
        icon("right"));
  };
  const step = (pv, ways) => {
    // No plan assumed: the free way, else the plain key, else the first plan.
    const usable = ways.filter((w) => !w.disabled);
    let way = usable.find((w) => w.free && !w.plan) || usable.find((w) => w.id === "key") || usable[0], key = "", base = way?.base || pv.base || "";
    const n = accounts(pv.pk);
    const defaultName = n ? `${pv.label} ${n + 1}` : pv.label;
    let name = defaultName;
    const back = el("button", { class: "btn flat sm", type: "button", onclick: pick }, tr("ad_back"));
    const header = el("div", { class: "ad-head" }, providerAvatar(pv.kind, pv.pk), el("div", {}, el("h4", { text: pv.label }), freeBadge(free(pv.pk))));
    const waysBox = el("div", { class: "ad-ways", role: "radiogroup" });
    const authBox = el("div", { class: "p-modal-form" });
    const go = el("button", { class: "btn ink", type: "button" });
    const paintWays = () => fill(waysBox, ...ways.map((w) => el("button", {
      class: "ad-way" + (w === way ? " sel" : "") + (w.disabled ? " dis" : ""), type: "button", role: "radio", "aria-checked": String(w === way),
      disabled: !!w.disabled,
      onclick: () => {
        if (w.disabled) return;
        // A CLI sign-in names the row after the CLI (Antigravity, Gemini CLI,
        // Codex CLI…), unless the person already typed another name.
        const generated = name === defaultName || ways.some((x) => x.flow === "cli" && x.name === name);
        way = w;
        if (generated) {
          // A second account of the same CLI keeps its own name too.
          name = w.flow === "cli" && w.name ? (n ? `${w.name} ${n + 1}` : w.name) : defaultName;
        }
        if (w.base) base = w.base;
        paintWays();
        paintAuth();
      },
    }, el("span", { class: "ad-radio" }), el("span", { class: "ad-way-t" }, el("b", { text: w.label }), w.help ? el("small", { text: w.help }) : null), w.free ? badge(tr("ad_free"), "go") : null)));
    const paintAuth = () => {
      const keyUrl = way.keyUrl || KEY_URLS[pv.pk];
      const f = way.flow;
      fill(authBox,
        field(tr("ad_name"), el("input", { class: "p-input", type: "text", value: name, oninput: (e) => { name = e.target.value; } })),
        f === "oauth" ? el("p", { class: "p-modal-note", text: tr("ad_oauth", { p: pv.label }) }) : null,
        f === "cli" ? el("p", { class: "p-modal-note", text: tr("ad_cli") }) : null,
        f === "none" ? el("p", { class: "p-modal-note", text: tr("ad_none") }) : null,
        f === "custom" ? field(tr("ad_custom_url"), el("input", { class: "p-input", type: "text", value: base, placeholder: "https://…/v1", oninput: (e) => { base = e.target.value; } })) : null,
        f === "url" ? field(tr("ad_url"), el("input", { class: "p-input", type: "text", value: base, oninput: (e) => { base = e.target.value; } })) : null,
        way.own ? el("p", { class: "p-modal-note", text: tr("ad_plan_own") }) : null,
        f === "key" || f === "custom" ? field(tr(way.free && !way.needsKey ? "ad_key_opt" : way.keyUrl ? "ad_plan_key" : "ad_key"), el("input", { class: "p-input", type: "password", placeholder: "sk-…", oninput: (e) => { key = e.target.value; } })) : null,
        (f === "key" || f === "custom") && keyUrl ? el("button", { class: "btn flat sm ad-link", type: "button", onclick: () => openUrl(keyUrl) }, icon("external"), tr("ad_key_get")) : null);
      fill(go, f === "oauth" || f === "cli" ? tr("ad_connect") : tr("ad_add"));
    };
    go.onclick = async () => {
      if (way.needsKey && !key.trim()) { toast(tr("ad_key_needed"), "bad"); return; }
      go.disabled = true;
      const kind = way.kind || pv.kind;
      const oauth = way.flow === "oauth" || way.flow === "cli";
      const presetKey = way.preset || pv.preset;
      const out = await act(async () => {
        const added = await call("hosts.add", {
          kind, label: (name || pv.label).trim(), preset: presetKey, plan: way.plan,
          vibe: !!way.vibe,
          base_url: !oauth && base.trim() ? base.trim() : undefined,
          api_key: !oauth && key.trim() ? key.trim() : undefined,
        });
        return added;
      });
      if (!out) { go.disabled = false; return; }
      m.close();
      if (oauth) {
        await refresh({ render: false });
        await oauthHost({ id: out.host?.id, kind, method: way.auth, label: way.name });
      } else if (out.sync && !out.sync.ok) {
        const planNoApi = out.sync.code === "plan_no_api";
        toast(tr(planNoApi ? (kind === "grok" ? "ad_added_fail_plan_grok" : "ad_added_fail_plan") : "ad_added_fail", { p: name, e: shortError(out.sync.error) }), "bad");
      } else {
        await call("picker.apply").catch(() => null);
        toast(tr("ad_added", { p: name, models: trn("n_models", out.sync?.count || 0) }));
      }
      await loadProviders(true);
      TS.cands = {}; TS.cfg = null; MS.data = null;
      go_("hosts");
    };
    paintWays(); paintAuth();
    fill(body, header,
      el("div", { class: "ad-sec", text: tr(ways.length > 1 ? "ad_choose_way" : "ad_way") }), waysBox,
      authBox, el("div", { class: "btn-row ad-actions" }, back, go));
  };
  pick();
}
const go_ = (p) => { if (page === p) { refresh(); } else go(p); };

// ---------- Models ----------
const MS = { data: null, effort: null, view: "available", free: false, query: "", limit: 150, loading: false };

async function loadRanked() {
  MS.loading = true;
  try {
    if (!MS.effort) MS.effort = (await call("tiers.config.get")).default_effort || "high";
    const [data, ranking] = await Promise.all([call("models.ranked", { effort: MS.effort }), call("ranking.status").catch(() => null)]);
    MS.data = data; MS.ranking = ranking;
  } catch (e) { MS.error = String(e); }
  MS.loading = false;
}

function renderModelScreen() {
  const root = $("page-in");
  if (!MS.data) {
    fill(root, pageHead(tr("tab_models"), "", []), el("div", { class: "calm" }, el("span", { class: "ic" }, icon("box")), el("span", { text: MS.error || "…" })));
    if (!MS.loading) loadRanked().then(() => { if (page === "models") renderPage(); });
    return;
  }
  const all = MS.data.models || [];
  const picked = all.reduce((n, m) => n + (m.offers || []).filter((o) => o.in_picker).length, 0);
  const search = searchBox("models", MS.query, tr("md_search"), (v) => { MS.query = v; MS.limit = 150; paint(); });
  search.classList.add("md-search");
  const list = el("div", { class: "panel md-list" });
  const r = MS.ranking;
  const head = pageHead(tr("tab_models"), tr("md_sub", { e: _tr("e_" + MS.effort) }), [
    headBtn("refresh", tr("md_refresh"), () => act(async () => { await call("ranking.refresh"); MS.data = null; renderPage(); }, _tr("tr_ranking_ok"))),
  ]);
  const toolbar = el("div", { class: "toolbar md-toolbar" },
    search,
    segmented({ value: MS.view, options: [{ value: "available", label: tr("md_available") }, { value: "all", label: tr("md_all") }], onChange: (v) => { MS.view = v; MS.limit = 150; paint(); } }),
    toggle({ checked: MS.free, label: tr("md_free"), onChange: (v) => { MS.free = v; MS.limit = 150; paint(); } }),
    el("span", { class: "md-effort" }, el("span", { class: "muted small", text: tr("md_effort") }),
      select({ value: MS.effort, options: EFFORTS.map((e) => ({ value: e, label: _tr("e_" + e) })), onChange: (v) => { MS.effort = v; MS.data = null; renderPage(); } })),
    el("span", { class: "md-count" }, badge(trn("md_in_picker", picked), picked ? "acc" : ""),
      r ? el("span", { class: "muted small", text: tr("md_ranking", { d: r.updated_at }) }) : null));
  function paint() {

    const rows = all.filter((m) => {
      if (MS.view === "available" && !(m.offers || []).length) return false;
      if (MS.free && !((m.access || []).some((a) => a === "free" || a === "free_quota") || (m.offers || []).some((o) => o.free))) return false;
      return matches(MS.query, m.name, m.tier, ...(m.offers || []).map((o) => o.host_label));
    });
    let rank = 0, unrankedShown = false;
    const out = [];
    for (const m of rows.slice(0, MS.limit)) {
      if (m.unranked && !unrankedShown) { unrankedShown = true; out.push(el("div", { class: "md-sec", text: tr("md_unranked") })); }
      out.push(modelRow(m, m.unranked ? null : ++rank));
    }
    const header = el("div", { class: "md-row md-head" },
      el("span", { text: "#" }), el("span", { text: tr("md_h_model") }), el("span", { class: "r", text: "Score" }),
      el("span", { class: "r", text: "$/M" }), el("span", { text: tr("md_h_where") }));
    fill(list, header, out.length ? out : el("div", { class: "calm" }, el("span", { class: "ic" }, icon("search")), el("span", { text: tr("md_none") })),
      rows.length > MS.limit ? el("button", { class: "btn flat sm md-more", type: "button", onclick: () => { MS.limit += 300; paint(); } }, tr("md_more", { n: rows.length - MS.limit })) : null);
  }
  paint();
  fill(root, head, toolbar, list);
}

function modelRow(m, rank) {
  const offers = m.offers || [];
  const acc = [...new Set(m.access || [])];
  const price = m.price_mixed == null ? "—" : m.price_mixed === 0 ? "0" : dec(Number(m.price_mixed).toFixed(m.price_mixed < 1 ? 2 : 1));
  return el("div", { class: "md-row" + (offers.length ? "" : " off") },
    el("span", { class: "tr-rank", text: rank ? String(rank) : "" }),
    el("div", { class: "tr-who" },
      el("div", { class: "tr-name ellipsis", text: cleanLabel(m.name), "data-tip": m.name }),
      el("div", { class: "md-chips" },
        m.tier ? badge(TIER_NAME[m.tier], "acc") : null,
        ...acc.map((a) => badge(_tr("acc_" + a), a === "paid" ? "" : "go")),
        m.context ? el("span", { class: "muted small", text: `${fmtCtx(m.context)} ${tr("md_ctx")}` }) : null)),
    el("span", { class: "tr-score", text: fmtScore(m.score) }),
    tipped(el("span", { class: "md-price mono small", text: price }), tr("md_price")),
    el("div", { class: "md-offers" }, offers.length ? offers.map((o) => el("div", { class: "md-offer" },
      el("span", { class: "muted small ellipsis", text: o.host_label, "data-tip": o.key }),
      tipped(toggle({ checked: !!o.in_picker, onChange: (v) => pickModel(m, o, v) }), tr("md_pick_tip")))) : el("span", { class: "muted small", text: tr("md_unavailable") })));
}

async function pickModel(m, o, on) {
  await act(async () => {
    await call("picker.pick", { key: o.key, on });
    o.in_picker = on;
    await refresh({ render: false });
    renderPage();
  }, tr(on ? "md_added" : "md_removed", { m: cleanLabel(m.name) }));
}

/** Called by the shell's timer: keeps the Providers screen current. */
let screenTicks = 0;
function screenTick() {
  if (page !== "hosts" || S.modalOpen || searchFocus || ++screenTicks % 4) return;
  loadProviders(true).then(() => { if (page === "hosts" && !S.modalOpen) renderPage(); });
}
