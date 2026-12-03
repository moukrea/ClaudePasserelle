// The Providers and Models screens, and the "add a provider" flow.
// Providers: every provider with its switch, its state as the router learnt it
// (limits, resets, refused keys), its credits when the provider tells, and a probe.
// Models: the ranking, best first, with the providers you have that serve each model,
// and the switch that puts a model in Claude Code's /model next to the tier rows.
"use strict";

(() => {
  Object.assign(I18N.en, {
    ad_custom: "Other (OpenAI compatible)",
    pv_sub: "Who answers when Claude Code asks. Claude Passerelle remembers limits and tries again by itself.",
    pv_add: "Add a provider", pv_sync_all: "Sync all", pv_plans: "My subscriptions",
    pv_ok: "Working", pv_off: "Off", pv_needs_key: "Key missing", pv_auth: "Key refused",
    pv_limited: "Limit reached", pv_busy_one: "1 model slowed down", pv_busy_other: "{n} models slowed down",
    pv_back_at: "back at {t}", pv_retry_at: "retried around {t}",
    pv_back_tip: "The provider gave this time. Claude Passerelle uses it again then.",
    pv_retry_tip: "The provider gave no time: Claude Passerelle tries again then, and waits longer each time it is refused again.",
    pv_test: "Test", pv_test_ok: "{p} answers ({ms} ms): back in service", pv_test_bad: "{p} does not answer: {e}",
    pv_cleared: "Claude Code is back in the lists", pv_models: "Models", pv_models_val: "{n} · {free} free",
    pv_credits: "Credits", pv_spent: "Spent", pv_free_acct: "free account", pv_last_error: "Last refusal",
    pv_synced: "synced {t}", pv_add_key: "Add the key", pv_reconnect: "Reconnect",
    pv_cc_plan: "your Claude subscription", pv_cc_models: "Models", pv_cc_on: "Each tier tries Claude first while your quota lasts.",
    pv_cc_off: "Off: tier rows skip Claude Code's own models.", pv_cc_on_done: "Claude Code is back in the tiers", pv_cc_off_done: "Claude Code left the tiers",
    pv_q5: "5 hours", pv_q7: "7 days", pv_resets: "resets {t}",
    pv_empty: "Add a provider to give Claude Code more models.",
    ad_title: "Add a provider", ad_back: "Back", ad_sub: "Pick a provider: the right sign-in follows.",
    ad_g_sub: "With a subscription", ad_g_key: "With an API key", ad_g_local: "Local or other",
    ad_oauth: "Claude Passerelle opens {p}'s sign-in in your browser. Come back here once signed in.",
    ad_cli: "Sign in with Antigravity's own app first: Claude Passerelle adopts that session.",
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
    pv_sub: "Qui répond quand Claude Code demande. Claude Passerelle retient les limites et réessaie tout seul.",
    pv_add: "Ajouter un fournisseur", pv_sync_all: "Tout synchroniser", pv_plans: "Mes abonnements",
    pv_ok: "Opérationnel", pv_off: "Désactivé", pv_needs_key: "Clé manquante", pv_auth: "Clé refusée",
    pv_limited: "Limite atteinte", pv_busy_one: "1 modèle ralenti", pv_busy_other: "{n} modèles ralentis",
    pv_back_at: "reprise à {t}", pv_retry_at: "nouvel essai vers {t}",
    pv_back_tip: "Le fournisseur a donné cette heure : Claude Passerelle le réutilise à ce moment-là.",
    pv_retry_tip: "Le fournisseur n’a pas donné d’heure : Claude Passerelle réessaie à ce moment-là, et attend plus longtemps à chaque nouveau refus.",
    pv_test: "Tester", pv_test_ok: "{p} répond ({ms} ms) : remis en service", pv_test_bad: "{p} ne répond pas : {e}",
    pv_cleared: "Claude Code est de retour dans les listes", pv_models: "Modèles", pv_models_val: "{n} · {free} gratuits",
    pv_credits: "Crédits", pv_spent: "Dépensé", pv_free_acct: "compte gratuit", pv_last_error: "Dernier refus",
    pv_synced: "synchronisé {t}", pv_add_key: "Ajouter la clé", pv_reconnect: "Reconnecter",
    pv_cc_plan: "votre abonnement Claude", pv_cc_models: "Modèles", pv_cc_on: "Chaque tier essaie Claude d’abord, tant que votre quota le permet.",
    pv_cc_off: "Désactivé : les lignes tier sautent les modèles de Claude Code.", pv_cc_on_done: "Claude Code revient dans les tiers", pv_cc_off_done: "Claude Code a quitté les tiers",
    pv_q5: "5 heures", pv_q7: "7 jours", pv_resets: "remise à zéro {t}",
    pv_empty: "Ajoutez un fournisseur pour donner plus de modèles à Claude Code.",
    ad_title: "Ajouter un fournisseur", ad_back: "Retour", ad_sub: "Choisissez un fournisseur : la bonne connexion suit.",
    ad_g_sub: "Avec un abonnement", ad_g_key: "Avec une clé d’API", ad_g_local: "En local ou autre",
    ad_oauth: "Claude Passerelle ouvre la connexion de {p} dans votre navigateur. Revenez ici une fois connecté.",
    ad_cli: "Connectez-vous d’abord dans l’application Antigravity : Claude Passerelle reprend cette session.",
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
const PV = { list: null, at: 0, loading: false };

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
  fill($("page-in"),
    pageHead(tr("tab_hosts"), tr("pv_sub"), [
      headBtn("refresh", tr("pv_sync_all"), () => syncAllHosts()),
      headBtn("gift", tr("pv_plans"), () => openPlans()),
      el("button", { class: "btn ink", type: "button", onclick: () => addProviderFlow() }, icon("plus"), tr("pv_add")),
    ]),
    el("div", { class: "cards" }, ...PV.list.map((p) => p.id === "claude-code" ? claudeCodeCard(p) : providerCard(p))),
    hosts.length ? null : el("div", { class: "calm" }, el("span", { class: "ic" }, icon("plus")), el("span", { text: tr("pv_empty") })),
  );
}

/** The state badge, with the reset time and whether the provider gave it. */
function providerState(p) {
  const when = p.until ? (p.reset_known ? tr("pv_back_at", { t: fmtAt(p.until) }) : tr("pv_retry_at", { t: fmtAt(p.until) })) : "";
  const tip = p.until ? tr(p.reset_known ? "pv_back_tip" : "pv_retry_tip") : (p.last_error || "");
  switch (p.state) {
    case "ok": return badge(tr("pv_ok"), "go dot");
    case "off": return badge(tr("pv_off"));
    case "needs_key": return badge(tr("pv_needs_key"), "caution");
    case "auth": return tipped(badge(`${tr("pv_auth")} · ${when}`, "warn"), tip);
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

function claudeCodeCard(p) {
  const q = p.quota || {};
  const win = (label, w) => w
    ? meterRow(label, Math.round((w.utilization || 0) * 100), 100, `${Math.round((w.utilization || 0) * 100)} %`, w.resets_at ? tr("pv_resets", { t: fmtAt(w.resets_at) }) : "")
    : meterRow(label, 0, 0, "—");
  const names = Object.values(p.models || {}).map(claudeName).join(", ") || "Fable, Opus, Sonnet, Haiku";
  return el("article", { class: "card" + (p.enabled ? " plain" : ""), style: "--hue:#e0532d" },
    el("div", { class: "c-head" },
      el("div", { class: "avatar", style: "--hue:#e0532d" }, icon("spark")),
      el("div", { class: "c-id" },
        el("div", { class: "c-name ellipsis", text: "Claude Code" }),
        el("div", { class: "c-state" }, providerState(p), badge(tr("pv_cc_plan")))),
      el("div", { class: "c-top" }, tipped(toggle({ checked: p.enabled, onChange: (v) => toggleClaudeCode(v) }), p.enabled ? tr("disable") : tr("enable")))),
    el("div", { class: "c-body" },
      win(tr("pv_q5"), q.five_hour),
      win(tr("pv_q7"), q.seven_day),
      el("div", { class: "fact" }, el("span", { class: "name", text: tr("pv_cc_models") }), el("span", { class: "ellipsis", text: names, "data-tip": names }))),
    el("div", { class: "c-foot" },
      el("span", { class: "muted small pv-note", text: tr(p.enabled ? "pv_cc_on" : "pv_cc_off") }),
      p.state === "limited" ? el("button", { class: "btn flat sm", type: "button", onclick: () => probeProvider(p) }, icon("play"), tr("pv_test")) : null));
}

function providerCard(p) {
  const meta = providerMeta(p.kind);
  const c = p.credits;
  const money = (x) => x == null ? "—" : `$${dec(Number(x).toFixed(2))}`;
  const credits = c ? (c.limit != null
    ? meterRow(tr("pv_credits"), Number(c.limit) - Number(c.remaining ?? c.limit), Number(c.limit), `${money(c.remaining)} / ${money(c.limit)}`, c.free_tier ? tr("pv_free_acct") : "")
    : el("div", { class: "fact" }, el("span", { class: "name", text: tr("pv_spent") }), el("span", { class: "mono", text: money(c.usage) + (c.free_tier ? ` · ${tr("pv_free_acct")}` : "") }))) : null;
  const oauth = oauthKind(p.kind);
  const fix = p.state === "needs_key" || (p.state === "auth" && p.auth === "vault")
    ? el("button", { class: "btn flat sm", type: "button", onclick: () => editHostModal(p) }, icon("key"), tr("pv_add_key"))
    : oauth && (p.state === "auth" || p.auth === "oauth") ? el("button", { class: "btn flat sm", type: "button", onclick: () => oauthHost(p) }, icon("key"), tr("pv_reconnect")) : null;
  return el("article", { class: "card" + (p.enabled ? " plain" : ""), style: `--hue:${meta.hue}` },
    el("div", { class: "c-head" },
      el("div", { class: "avatar", style: `--hue:${meta.hue}` }, icon(meta.icon)),
      el("div", { class: "c-id" },
        el("div", { class: "c-name ellipsis", text: p.label, "data-tip": p.label, "data-tip-sub": p.base_url || null }),
        el("div", { class: "c-state" }, providerState(p))),
      el("div", { class: "c-top" },
        tipped(toggle({ checked: p.enabled, onChange: () => toggleHost(p) }), p.enabled ? tr("disable") : tr("enable")),
        menuButton([
          { label: tr("edit"), icon: "gear", onClick: () => editHostModal(p) },
          { label: tr("sync"), icon: "refresh", onClick: () => syncHost(p.id) },
          "sep",
          { label: tr("delete"), icon: "trash", danger: true, onClick: () => removeHost(p) },
        ]))),
    el("div", { class: "c-body" },
      credits,
      el("div", { class: "fact" }, el("span", { class: "name", text: tr("pv_models") }), el("span", { class: "mono", text: p.models ? tr("pv_models_val", { n: p.models, free: p.free_models || 0 }) : tr("not_synced") })),
      p.last_error && p.state !== "ok" ? el("div", { class: "fact" }, el("span", { class: "name", text: tr("pv_last_error") }), el("span", { class: "mono ellipsis", text: p.last_error, "data-tip": p.last_error })) : null),
    el("div", { class: "c-foot" },
      el("span", { class: "muted small", text: tr("pv_synced", { t: fmtWhen(p.last_sync) }) }),
      el("div", { class: "p-actions" },
        fix,
        p.enabled && p.models ? el("button", { class: "btn flat sm", type: "button", onclick: () => probeProvider(p) }, icon("play"), tr("pv_test")) : null)));
}

async function probeProvider(p) {
  await act(async () => {
    const out = await call("providers.probe", { id: p.id });
    if (out.cleared) toast(tr("pv_cleared"));
    else if (out.ok) toast(tr("pv_test_ok", { p: p.label, ms: out.latency_ms ?? "?" }));
    else toast(tr("pv_test_bad", { p: p.label, e: typeof out.error === "string" ? out.error : JSON.stringify(out.error || out.status) }), "bad");
    await loadProviders(true);
    TS.cands = {}; TS.cfg = null;
    if (page === "hosts") renderPage();
  });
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
const KEY_URLS = {
  openrouter: "https://openrouter.ai/settings/keys",
  openai: "https://platform.openai.com/api-keys",
  mistral: "https://console.mistral.ai/api-keys",
  open_code: "https://opencode.ai/auth",
  deepseek: "https://platform.deepseek.com/api_keys",
  google: "https://aistudio.google.com/apikey",
  groq: "https://console.groq.com/keys",
  xai: "https://console.x.ai",
  cohere: "https://dashboard.cohere.com/api-keys",
  nvidia: "https://build.nvidia.com",
};

function addChoices() {
  const sub = [
    { id: "copilot", kind: "copilot", label: "GitHub Copilot", flow: "oauth" },
    { id: "chatgpt", kind: "openai", label: "ChatGPT", flow: "oauth" },
    { id: "grok", kind: "grok", label: "Grok Build", flow: "oauth" },
    { id: "codebuddy", kind: "codebuddy", label: "CodeBuddy Code", flow: "oauth" },
    { id: "antigravity", kind: "antigravity", label: "Antigravity", flow: "cli" },
  ];
  const keyed = [
    { id: "openrouter", kind: "openrouter", label: "OpenRouter", flow: "key" },
    { id: "openai", kind: "openai", label: "OpenAI API", flow: "key" },
    { id: "mistral", kind: "mistral", label: "Mistral", flow: "key" },
    { id: "open_code", kind: "open_code", label: "OpenCode Zen", flow: "key_optional" },
    ...(S.presets || []).map((p) => ({ id: p.key, kind: p.kind, label: p.label, flow: "key", preset: p.key, base: p.base_url })),
  ].sort((a, b) => a.label.localeCompare(b.label));
  const local = [
    { id: "ollama", kind: "ollama", label: "Ollama", flow: "url", base: "http://localhost:11434" },
    { id: "custom", kind: "custom_openai", label: tr("ad_custom"), flow: "custom" },
  ];
  return [["ad_g_sub", sub], ["ad_g_key", keyed], ["ad_g_local", local]];
}

function addProviderFlow() {
  const body = el("div", { class: "ad-flow" });
  const m = modal({ title: tr("ad_title"), body, wide: true });
  const pick = () => fill(body,
    el("p", { class: "muted small", text: tr("ad_sub") }),
    ...addChoices().map(([title, items]) => el("div", { class: "ad-group" },
      el("div", { class: "ad-group-h", text: tr(title) }),
      el("div", { class: "ad-grid" }, ...items.map((c) => {
        const meta = providerMeta(c.kind);
        return el("button", { class: "ad-tile", type: "button", onclick: () => step(c) },
          el("div", { class: "avatar", style: `--hue:${meta.hue}` }, icon(meta.icon)),
          el("span", { class: "ellipsis", text: c.label }));
      })))));
  const step = (c) => {
    const meta = providerMeta(c.kind);
    let key = "", base = c.base || "", name = c.label;
    const back = el("button", { class: "btn flat sm", type: "button", onclick: pick }, tr("ad_back"));
    const header = el("div", { class: "ad-head" }, el("div", { class: "avatar", style: `--hue:${meta.hue}` }, icon(meta.icon)), el("h4", { text: c.label }));
    const keyUrl = KEY_URLS[c.preset || c.kind];
    const fields = [];
    if (c.flow === "oauth") fields.push(el("p", { class: "p-modal-note", text: tr("ad_oauth", { p: c.label }) }));
    if (c.flow === "cli") fields.push(el("p", { class: "p-modal-note", text: tr("ad_cli") }));
    if (c.flow === "custom") fields.push(
      field(tr("ad_name"), el("input", { class: "p-input", type: "text", oninput: (e) => { name = e.target.value; } })),
      field(tr("ad_custom_url"), el("input", { class: "p-input", type: "text", placeholder: "https://…/v1", oninput: (e) => { base = e.target.value; } })));
    if (c.flow === "url") fields.push(field(tr("ad_url"), el("input", { class: "p-input", type: "text", value: base, oninput: (e) => { base = e.target.value; } })));
    if (["key", "key_optional", "custom"].includes(c.flow)) fields.push(
      field(tr(c.flow === "key_optional" ? "ad_key_opt" : "ad_key"), el("input", { class: "p-input", type: "password", placeholder: "sk-…", oninput: (e) => { key = e.target.value; } })),
      keyUrl ? el("button", { class: "btn flat sm ad-link", type: "button", onclick: () => openUrl(keyUrl) }, icon("external"), tr("ad_key_get")) : null);
    const go = el("button", { class: "btn ink", type: "button" }, c.flow === "oauth" || c.flow === "cli" ? tr("ad_connect") : tr("ad_add"));
    go.onclick = async () => {
      go.disabled = true;
      const oauth = c.flow === "oauth" || c.flow === "cli";
      const out = await act(() => call("hosts.add", {
        kind: c.kind, label: (name || c.label).trim(), preset: c.preset,
        base_url: !oauth && base.trim() ? base.trim() : undefined,
        api_key: !oauth && key.trim() ? key.trim() : undefined,
      }));
      if (!out) { go.disabled = false; return; }
      m.close();
      if (oauth) {
        await refresh({ render: false });
        await oauthHost({ id: out.host?.id, kind: c.kind });
      } else if (out.sync && !out.sync.ok) {
        toast(tr("ad_added_fail", { p: c.label, e: out.sync.error }), "bad");
      } else {
        await call("picker.apply").catch(() => null);
        toast(tr("ad_added", { p: c.label, models: trn("n_models", out.sync?.count || 0) }));
      }
      await loadProviders(true);
      TS.cands = {}; MS.data = null;
      go_("hosts");
    };
    fill(body, header, el("div", { class: "p-modal-form" }, ...fields), el("div", { class: "btn-row ad-actions" }, back, go));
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
  const search = el("input", { class: "tr-search md-search", type: "search", placeholder: tr("md_search"), value: MS.query });
  const list = el("div", { class: "panel md-list" });
  search.addEventListener("input", () => { MS.query = search.value; MS.limit = 150; paint(); });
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
    const q = MS.query.trim().toLowerCase();
    const rows = all.filter((m) => {
      if (MS.view === "available" && !(m.offers || []).length) return false;
      if (MS.free && !((m.access || []).some((a) => a === "free" || a === "free_quota") || (m.offers || []).some((o) => o.free))) return false;
      return !q || (m.name + " " + (m.offers || []).map((o) => o.host_label).join(" ")).toLowerCase().includes(q);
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
  if (page !== "hosts" || S.modalOpen || ++screenTicks % 4) return;
  loadProviders(true).then(() => { if (page === "hosts" && !S.modalOpen) renderPage(); });
}
