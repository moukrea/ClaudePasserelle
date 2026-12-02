// Passerelle. A thin client over the daemon's control socket.
// The shell and components follow the reference visual language:
// IBM Plex, flat surfaces, pill tabs, a custom title bar and no outlines.
"use strict";

const T = window.__TAURI__;
const invoke = (cmd, args) => T.core.invoke(cmd, args);
const call = (method, params = {}) => invoke("call", { method, params });
const win = () => T.window.getCurrentWindow();
const $ = (id) => document.getElementById(id);

const store = {
  get: (k, d) => { try { return localStorage.getItem("passerelle." + k) ?? d; } catch { return d; } },
  set: (k, v) => { try { localStorage.setItem("passerelle." + k, v); } catch {} },
};

// ---------- strings ----------
// i18n.js holds the strings (en, fr). The choice stays with this viewer: "" follows the system.
let langPref = store.get("lang", "");
let lang = "en";
const systemLang = () => (/^fr/i.test(navigator.language || "") ? "fr" : "en");
const LOCALES = { en: "en-US", fr: "fr-FR" };
const locale = () => LOCALES[lang] || "en-US";
function applyLang() {
  lang = I18N[langPref] ? langPref : systemLang();
  document.documentElement.lang = lang;
}
applyLang();
function tr(key, vars = {}) {
  const s = (I18N[lang] && I18N[lang][key]) ?? I18N.en[key] ?? key;
  return s.replace(/\{(\w+)\}/g, (_, k) => (vars[k] ?? ""));
}
// French counts 0 and 1 as singular ("0 profil"), English only 1.
const trn = (base, n, vars = {}) => tr((lang === "fr" ? Math.abs(n) < 2 : n === 1) ? base + "_one" : base + "_other", { n, ...vars });
// [key, label] pairs and key -> label maps whose labels follow the current language.
function trPairs(prefix, keys) {
  return keys.map((k) => { const a = [k]; Object.defineProperty(a, 1, { get: () => tr(prefix + k), enumerable: true }); return a; });
}
function trMap(prefix, keys) {
  const o = {};
  for (const k of keys) Object.defineProperty(o, k, { get: () => tr(prefix + k), enumerable: true });
  return o;
}
// Decimal comma in French.
const dec = (s) => (lang === "fr" ? String(s).replace(".", ",") : String(s));

const PAGES = trPairs("tab_", ["overview", "hosts", "models", "tiers", "usage"]);
const TIERS = [
  { key: "haiku", label: "Haiku", native: "Claude Haiku 5.5 · 200K" },
  { key: "sonnet", label: "Sonnet", native: "Claude Sonnet 5.5 · 1M" },
  { key: "opus", label: "Opus", native: "Claude Opus 5.5 · 1M" },
  { key: "fable", label: "Fable", native: "Claude Fable 5.2 · 1M" },
];
const CLASSES = trPairs("class_", ["subagent", "workflow", "compaction", "auxiliary"]);
const KINDS = [
  ["openrouter", "OpenRouter"],
  ["openai", "OpenAI"],
  ["mistral", "Mistral"],
  ["ollama", "Ollama"],
  ["open_code", "OpenCode Zen"],
  ["copilot", "GitHub Copilot"],
  ["grok", "Grok Build"],
  ["codebuddy", "CodeBuddy Code"],
  ["antigravity", "Antigravity"],
  ["custom_openai", "Custom OpenAI"],
];

const ICON = {
  plus: "M12 5v14M5 12h14",
  refresh: "M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7",
  check: "M20 6 9 17l-5-5",
  alert: "M12 9v4M12 17h.01M10.3 3.9 1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z",
  x: "M18 6 6 18M6 6l12 12",
  down: "M6 9l6 6 6-6",
  more: "M5 12h.01M12 12h.01M19 12h.01",
  search: "M21 21l-4.3-4.3M10.5 18a7.5 7.5 0 1 0 0-15 7.5 7.5 0 0 0 0 15z",
  globe: "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20zM2 12h20M12 2a15 15 0 0 1 4 10 15 15 0 0 1-4 10 15 15 0 0 1-4-10 15 15 0 0 1 4-10z",
  spark: "M12 2l2.4 7.6L22 12l-7.6 2.4L12 22l-2.4-7.6L2 12l7.6-2.4z",
  box: "M21 8l-9-5-9 5v8l9 5 9-5zM3 8l9 5 9-5M12 13v8",
  plug: "M9 2v6M15 2v6M6 8h12v3a6 6 0 0 1-12 0zM12 17v5",
  key: "M15 7a4 4 0 1 1-3.9 5H3v3h3v3h3v-3h2.1A4 4 0 0 1 15 7z",
  trash: "M3 6h18M8 6V4h8v2M19 6l-1 14H6L5 6M10 11v6M14 11v6",
  gift: "M20 12v9H4v-9M2 7h20v5H2zM12 22V7M12 7H7.5a2.5 2.5 0 0 1 0-5C11 2 12 7 12 7zM12 7h4.5a2.5 2.5 0 0 0 0-5C13 2 12 7 12 7z",
  play: "M8 5v14l11-7z",
  shield: "M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z",
  activity: "M22 12h-4l-3 9L9 3l-3 9H2",
  server: "M4 4h16v6H4zM4 14h16v6H4zM8 7h.01M8 17h.01",
  route: "M4 19h4a4 4 0 0 0 4-4V9a4 4 0 0 1 4-4h4M18 3l3 2-3 2M6 17l-3-2 3-2",
  gear: "M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z",
  sun: "M12 17a5 5 0 1 0 0-10 5 5 0 0 0 0 10zM12 1v2M12 21v2M4.2 4.2l1.4 1.4M18.4 18.4l1.4 1.4M1 12h2M21 12h2M4.2 19.8l1.4-1.4M18.4 5.6l1.4-1.4",
  moon: "M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8z",
  monitor: "M3 4h18v12H3zM8 21h8M12 16v5",
  external: "M14 3h7v7M10 14 21 3M21 14v7H3V3h7",
  copy: "M9 9h11v11H9zM5 15H4V4h11v1",
  minus: "M5 12h14",
  square: "M5 5h14v14H5z",
};

let S = {
  state: null,
  hosts: [],
  tiers: {},
  picker: null,
  preview: null,
  profiles: {},
  pending: [],
  models: [],
  modelsLoaded: false,
  presets: [],
  integrations: [],
  usage: null,
  usageLoading: false,
  doctor: null,
  offline: false,
  modalOpen: false,
  dismissedProfiles: new Set(),
  modLater: false,
  catalogView: "catalogue",
  settingsTab: "integration",
  usageFilter: "all",
};
let page = store.get("page", "overview");
let selectedProfile = "*";
let filters = { query: "", free: false, tools: true, host: "", latest: true };
const THEMES = ["system", "light", "dark"];
const ACCENTS = {
  coral: ["#e0532d", "#ff8a65"], amber: ["#c27a0a", "#f2b44f"], rose: ["#d83c79", "#ff7fae"],
  violet: ["#7055f0", "#a594ff"], blue: ["#3f63f0", "#86a0ff"], teal: ["#0d8c9c", "#43c8d6"],
  emerald: ["#11905e", "#4fcf93"], graphite: ["#1d1d1f", "#ededeb"],
};
const ACCENT_NAMES = trMap("accent_", Object.keys(ACCENTS));
let theme = store.get("theme", "system");
let accent = store.get("accent", "coral");
const onMac = /Mac/i.test(navigator.platform || navigator.userAgent);
let wcOrder = store.get("wcorder", onMac ? "macos" : "classic");
let wcSide = store.get("wcside", onMac ? "left" : "right");
const isDark = () => (theme === "dark" ? true : theme === "light" ? false : matchMedia("(prefers-color-scheme: dark)").matches);

// ---------- DOM ----------
function el(tag, attrs = {}, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v === undefined || v === null || v === false) continue;
    if (k === "class") e.className = v;
    else if (k === "text") e.textContent = v;
    else if (k === "html") e.innerHTML = v;
    else if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
    else if (k === "value") e.value = v;
    else if (k === "checked") e.checked = !!v;
    else e.setAttribute(k, v === true ? "" : v);
  }
  for (const c of kids.flat(Infinity)) {
    if (c === null || c === undefined || c === false) continue;
    e.append(c.nodeType ? c : document.createTextNode(String(c)));
  }
  return e;
}
const fill = (node, ...kids) => node.replaceChildren(...kids.flat(Infinity).filter((k) => k !== null && k !== undefined && k !== false));
function icon(name) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  const p = document.createElementNS("http://www.w3.org/2000/svg", "path");
  p.setAttribute("d", ICON[name] || "");
  svg.append(p);
  return svg;
}
function toast(text, kind = "") {
  const t = el("div", { class: "toast" + (kind === "bad" ? " bad" : "") },
    icon(kind === "bad" ? "alert" : "check"),
    el("span", { text }),
  );
  $("toasts").append(t);
  setTimeout(() => t.remove(), 3400);
}
function badge(text, kind = "") { return el("span", { class: "badge " + kind, text }); }
function fmtNum(n) { return Number(n || 0).toLocaleString(locale()); }
function fmtCompact(n) {
  const v = Number(n || 0);
  if (v >= 1_000_000) return dec((v / 1_000_000).toFixed(v >= 10_000_000 ? 0 : 1)) + "M";
  if (v >= 100_000) return Math.round(v / 1000) + "K";
  if (v >= 1000) return dec((v / 1000).toFixed(1)) + "K";
  return fmtNum(v);
}
function fmtCost(n) {
  if (n == null) return "—";
  return tr("cost_fmt", { v: Number(n).toLocaleString(locale(), { minimumFractionDigits: 2, maximumFractionDigits: 4 }) });
}
function fmtCtx(n) {
  if (!n) return "—";
  if (n >= 1_000_000) return (n / 1_000_000).toFixed(n % 1_000_000 ? 1 : 0) + "M";
  return Math.round(n / 1000) + "K";
}
function fmtWhen(v) {
  if (!v) return tr("never");
  const d = new Date(v);
  if (Number.isNaN(d.getTime())) return v;
  return d.toLocaleString(locale(), { day: "2-digit", month: "short", hour: "2-digit", minute: "2-digit" });
}
function modelByKey(key) { return S.models.find((m) => m.key === key) || null; }
function displayModel(id) {
  const alias = (S.preview?.aliases || []).find((a) => a.alias === id || a.key === id);
  return alias?.label || modelByKey(id)?.label || String(id || "—").replace(/^passerelle\//, "");
}
function hostById(id) { return S.hosts.find((h) => h.id === id) || null; }
function hostLabel(id) { return hostById(id)?.label || id || "—"; }
function providerMeta(kind) {
  return {
    openrouter: { icon: "route", hue: "#7055f0" },
    openai: { icon: "spark", hue: "#0f9d78" },
    mistral: { icon: "box", hue: "#e26a00" },
    ollama: { icon: "server", hue: "#5b6b78" },
    custom_openai: { icon: "plug", hue: "#0f766e" },
    custom_anthropic: { icon: "globe", hue: "#0f766e" },
    anthropic_native: { icon: "spark", hue: "#e0532d" },
    open_code: { icon: "box", hue: "#3b82f6" },
    copilot: { icon: "key", hue: "#24292f" },
    grok: { icon: "spark", hue: "#1d9bf0" },
    codebuddy: { icon: "box", hue: "#00b96b" },
    antigravity: { icon: "globe", hue: "#4285f4" },
  }[kind] || { icon: "globe", hue: "#7055f0" };
}
function providerAvatar(kind) {
  const meta = providerMeta(kind);
  return el("div", { class: "avatar", style: `--hue:${meta.hue}` }, icon(meta.icon));
}
function nativeRule() {
  return { enabled: false, mode: "native", target: null, classes: CLASSES.map(([k]) => k), apply_to_explicit: false, context_guard: true, max_input_tokens: null, fallback: [] };
}
function followMainRule() {
  return { ...nativeRule(), enabled: true, mode: "follow_main", target: null };
}
function isAnthropicAlias(alias) {
  const a = (S.preview?.aliases || []).find((x) => x.alias === alias);
  const id = String(a?.upstream_id || a?.key || "").toLowerCase();
  return id.startsWith("anthropic/") || id.startsWith("claude") || id.includes("/claude");
}
function defaultFollowMain(alias) {
  return foreignMainDefaultsToFollow(alias) && !S.profiles[alias];
}
function foreignMainDefaultsToFollow(alias) {
  return !!(alias && alias.startsWith("passerelle/") && (S.preview?.aliases || []).some((x) => x.alias === alias) && !isAnthropicAlias(alias));
}
function currentTierMap() {
  return selectedProfile === "*" ? (S.tiers || {}) : (S.profiles[selectedProfile] || {});
}
function tierRule(key) {
  const map = currentTierMap();
  if (map[key]) return map[key];
  if (selectedProfile !== "*" && defaultFollowMain(selectedProfile)) return followMainRule();
  return nativeRule();
}
function activeMainProfile() {
  const main = S.state?.last_main_model;
  return main && S.profiles[main] ? main : "*";
}
function profileLabel(key) {
  if (key === "*") return tr("all_models_default");
  const alias = (S.preview?.aliases || []).find((a) => a.alias === key);
  return alias?.label || key;
}
function profileKeys() {
  const keys = ["*", ...Object.keys(S.profiles)];
  for (const p of S.pending) if (!keys.includes(p)) keys.push(p);
  return keys;
}
function includedKeys() {
  const set = new Set();
  for (const a of S.preview?.aliases || []) set.add(a.key);
  return set;
}

// ---------- controls ----------
function toggle({ checked, onChange, label, disabled }) {
  const input = el("input", { type: "checkbox", role: "switch", checked: !!checked, disabled: !!disabled });
  input.addEventListener("change", () => onChange && onChange(input.checked));
  return el("label", { class: "toggle" }, input, el("span", { class: "tg" }), label ? el("span", { text: label }) : null);
}
function select({ value, options, onChange }) {
  let current = value;
  const btn = el("button", { class: "select-btn", type: "button", "aria-haspopup": "listbox" });
  const paint = () => {
    const cur = options.find((o) => o.value === current) || options[0] || { label: "—" };
    fill(btn, el("span", { class: "sv" }, el("b", { text: cur.label }), cur.help ? el("small", { text: cur.help }) : null), icon("down"));
  };
  paint();
  btn.addEventListener("click", (ev) => {
    ev.stopPropagation();
    popover(btn, el("div", { role: "listbox" }, ...options.map((o) =>
      el("button", {
        class: "opt" + (o.value === current ? " sel" : ""), type: "button", role: "option",
        onclick: () => { current = o.value; paint(); closePop(); onChange && onChange(current); },
      }, el("b", { text: o.label }), o.help ? el("small", { text: o.help }) : null)
    )), { align: "start", width: btn.offsetWidth });
  });
  return btn;
}
// A segmented control whose selected pill slides, like the top tabs.
function segmented({ value, options, onChange }) {
  const box = el("div", { class: "seg2", role: "radiogroup" });
  const ind = el("span", { class: "seg-ind", "aria-hidden": "true" });
  box.append(ind);
  const btns = options.map((o) => {
    const b = el("button", { type: "button", role: "radio" }, o.label);
    b.addEventListener("click", () => { if (o.value === value) return; value = o.value; place(true); onChange(o.value); });
    box.append(b);
    return [o.value, b];
  });
  let tries = 0;
  function place(animate) {
    for (const [v, b] of btns) { b.classList.toggle("sel", v === value); b.setAttribute("aria-checked", String(v === value)); }
    const cur = (btns.find(([v]) => v === value) || btns[0])[1];
    if (!cur.offsetWidth) { if (tries++ < 20) requestAnimationFrame(() => place(false)); return; }
    box.classList.toggle("still", !animate);
    ind.style.width = cur.offsetWidth + "px";
    ind.style.transform = `translateX(${cur.offsetLeft}px)`;
    if (!animate) requestAnimationFrame(() => requestAnimationFrame(() => box.classList.remove("still")));
  }
  requestAnimationFrame(() => place(false));
  return box;
}
let openPop = null;
function closePop() { if (openPop) { openPop.remove(); openPop = null; } }
function popover(anchor, content, { align = "end", width } = {}) {
  closePop();
  hideTip();
  const pop = el("div", { class: "popover", role: "menu" }, content);
  if (width) pop.style.minWidth = width + "px";
  document.body.append(pop);
  const r = anchor.getBoundingClientRect();
  const pw = pop.offsetWidth, ph = pop.offsetHeight;
  let left = align === "end" ? r.right - pw : r.left;
  left = Math.max(8, Math.min(left, innerWidth - pw - 8));
  let top = r.bottom + 4;
  if (top + ph > innerHeight - 8) top = Math.max(8, r.top - ph - 4);
  Object.assign(pop.style, { left: left + "px", top: top + "px" });
  openPop = pop;
  const first = pop.querySelector(".sel") || pop.querySelector("button");
  if (first) first.focus();
}
function menu(anchor, items) {
  popover(anchor, el("div", {}, items.filter(Boolean).map((it) =>
    it === "sep" ? el("div", { class: "menu-sep" }) :
    el("button", {
      class: "menu-item" + (it.danger ? " danger" : ""), type: "button", role: "menuitem",
      onclick: () => { closePop(); it.onClick(); },
    }, it.icon ? icon(it.icon) : null, el("span", { text: it.label }))
  )));
}
const modalStack = [];
function modal({ title, body, actions = [], wide = false, onClose = null }) {
  const x = el("button", { class: "icon-btn", type: "button", "aria-label": tr("close") }, icon("x"));
  const box = el("div", { class: "modal" + (wide ? " wide" : "") + (actions.length ? "" : " no-foot"), role: "dialog", "aria-modal": "true" },
    el("div", { class: "m-head" }, el("h3", { text: title }), x),
    el("div", { class: "m-body" }, body),
    el("div", { class: "m-foot" }, ...actions.map((a) =>
      el("button", {
        class: "btn" + (a.primary ? " ink" : "") + (a.danger ? " danger" : ""), type: "button", disabled: !!a.disabled,
        onclick: async () => {
          if (a.onClick) {
            const keep = await a.onClick();
            if (keep === false) return;
          }
          close();
        },
      }, a.icon ? icon(a.icon) : null, a.label)
    )),
  );
  const scrim = el("div", { class: "scrim", onmousedown: (e) => { if (e.target === scrim) close(); } }, box);
  function close() {
    if (!scrim.isConnected) return;
    scrim.remove();
    const i = modalStack.indexOf(close);
    if (i >= 0) modalStack.splice(i, 1);
    S.modalOpen = modalStack.length > 0;
    if (onClose) { try { onClose(); } catch {} }
  }
  x.onclick = close;
  $("layer").append(scrim);
  modalStack.push(close);
  S.modalOpen = true;
  closePop();
  setTimeout(() => { const f = box.querySelector("input:not([type=checkbox]), textarea, .m-foot .btn.ink"); if (f) f.focus(); }, 30);
  return { close, box };
}
function field(label, input) { return el("label", { class: "field" }, el("span", { class: "flabel", text: label }), input); }

// ---------- tooltips ----------
const tipEl = $("tip");
let tipTimer = null;
function hideTip() { clearTimeout(tipTimer); tipEl.hidden = true; }
document.addEventListener("mouseover", (e) => {
  const t = e.target.closest && e.target.closest("[data-tip]");
  if (!t) return;
  clearTimeout(tipTimer);
  tipTimer = setTimeout(() => {
    fill(tipEl, el("span", { text: t.dataset.tip }), t.dataset.tipSub ? el("span", { class: "tip-sub", text: t.dataset.tipSub }) : null);
    Object.assign(tipEl.style, { left: "0px", top: "0px" });
    tipEl.hidden = false;
    const r = t.getBoundingClientRect();
    const w = tipEl.offsetWidth, h = tipEl.offsetHeight;
    const left = Math.max(8, Math.min(r.left + r.width / 2 - w / 2, innerWidth - w - 8));
    let top = r.top - h - 8;
    if (top < 8) top = r.bottom + 8;
    Object.assign(tipEl.style, { left: left + "px", top: top + "px" });
  }, 280);
});
document.addEventListener("mouseout", (e) => { if (e.target.closest && e.target.closest("[data-tip]")) hideTip(); });
document.addEventListener("scroll", hideTip, true);
document.addEventListener("mousedown", (e) => { hideTip(); if (openPop && !openPop.contains(e.target)) closePop(); });
document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape") return;
  if (openPop) closePop();
  else if (modalStack.length) modalStack[modalStack.length - 1]();
});

// ---------- window chrome ----------
// Glyphs drawn on a 12-unit grid, centred, for the 14 px window buttons.
const WGLYPH = { close: "M3.6 3.6l4.8 4.8M8.4 3.6 3.6 8.4", min: "M3.2 6h5.6", max: "M6 3.2v5.6M3.2 6h5.6" };
function wglyph(name) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 12 12");
  svg.setAttribute("aria-hidden", "true");
  const p = document.createElementNS("http://www.w3.org/2000/svg", "path");
  p.setAttribute("d", WGLYPH[name]);
  svg.append(p);
  return svg;
}
function renderWindowButtons() {
  const wc = $("wc");
  if (!wc) return;
  const frame = $("frame");
  frame.classList.toggle("wc-right", wcSide === "right");
  frame.classList.toggle("wc-left", wcSide !== "right");
  frame.classList.toggle("wc-classic", wcOrder !== "macos");
  frame.classList.toggle("wc-mac", wcOrder === "macos");
  const btn = (cls, glyph, label, fn) => el("button", { class: cls, type: "button", "aria-label": label, "data-tip": label, onclick: fn }, wglyph(glyph));
  const close = btn("c", "close", tr("win_close"), () => win().close());
  const min = btn("n", "min", tr("win_min"), () => win().minimize());
  const max = btn("x", "max", tr("win_max"), () => win().toggleMaximize());
  fill(wc, wcOrder === "macos" ? [close, min, max] : [min, max, close]);
}
async function syncMaximized() {
  try {
    const m = await win().isMaximized();
    $("frame").classList.toggle("max", m);
    document.body.classList.toggle("max", m);
  } catch {}
}
try { win().onResized(() => syncMaximized()); } catch {}
window.addEventListener("focus", () => $("frame").classList.remove("unfocused"));
window.addEventListener("blur", () => $("frame").classList.add("unfocused"));
document.querySelectorAll("[data-rz]").forEach((h) =>
  h.addEventListener("mousedown", (e) => { e.preventDefault(); try { win().startResizeDragging(h.dataset.rz); } catch {} })
);

// ---------- appearance (per viewer) ----------
function applyTheme() {
  if (theme === "system") delete document.documentElement.dataset.theme;
  else document.documentElement.dataset.theme = theme;
}
function applyAccent() {
  const [l, d] = ACCENTS[accent] || ACCENTS.coral;
  document.documentElement.style.setProperty("--accent-l", l);
  document.documentElement.style.setProperty("--accent-d", d);
}
$("settings-btn").append(icon("gear"));
$("settings-btn").addEventListener("click", () => openSettings());
// Strings that live outside the pages: the settings button and the legal footer.
function paintStatic() {
  $("settings-btn").dataset.tip = tr("settings");
  $("settings-btn").setAttribute("aria-label", tr("settings"));
  $("legal").textContent = tr("legal");
}
// The open settings dialog repaints itself here when the language changes.
let settingsRepaint = null;
function setLang(v) {
  langPref = v;
  store.set("lang", v);
  applyLang();
  renderWindowButtons();
  paintStatic();
  renderPage();
  if (settingsRepaint) settingsRepaint();
}


// ---------- tabs ----------
const tabBtns = {};
const tabsEl = $("tabs");
const tabInd = tabsEl.querySelector(".tab-ind");
for (const [p, label] of PAGES) {
  const b = el("button", { class: "tab", type: "button", role: "tab", onclick: () => go(p) });
  tabsEl.append(b);
  tabBtns[p] = b;
}
let firstBar = true;
function moveTabIndicator(animate = true) {
  const b = tabBtns[page];
  if (!b || !b.offsetWidth) return;
  tabsEl.classList.toggle("still", !animate);
  tabInd.style.width = b.offsetWidth + "px";
  tabInd.style.transform = `translateX(${b.offsetLeft}px)`;
  const left = b.offsetLeft;
  const right = left + b.offsetWidth;
  if (left < tabsEl.scrollLeft) tabsEl.scrollTo({ left: Math.max(0, left - 8), behavior: "smooth" });
  else if (right > tabsEl.scrollLeft + tabsEl.clientWidth) tabsEl.scrollTo({ left: right - tabsEl.clientWidth + 8, behavior: "smooth" });
  if (!animate) requestAnimationFrame(() => requestAnimationFrame(() => tabsEl.classList.remove("still")));
}
function go(p) {
  page = p;
  store.set("page", p);
  closePop();
  renderPage();
}
function setOnline(ok) {
  const link = $("link");
  const lamp = el("span", { class: "lamp" + (ok ? "" : " off") });
  fill(link, lamp, el("span", { class: "lt", text: ok ? tr("proxy_on") : tr("proxy_off") }));
  link.dataset.tip = ok ? tr("proxy_on_tip") : tr("proxy_off_tip");
}
function renderBar() {
  const pendingCount = S.pending.filter((p) => !S.dismissedProfiles.has(p)).length;
  const counts = {
    overview: null,
    hosts: S.hosts.length || null,
    models: S.state?.catalog_models || null,
    tiers: pendingCount ? [pendingCount, true] : (S.profiles ? Object.keys(S.profiles).length || null : null),
    usage: null,
  };
  for (const [p, label] of PAGES) {
    const b = tabBtns[p];
    const c = counts[p];
    fill(b, label, c ? el("span", { class: "n" + (Array.isArray(c) && c[1] ? " hot" : ""), text: Array.isArray(c) ? c[0] : c }) : null);
    b.classList.toggle("sel", p === page);
    b.setAttribute("aria-selected", String(p === page));
  }
  moveTabIndicator(!firstBar);
  firstBar = false;
  setOnline(!S.offline && !!S.state?.proxy?.running);
  const pending = $("pending");
  const n = S.pending.filter((p) => !S.dismissedProfiles.has(p)).length;
  const modReminder = n === 0 && S.modLater && modOffered();
  pending.hidden = n === 0 && !modReminder;
  if (modReminder) {
    fill(pending, el("span", { class: "lamp warn" }), el("span", { text: tr("mod_reminder") }));
    pending.dataset.tip = tr("mod_reminder_tip");
    pending.onclick = () => showModModal();
  }
  if (n) {
    fill(pending, el("span", { class: "lamp warn" }), el("span", { text: trn("pending_profiles", n) }));
    pending.dataset.tip = tr("pending_tip");
    pending.onclick = () => { const p = S.pending.find((x) => !S.dismissedProfiles.has(x)); if (p) { selectedProfile = p; go("tiers"); } };
  }
}
/** A page-header action as Claude Bascule draws them: an icon with its tooltip. */
function headBtn(iconName, label, onclick, { danger = false } = {}) {
  return el("button", { class: "icon-btn" + (danger ? " danger" : ""), type: "button", "aria-label": label, "data-tip": label, onclick }, icon(iconName));
}
function pageHead(title, sub, actions = []) {
  return el("div", { class: "head" },
    el("div", {}, el("h1", { text: title }), el("div", { class: "sub", text: sub })),
    el("div", { class: "head-actions" }, ...actions),
  );
}
function stat(label, value, note) {
  return el("div", { class: "stat" },
    el("div", { class: "k", text: label }),
    el("div", { class: "v", text: value }),
    el("div", { class: "s", text: note }),
  );
}
function fmtClock(v) {
  const d = new Date(v);
  if (Number.isNaN(d.getTime())) return "—";
  return d.toLocaleTimeString(locale(), { hour: "2-digit", minute: "2-digit" });
}
function copyText(text) {
  const done = () => toast(tr("copied"));
  if (navigator.clipboard && navigator.clipboard.writeText) navigator.clipboard.writeText(text).then(done, () => fallback());
  else fallback();
  function fallback() {
    const t = el("textarea", { style: "position:fixed;opacity:0" });
    t.value = text;
    document.body.append(t);
    t.select();
    try { document.execCommand("copy"); done(); } catch {}
    t.remove();
  }
}

// ---------- data ----------
async function refresh({ render = true } = {}) {
  try {
    const [state, hosts, tiers, picker, preview, profiles, presets, integrations] = await Promise.all([
      call("state"), call("hosts.list"), call("tiers.get"), call("picker.get"), call("picker.preview"), call("profiles.list"), call("hosts.presets"), call("integrations.list"),
    ]);
    S.state = state;
    S.hosts = hosts || [];
    S.tiers = tiers || {};
    S.picker = picker;
    S.preview = preview;
    S.presets = presets || [];
    S.integrations = integrations || [];
    S.profiles = profiles.profiles || {};
    S.pending = profiles.pending || [];
    if (selectedProfile !== "*" && !S.profiles[selectedProfile] && !S.pending.includes(selectedProfile)) selectedProfile = "*";
    S.offline = false;
  } catch {
    S.offline = true;
  }
  if (render) renderPage();
  else renderBar();
  if (!S.offline && S.modelsLoaded) maybePromptProfile();
}
async function loadModels() {
  try {
    const out = await call("catalog.list", { query: filters.query || undefined, free: filters.free, tools: filters.tools, host_id: filters.host || undefined, latest: filters.latest ? "latest" : "all", limit: 2000 });
    S.models = out.models || [];
    S.modelsLoaded = true;
  } catch (e) {
    if (!S.offline) toast(String(e), "bad");
  }
}
async function act(fn, ok) {
  try {
    const r = await fn();
    if (ok) toast(ok);
    return r;
  } catch (e) {
    toast(String(e), "bad");
  }
}

// ---------- internal profiles ----------
function profileModelOptions() {
  const opts = [
    { value: "__follow_main", label: tr("follow_main_model") },
    { value: "", label: tr("anthropic_native") },
  ];
  for (const m of S.models) {
    if (!m.tools) continue;
    opts.push({ value: m.key, label: m.label, help: `${hostLabel(m.host_id)} · ${fmtCtx(m.context)}${m.free ? " · free" : ""}` });
  }
  return opts;
}
function maybePromptProfile() {
  if (S.modalOpen || S.offline || !S.modelsLoaded) return;
  const pending = S.state?.profile_prompt === false ? [] : (S.state?.pending_profiles || S.pending || []).filter((p) => !S.dismissedProfiles.has(p));
  if (!pending.length) return maybePromptMod();
  showProfileModal(pending[0]);
}

// ---------- Claude Code mod ----------
// The mod Passerelle ships for Claude Code (crates/passerelle-core/src/claude_mod.rs).
// Offered once the models are loaded and the internal-profile window is done;
// "Plus tard" asks again at the next launch, "Ne plus demander" never.
function modOffered() {
  const m = S.state?.claude_mod;
  return !!m && !m.installed && m.prompt !== false;
}
function maybePromptMod() {
  if (S.modalOpen || S.offline || !S.modelsLoaded || S.modLater || !modOffered()) return;
  showModModal();
}
function showModModal() {
  modal({
    title: tr("mod_title"),
    body: el("div", { class: "p-modal-form" },
      el("div", { class: "p-modal-note", text: tr("mod_body1") }),
      el("div", { class: "p-modal-note", text: tr("mod_body2") }),
    ),
    actions: [
      { label: tr("mod_never"), onClick: async () => { await act(async () => { await call("mod.prompt", { enabled: false }); await refresh(); }); } },
      { label: tr("mod_later"), onClick: () => { S.modLater = true; renderBar(); } },
      { label: tr("install"), primary: true, onClick: async () => { await installMod(); } },
    ],
    onClose: () => { S.modLater = true; renderBar(); },
  });
}
async function installMod() {
  await act(async () => {
    await call("mod.install", {});
    S.modLater = false;
    toast(tr("mod_installed_toast"));
    await refresh();
  });
}
async function uninstallMod() {
  await act(async () => {
    await call("mod.uninstall", {});
    toast(tr("mod_removed_toast"));
    await refresh();
  });
}
function modBadge(m) {
  if (!m) return badge(tr("mod_unknown"));
  return {
    installed: badge(tr("mod_installed", { v: m.version || m.bundled_version }), "go"),
    disabled: badge(tr("mod_disabled"), "warn"),
    stale: badge(tr("mod_stale"), "caution"),
    absent: badge(tr("mod_absent")),
  }[m.state] || badge(m.state);
}
function showProfileModal(mainModel) {
  const follow = defaultFollowMain(mainModel);
  const initial = follow ? "__follow_main" : "";
  const values = Object.fromEntries(TIERS.map((t) => [t.key, initial]));
  const rows = TIERS.map((t) => el("div", { class: "p-tier-pick" },
    el("div", { class: "name", text: t.label }),
    select({ value: initial, options: profileModelOptions(), onChange: (v) => { values[t.key] = v; } }),
  ));
  const m = modal({
    title: tr("profile_modal_title"),
    body: el("div", { class: "p-modal-form" },
      el("div", { class: "p-modal-note", text: tr(follow ? "profile_modal_follow" : "profile_modal_native", { m: profileLabel(mainModel) }) }),
      el("div", { class: "p-modal-note", text: tr("profile_modal_scope") }),
      ...rows,
    ),
    actions: [
      { label: tr("all_native"), onClick: async () => { await saveProfile(mainModel, Object.fromEntries(TIERS.map((t) => [t.key, nativeRule()]))); return false; } },
      { label: tr("save"), primary: true, onClick: async () => {
        const tiers = {};
        for (const t of TIERS) {
          const v = values[t.key];
          if (v === "__follow_main") tiers[t.key] = followMainRule();
          else if (v) tiers[t.key] = { ...nativeRule(), enabled: true, mode: "model", target: v, classes: CLASSES.map(([k]) => k) };
          else tiers[t.key] = nativeRule();
        }
        await saveProfile(mainModel, tiers);
        return false;
      } },
    ],
    onClose: () => { for (const p of S.pending) S.dismissedProfiles.add(p); },
  });
  m.box._modal = true;
}
async function saveProfile(mainModel, tiers) {
  const full = {};
  const fill = defaultFollowMain(mainModel) ? followMainRule() : nativeRule();
  for (const t of TIERS) full[t.key] = tiers[t.key] || fill;
  await act(async () => {
    await call("profiles.set", { main_model: mainModel, tiers: full });
    S.dismissedProfiles.delete(mainModel);
    S.modalOpen = false;
    modalStack.length = 0;
    document.querySelectorAll("#layer .scrim").forEach((s) => s.remove());
    toast(tr("profile_saved", { m: profileLabel(mainModel) }));
    await refresh();
    await loadModels();
    renderBar();
    maybePromptProfile();
  });
}

// ---------- overview ----------
function fact(name, value) {
  return el("div", { class: "fact" },
    el("span", { class: "name", text: name }),
    typeof value === "string" ? el("span", { class: "val", text: value }) : value,
  );
}
function overviewCard({ iconName, hue, title, badges = [], body, foot }) {
  return el("article", { class: "card plain" },
    el("div", { class: "c-head" },
      el("div", { class: "avatar", style: `--hue:${hue}` }, icon(iconName)),
      el("div", { class: "c-id" },
        el("div", { class: "c-name ellipsis", text: title }),
        el("div", { class: "c-state" }, ...badges),
      ),
    ),
    el("div", { class: "c-body" }, body),
    el("div", { class: "c-foot" }, foot),
  );
}
function renderOverview() {
  const st = S.state || {};
  const proxy = st.proxy || {};
  const int = st.integration || {};
  const freeCount = S.hosts.filter((h) => h.enabled).reduce((n, h) => n + (h.free_models || 0), 0);
  const pending = (st.pending_profiles || []).filter((p) => !S.dismissedProfiles.has(p));
  const main = st.last_main_model;
  const profileMissing = !!(main && main.startsWith("passerelle/") && !S.profiles[main]);
  const followDefault = defaultFollowMain(main);
  const ruleFor = (key) => {
    if (main && S.profiles[main]) return S.profiles[main][key] || nativeRule();
    if (followDefault) return followMainRule();
    return (S.tiers || {})[key] || nativeRule();
  };
  const replaced = TIERS.filter((t) => {
    const r = ruleFor(t.key);
    return r.enabled && r.mode !== "native";
  }).length;
  const tierRows = TIERS.map((t) => {
    const r = ruleFor(t.key);
    let value = badge(tr("anthropic_native"));
    if (followDefault) value = badge(tr("follows_main"));
    else if (profileMissing) value = badge(tr("to_configure"), "caution");
    else if (r.enabled && r.mode === "model") value = badge(modelByKey(r.target)?.label || r.target || tr("missing_model"), "acc");
    else if (r.enabled && r.mode === "follow_main") value = badge(tr("follows_main"));
    return el("div", { class: "prow tiers" },
      el("div", { style: "min-width:0" },
        el("div", { class: "model-name", text: t.label }),
        el("div", { class: "muted small", text: t.native }),
      ),
      el("span", { class: "muted small tier-key", text: t.key }),
      value,
    );
  });
  const actions = [
    headBtn("activity", tr("run_doctor"), () => runDoctor()),
    headBtn("refresh", tr("ov_repair_integration"), () => repairIntegration()),
    headBtn("spark", tr("ov_view_picker"), () => { S.catalogView = "picker"; go("models"); }),
  ];
  const pendingCallout = pending.length ? el("div", { class: "hint" },
    icon("alert"),
    el("span", { text: tr("ov_pending", { list: pending.map(profileLabel).join(", ") }) }),
    el("button", { class: "btn", type: "button", onclick: () => showProfileModal(pending[0]) }, tr("configure")),
  ) : null;
  const freeHosts = S.hosts.filter((h) => h.enabled && h.free_models > 0).map((h) => `${h.free_models} ${h.label}`).join(" · ");
  const freeCallout = freeCount ? el("div", { class: "about" },
    el("div", { class: "web-ico on" }, icon("gift")),
    el("div", {},
      el("div", { class: "about-name", text: trn("free_models_available", freeCount) }),
      el("div", { class: "muted small", text: tr("ov_free_sub", { hosts: freeHosts }) }),
    ),
    el("div", { class: "about-act" },
      el("button", { class: "btn", type: "button", onclick: () => { S.catalogView = "catalogue"; go("models"); } }, tr("view_models")),
    ),
  ) : null;
  fill($("page-in"),
    pageHead(tr("tab_overview"), tr("ov_sub"), actions),
    pendingCallout,
    el("div", { class: "cards" },
      overviewCard({
        iconName: "server", hue: "#7c5cff", title: tr("ov_proxy"),
        badges: [badge(proxy.running ? tr("online") : tr("stopped"), proxy.running ? "go dot" : "warn"), badge(tr("oauth_passthrough"))],
        body: el("div", { class: "facts" },
          fact(tr("address"), el("span", { class: "val code ellipsis", text: proxy.base_url || "—", "data-tip": proxy.base_url || "" })),
          fact(tr("ov_hosts_connected"), String(S.hosts.filter((h) => h.enabled).length)),
          fact(tr("ov_catalog_models"), String(st.catalog_models || 0)),
          fact(tr("ov_aliases"), String(st.aliases || 0)),
        ),
        foot: el("span", { class: "muted small", text: tr("since", { t: fmtClock(st.started_at) }) }),
      }),
      overviewCard({
        iconName: "route", hue: "#0ea5c6", title: "Claude Code",
        badges: [badge(int.conflicts?.length ? tr("int_fix") : int.picker_rows ? tr("int_ready") : tr("int_install"), int.conflicts?.length ? "warn" : int.picker_rows ? "go dot" : "caution")],
        body: el("div", { class: "facts" },
          fact(tr("base_url"), el("span", { class: "val code ellipsis", text: int.base_url || proxy.base_url || "—" })),
          fact(tr("ov_model_rows"), String(int.picker_rows || 0)),
          fact(tr("ov_internal_profiles"), String(Object.keys(S.profiles || {}).length)),
          fact(tr("conflicts"), String(int.conflicts?.length || 0)),
        ),
        foot: el("div", { class: "p-actions" },
          el("button", { class: "btn flat", type: "button", onclick: () => repairIntegration() }, icon("refresh"), tr("repair")),
          el("button", { class: "btn flat", type: "button", onclick: () => openSettings("integration") }, icon("gear"), tr("settings")),
        ),
      }),
      overviewCard({
        iconName: "spark", hue: "#e0559b", title: tr("internal_profile"),
        badges: [badge(trn("profiles_count", Object.keys(S.profiles || {}).length)), badge(profileMissing ? (followDefault ? tr("follows_main") : tr("to_configure")) : tr("replaced_of", { n: replaced }), profileMissing ? (followDefault ? "" : "caution") : "")],
        body: el("div", { class: "facts" },
          fact(tr("ov_main_model"), el("span", { class: "val ellipsis", text: main ? displayModel(main) : "—", "data-tip": main || "" })),
          fact(tr("ov_tiers_replaced"), `${replaced} / 4`),
          fact(tr("ov_profile_prompt"), st.profile_prompt === false ? tr("off_f") : tr("on_f")),
          fact(tr("version"), st.version || "—"),
        ),
        foot: el("button", { class: "btn flat", type: "button", onclick: () => { selectedProfile = activeMainProfile(); go("tiers"); } }, icon("route"), tr("configure_tiers")),
      }),
    ),
    freeCallout,
    el("h2", { class: "sec", text: tr("ov_tiers_sec") }),
    el("div", { class: "panel" },
      el("div", { class: "prow tiers h" },
        el("span", { text: tr("col_tier") }),
        el("span", { text: tr("col_key") }),
        el("span", { text: tr("col_internal_model") }),
      ),
      ...tierRows,
    ),
  );
}

// ---------- hosts ----------
/// Hosts that sign in through a browser/device flow instead of an API key.
/// `start`/`finish` are the control methods; `short` is the per-host button.
const OAUTH_KINDS = {
  openai: { short: "ChatGPT", start: "auth.openai", finish: null, label: "ChatGPT" },
  copilot: { short: "GitHub", start: "auth.copilot.start", finish: "auth.copilot.finish", label: "GitHub Copilot" },
  grok: { short: "x.ai", start: "auth.grok.start", finish: "auth.grok.finish", label: "x.ai (Grok)" },
  codebuddy: { short: "CodeBuddy", start: "auth.codebuddy.start", finish: "auth.codebuddy.finish", label: "CodeBuddy" },
  // Antigravity signs in through its own CLI; the host adopts that session.
  antigravity: { short: "Google", start: "auth.antigravity.import", finish: null, label: "Google (Antigravity)" },
};
function oauthKind(kind) { return OAUTH_KINDS[kind] || null; }
const CACHE_LABEL = { none: "off", automatic: "auto", explicit: "breakpoints", unknown: "?" };
const STATUS_LABEL = trMap("status_", ["verified", "untested", "blocked"]);
const CACHE_TIP = trMap("cache_tip_", ["none", "automatic", "explicit", "unknown"]);
const STATUS_TIP = trMap("status_tip_", ["verified", "untested", "blocked"]);
/** Puts a tooltip on an element, as Claude Bascule does on every compact control. */
function tipped(node, tip) { if (tip) node.dataset.tip = tip; return node; }

function renderHosts() {
  const actions = [
    headBtn("plus", tr("add_host"), () => addHostModal()),
    headBtn("key", tr("oauth_login"), () => addOAuthHostModal()),
    headBtn("refresh", tr("sync_all"), () => syncAllHosts()),
  ];
  const cards = S.hosts.map(hostCard);
  fill($("page-in"),
    pageHead(tr("tab_hosts"), tr("hosts_sub"), actions),
    cards.length ? el("div", { class: "cards" }, ...cards) :
      el("div", { class: "empty" },
        el("div", { class: "empty-ico" }, icon("server")),
        el("h2", { text: tr("no_hosts") }),
        el("p", { text: tr("no_hosts_body") }),
        el("button", { class: "btn ink", type: "button", onclick: () => addHostModal() }, icon("plus"), tr("add_host")),
      ),
  );
}
function hostMeter(label, count, total, offText) {
  if (!total) {
    return el("div", { class: "meter off" },
      el("div", { class: "m-top" }, el("span", { class: "m-name", text: label }), el("span", { class: "na", text: offText })),
      el("div", { class: "track" }),
    );
  }
  const percent = Math.min(100, Math.max(1.5, (count / total) * 100));
  return el("div", { class: "meter" },
    el("div", { class: "m-top" },
      el("span", { class: "m-name", text: label }),
      el("span", { class: "m-val" }, String(count), el("small", { text: ` / ${total}` })),
    ),
    el("div", { class: "track" }, el("div", { class: "fill", style: `width:${percent}%;--h:150` })),
  );
}
function hostCard(h) {
  const meta = providerMeta(h.kind);
  const active = h.enabled;
  const included = includedKeys();
  const projected = [...included].filter((k) => modelByKey(k)?.host_id === h.id).length;
  const menuBtn = el("button", { class: "icon-btn", type: "button", "aria-label": tr("options") }, icon("more"));
  menuBtn.onclick = (e) => {
    e.stopPropagation();
    menu(menuBtn, [
      { label: tr("edit"), icon: "gear", onClick: () => editHostModal(h) },
      { label: h.enabled ? tr("disable") : tr("enable"), onClick: () => toggleHost(h) },
      { label: tr("sync"), icon: "refresh", onClick: () => syncHost(h.id) },
      "sep",
      { label: tr("delete"), icon: "trash", danger: true, onClick: () => removeHost(h) },
    ]);
  };
  const auth = h.auth === "vault" ? (h.has_key ? tr("key_ok") : h.kind === "open_code" ? tr("no_key") : tr("key_missing")) : h.auth === "oauth" ? "OAuth" : tr("no_key");
  const integration = (S.integrations || []).find((i) => i.kind === h.kind && i.label === h.label)
    || (S.integrations || []).find((i) => i.kind === h.kind);
  const cacheLabel = integration ? CACHE_LABEL[integration.cache] || integration.cache : null;
  const statusBadge = integration ? STATUS_LABEL[integration.status] || null : null;
  return el("article", { class: "card" + (active ? " plain" : ""), style: `--hue:${meta.hue}` },
    el("div", { class: "c-head" },
      el("div", { class: "avatar", style: `--hue:${meta.hue}` }, icon(meta.icon)),
      el("div", { class: "c-id" },
        el("div", { class: "c-name ellipsis", text: h.label, "data-tip": h.label, "data-tip-sub": h.base_url || null }),
        el("div", { class: "c-state" },
          badge(active ? tr("in_service") : tr("disabled"), active ? "go dot" : ""),
          badge(auth, h.auth === "vault" && !h.has_key && h.kind !== "open_code" ? "caution" : ""),
          cacheLabel ? tipped(badge("cache " + cacheLabel), CACHE_TIP[integration.cache] || "") : null,
          statusBadge ? tipped(badge(statusBadge, integration.status === "verified" ? "go" : integration.status === "blocked" ? "warn" : ""), STATUS_TIP[integration.status] || "") : null,
        ),
      ),
      el("div", { class: "c-top" }, menuBtn),
    ),
    el("div", { class: "c-body" },
      hostMeter(tr("projected_models"), projected, h.models || 0, tr("not_synced")),
      hostMeter(tr("free_models"), h.free_models || 0, h.models || 0, tr("no_model")),
      el("div", { class: "fact" },
        el("span", { class: "name", text: tr("address") }),
        el("span", { class: "mono ellipsis", text: h.base_url || meta.label, "data-tip": h.base_url || meta.label }),
      ),
    ),
    el("div", { class: "c-foot" },
      el("span", { class: "muted", text: tr("synced_at", { t: fmtWhen(h.last_sync) }) }),
      el("div", { class: "p-actions" },
        oauthKind(h.kind) ? el("button", { class: "btn flat sm", type: "button", onclick: () => oauthHost(h) }, icon("key"), oauthKind(h.kind).short) : null,
        el("button", { class: "btn flat sm", type: "button", onclick: () => syncHost(h.id) }, icon("refresh"), tr("sync")),
      ),
    ),
  );
}
function addHostModal() {
  let kind = "openrouter", name = "", base = "", key = "", preset = "";
  const body = el("div", { class: "p-modal-form" },
    field(tr("provider"), select({
      value: preset,
      options: [{ value: "", label: tr("choose_type") }].concat((S.presets || []).map((p) => ({ value: p.key, label: p.label }))),
      onChange: (v) => {
        preset = v;
        const found = (S.presets || []).find((p) => p.key === v);
        if (found) { kind = found.kind; name = found.label; base = found.base_url || ""; }
        renderPage();
      },
    })),
    field(tr("type"), select({ value: kind, options: KINDS.map(([v, l]) => ({ value: v, label: l })), onChange: (v) => { kind = v; } })),
    field(tr("name"), el("input", { class: "p-input", type: "text", placeholder: tr("name_ph"), oninput: (e) => { name = e.target.value; } })),
    field(tr("base_url_optional"), el("input", { class: "p-input", type: "text", placeholder: "https://openrouter.ai/api/v1", oninput: (e) => { base = e.target.value; } })),
    field(tr("api_key"), el("input", { class: "p-input", type: "password", placeholder: "sk-…", oninput: (e) => { key = e.target.value; } })),
    el("div", { class: "p-modal-note", text: tr("add_host_note") }),
  );
  modal({
    title: tr("add_host"),
    body,
    actions: [
      { label: tr("cancel") },
      { label: tr("add_and_sync"), primary: true, icon: "plus", onClick: async () => {
        if (!name.trim()) name = KINDS.find(([v]) => v === kind)?.[1] || tr("host_fallback");
        const out = await act(() => call("hosts.add", { kind, label: name.trim(), base_url: base.trim() || undefined, api_key: key.trim() || undefined, preset: preset || undefined }));
        if (!out) return false;
        if (out.sync && !out.sync.ok) toast(tr("host_added_sync_failed", { e: out.sync.error }), "bad");
        else {
          const applied = await act(() => call("picker.apply"));
          toast(tr("host_added", { models: trn("n_models", out.sync?.count || 0), rows: trn("n_lines", applied?.rows || 0) }));
        }
        await refresh();
        await loadModels();
        go("hosts");
        return true;
      } },
    ],
  });
}
function editHostModal(h) {
  let name = h.label;
  let base = h.base_url || "";
  let key = "";
  const canKey = h.auth !== "oauth" && h.kind !== "ollama";
  const body = el("div", { class: "p-modal-form" },
    field(tr("name"), el("input", { class: "p-input", type: "text", value: name, oninput: (e) => { name = e.target.value; } })),
    field(tr("base_url"), el("input", { class: "p-input", type: "text", value: base, placeholder: tr("provider_default"), oninput: (e) => { base = e.target.value; } })),
    canKey ? field(h.has_key ? tr("new_api_key") : tr("api_key_label"), el("input", { class: "p-input", type: "password", placeholder: h.has_key ? tr("keep_blank") : "sk-…", oninput: (e) => { key = e.target.value; } })) : null,
    el("div", { class: "p-modal-note", text: canKey
      ? tr("edit_host_note_key")
      : tr("edit_host_note_oauth", { p: oauthKind(h.kind)?.label || tr("the_provider") }) }),
  );
  modal({
    title: tr("edit_host_title"),
    body,
    actions: [
      { label: tr("cancel") },
      { label: tr("save"), primary: true, onClick: async () => {
        const params = { id: h.id, label: name.trim() || h.label, base_url: base.trim() };
        if (canKey && key.trim()) params.api_key = key.trim();
        const updated = await act(() => call("hosts.update", params));
        if (!updated) return false;
        if (h.enabled) {
          await act(async () => {
            const out = await call("catalog.sync", { id: h.id });
            const r = (out.results || [])[0];
            if (r && !r.ok) toast(tr("sync_failed_e", { e: r.error }), "bad");
            await call("picker.apply");
          });
        } else {
          await act(() => call("picker.apply"));
        }
        await refresh();
        await loadModels();
        toast(tr("host_updated"));
        return true;
      } },
    ],
  });
}
async function syncHost(id) {
  await act(async () => {
    const out = await call("catalog.sync", { id });
    const r = (out.results || [])[0];
    if (r && !r.ok) throw new Error(r.error || tr("sync_failed"));
    const applied = await call("picker.apply");
    toast(tr("sync_done_lines", { rows: trn("n_lines", applied.rows) }));
    await refresh();
    await loadModels();
  });
}
async function syncAllHosts() {
  await act(async () => {
    const out = await call("catalog.sync", {});
    const failed = (out.results || []).filter((r) => !r.ok);
    await call("picker.apply");
    toast(failed.length ? trn("n_syncs_failed", failed.length) : tr("sync_done_models", { models: trn("n_models", out.models) }));
    await refresh();
    await loadModels();
  });
}
async function toggleHost(h) {
  await act(async () => { await call("hosts.update", { id: h.id, enabled: !h.enabled }); await refresh(); await loadModels(); });
}
async function removeHost(h) {
  const m = modal({
    title: tr("remove_host_title"),
    body: el("div", { class: "p-modal-note", text: tr("remove_host_body", { h: h.label }) }),
    actions: [
      { label: tr("cancel") },
      { label: tr("delete"), primary: true, onClick: async () => { await act(async () => { await call("hosts.remove", { id: h.id }); await call("picker.apply"); await refresh(); await loadModels(); }); return true; } },
    ],
  });
  m.box._modal = true;
}
/// Run a browser/device login for any OAuth host, then sync its catalog.
async function oauthHost(h) {
  const kind = oauthKind(h.kind);
  if (!kind) return;
  if (!kind.start) {
    return act(async () => {
      toast(tr("oauth_cli", { p: kind.label }));
      await call("catalog.sync", { id: h.id });
      await refresh();
    });
  }
  await act(async () => {
    toast(tr("oauth_browser", { p: kind.label }));
    const out = await call(kind.start, { host_id: h.id });
    // Two-step device flow: show the code, wait for the browser, then finish.
    if (kind.finish) {
      const url = out.verification_url || "";
      const code = out.user_code || "";
      if (url || code) {
        const confirmed = await new Promise((resolve) => {
          modal({
            title: tr("oauth_title", { p: kind.label }),
            body: el("div", { class: "p-modal-form" },
              el("div", { class: "p-modal-note", text: tr("oauth_steps") }),
              url ? el("div", { class: "p-modal-note mono", text: url }) : null,
              code ? el("div", { class: "p-modal-note mono", text: tr("oauth_code", { c: code }) }) : null,
            ),
            actions: [
              { label: tr("cancel"), onClick: () => { resolve(false); return true; } },
              { label: tr("finish"), primary: true, onClick: () => { resolve(true); return true; } },
            ],
            onClose: () => resolve(false),
          });
        });
        if (!confirmed) return;
      }
      const done = await call(kind.finish, { host_id: h.id, start: out.start });
      toast(done.ok ? tr("connected_models", { p: kind.label, models: trn("n_models", done.models || 0) }) : (done.error || tr("connect_failed")));
    } else {
      toast(tr(out.mode === "api_key" ? "connected_models" : "connected_oauth_models", { p: kind.label, models: trn("n_models", out.models || 0) }));
    }
    await refresh();
    await loadModels();
  });
}

/// Add a host and immediately offer its OAuth login when it has one.
async function addOAuthHostModal() {
  const kinds = Object.entries(OAUTH_KINDS)
    .filter(([, k]) => k.start)
    .map(([value, k]) => ({ value, label: k.label }));
  let chosen = kinds[0]?.value;
  modal({
    title: tr("oauth_login"),
    body: el("div", { class: "p-modal-form" },
      el("div", { class: "p-modal-note", text: tr("oauth_pick") }),
      select({ value: chosen, options: kinds, onChange: (v) => { chosen = v; } }),
    ),
    actions: [
      { label: tr("cancel") },
      { label: tr("continue"), primary: true, onClick: async () => {
        const created = await call("hosts.add", { kind: chosen, label: OAUTH_KINDS[chosen].label });
        const id = created.host?.id;
        if (!id) throw new Error(tr("host_not_created"));
        await refresh();
        await oauthHost({ id, kind: chosen });
        return true;
      } },
    ],
  });
}

// ---------- models ----------
function renderModels() {
  const actions = [
    headBtn("plus", tr("add_host"), () => addHostModal()),
    headBtn("refresh", tr("reload_catalog"), () => { S.modelsLoaded = false; loadModels().then(renderPage); }),
  ];
  const view = segmented({
    value: S.catalogView,
    options: [{ value: "catalogue", label: tr("view_catalog") }, { value: "picker", label: tr("view_picker") }],
    onChange: (v) => { S.catalogView = v; renderPage(); },
  });
  fill($("page-in"),
    pageHead(tr("tab_models"), tr("models_sub"), actions),
  );
  if (S.catalogView === "picker") return renderPicker(view);
  const included = includedKeys();
  const hostFilter = select({
    value: filters.host,
    options: [{ value: "", label: tr("all_hosts") }, ...S.hosts.map((h) => ({ value: h.id, label: h.label }))],
    onChange: (v) => { filters.host = v; loadModels().then(renderPage); },
  });
  hostFilter.classList.add("compact");
  const toolbar = el("div", { class: "toolbar" },
    view,
    hostFilter,
    el("div", { class: "search" }, icon("search"), el("input", {
      type: "text", placeholder: tr("search_model"), value: filters.query,
      oninput: (e) => { filters.query = e.target.value; },
      onkeydown: (e) => { if (e.key === "Enter") { loadModels().then(renderPage); } },
    })),
    toggle({ checked: filters.free, label: tr("filter_free"), onChange: (v) => { filters.free = v; loadModels().then(renderPage); } }),
    toggle({ checked: filters.tools, label: tr("filter_tools"), onChange: (v) => { filters.tools = v; loadModels().then(renderPage); } }),
    toggle({ checked: filters.latest, label: tr("filter_latest"), onChange: (v) => { filters.latest = v; loadModels().then(renderPage); } }),
    el("span", { class: "muted", text: trn("n_models", S.models.length) }),
  );
  const rows = S.models.map((m) => {
    const inside = included.has(m.key);
    const caps = [];
    if (m.tools) caps.push("tools");
    if (m.reasoning) caps.push("reasoning");
    if (m.vision) caps.push("vision");
    if (m.free) caps.push("free");
    const more = el("button", { class: "icon-btn sm", type: "button", "aria-label": tr("options") }, icon("more"));
    more.onclick = (e) => {
      e.stopPropagation();
      menu(more, [
        { label: tr("probe"), icon: "play", onClick: () => probeModel(m.key) },
        { label: tr("use_for_haiku"), icon: "route", onClick: () => useForTier(m.key, "haiku") },
      ]);
    };
    return el("div", { class: "prow model" },
      el("div", { style: "min-width:0" },
        el("div", { class: "model-name ellipsis", text: m.label, "data-tip": m.label, "data-tip-sub": m.key }),
        el("div", { class: "model-id ellipsis", text: m.family && m.family !== m.id ? `${m.key} · ${m.family}` : m.key }),
      ),
      el("span", { class: "muted small", text: hostLabel(m.host_id) }),
      el("span", { class: "muted small", text: fmtCtx(m.context) }),
      el("div", { class: "caps" }, ...caps.map((c) => badge(c))),
      el("div", { class: "acts" },
        tipped(toggle({ checked: inside, label: "", onChange: (v) => setPickerOverride(m.key, v) }), inside ? tr("in_picker_tip") : tr("add_to_picker")),
        more,
      ),
    );
  });
  $("page-in").append(toolbar);
  $("page-in").append(S.models.length ? el("div", { class: "panel" },
    el("div", { class: "prow model h" },
      el("span", { text: tr("col_model") }),
      el("span", { text: tr("col_host") }),
      el("span", { text: tr("col_context") }),
      el("span", { text: tr("col_caps") }),
      el("span", { class: "right", text: tr("col_in_picker") }),
    ),
    ...rows,
  ) : el("div", { class: "calm" },
    el("span", { class: "ic" }, icon("box")),
    el("span", { text: S.hosts.length ? tr("no_models_sync") : tr("no_models_host") }),
  ));
}
function renderPicker(view) {
  const p = S.picker || {};
  const preview = S.preview || { rows: [] };
  let maxRows = p.max_rows || 30;
  let minContext = p.min_context || 100000;
  let requireTools = p.require_tools !== false;
  let autoNew = p.auto_add_new_free !== false;
  let latestOnly = p.latest_only !== false;
  const providerModes = { ...(p.providers || {}) };
  const effectiveMode = (h) => providerModes[h.id] || (p.mode === "manual" ? "select" : p.include_paid ? "all" : "free");
  const hosts = S.hosts.filter((h) => h.enabled);
  const persist = async () => {
    const picker = await call("picker.get");
    picker.providers = providerModes;
    picker.max_rows = Number(maxRows) || 30;
    picker.min_context = Number(minContext) || 100000;
    picker.require_tools = requireTools;
    picker.auto_add_new_free = autoNew;
    picker.latest_only = latestOnly;
    await call("picker.set", { picker });
  };
  const save = () => act(async () => {
    await persist();
    await refresh();
    toast(tr("picker_saved"));
  });
  const apply = () => act(async () => {
    await persist();
    const out = await call("picker.apply");
    toast(tr("picker_applied", { rows: trn("n_lines", out.rows) }));
    await refresh();
  });
  const providerRows = hosts.map((h) => el("div", { class: "set-line" },
    el("span", { style: "min-width:0" },
      el("b", { text: h.label }),
      el("span", { class: "muted small", text: ` · ${trn("n_models", h.models || 0)} · ${trn("n_free", h.free_models || 0)}` }),
    ),
    select({
      value: effectiveMode(h),
      options: [
        { value: "all", label: tr("mode_all") },
        { value: "free", label: tr("mode_free") },
        { value: "select", label: tr("mode_select") },
      ],
      onChange: (v) => { providerModes[h.id] = v; },
    }),
  ));
  const policy = el("article", { class: "card form-card active" },
    el("div", { class: "c-head" },
      el("div", { class: "avatar", style: "--hue:#7055f0" }, icon("route")),
      el("div", { class: "c-id" },
        el("div", { class: "c-name", text: tr("picker_projection") }),
        el("div", { class: "c-state" }, badge(tr("per_host"), "acc"), badge(trn("n_lines", preview.rows?.length || 0))),
      ),
    ),
    el("div", { class: "c-body" },
      el("div", { class: "p-label", text: tr("per_provider") }),
      ...(providerRows.length ? providerRows : [el("div", { class: "muted small", text: tr("no_active_host") })]),
      el("div", { class: "fields-2" },
        field(tr("max_rows"), el("input", { type: "number", value: maxRows, min: 1, max: 100, oninput: (e) => { maxRows = e.target.value; } })),
        field(tr("min_context"), el("input", { type: "number", value: minContext, min: 100000, step: 1000, oninput: (e) => { minContext = e.target.value; } })),
      ),
      el("div", { class: "set-line" }, el("span", { text: tr("tools_required") }), toggle({ checked: requireTools, onChange: (v) => { requireTools = v; } })),
      el("div", { class: "set-line" }, el("span", { text: tr("auto_add_free") }), toggle({ checked: autoNew, onChange: (v) => { autoNew = v; } })),
      el("div", { class: "set-line" }, el("span", { text: tr("latest_per_family") }), toggle({ checked: latestOnly, onChange: (v) => { latestOnly = v; } })),
      el("div", { class: "muted small", text: tr("picker_modes_note") }),
    ),
    el("div", { class: "c-foot" },
      el("span", { class: "muted small", text: tr("picker_reread") }),
      el("div", { class: "p-actions" },
        el("button", { class: "btn flat", type: "button", onclick: () => repairIntegration() }, icon("refresh"), tr("repair")),
        el("button", { class: "btn", type: "button", onclick: save }, tr("save")),
        el("button", { class: "btn ink", type: "button", onclick: apply }, tr("apply_to_cc")),
      ),
    ),
  );
  const rows = (preview.rows || []).map((r) => el("div", { class: "prow picker" },
    el("div", { style: "min-width:0" },
      el("div", { class: "model-name ellipsis", text: r.label || "—" }),
      el("div", { class: "model-id ellipsis", text: r.model }),
    ),
    el("span", { class: "desc muted small ellipsis", text: r.description || "" }),
    el("span", { class: "mono ellipsis", text: r.behavesAs || "" }),
  ));
  $("page-in").append(el("div", { class: "toolbar" }, view, el("span", { class: "muted", text: trn("n_lines_projected", preview.rows?.length || 0) })));
  $("page-in").append(policy);
  $("page-in").append(rows.length ? el("div", { class: "panel" },
    el("div", { class: "prow picker h" },
      el("span", { text: tr("col_model") }),
      el("span", { text: tr("col_description") }),
      el("span", { text: "behavesAs" }),
    ),
    ...rows,
  ) : el("div", { class: "calm" },
    el("span", { class: "ic" }, icon("route")),
    el("span", { text: tr("no_projected") }),
  ));
}
async function setPickerOverride(key, include) {
  await act(async () => {
    const picker = await call("picker.get");
    picker.overrides = picker.overrides || {};
    picker.overrides[key] = include;
    await call("picker.set", { picker });
    const applied = await call("picker.apply");
    await refresh();
    toast(tr(include ? "model_added_picker" : "model_removed_picker", { rows: trn("n_lines", applied.rows) }));
  });
}
async function probeModel(key) {
  await act(async () => {
    toast(tr("probing"));
    const r = await call("catalog.probe", { key });
    if (r.ok && r.tool) toast(tr("probe_ok_tool", { ms: r.latency_ms, t: r.tool }));
    else if (r.ok) toast(tr("probe_ok_none", { ms: r.latency_ms }));
    else throw new Error(r.error?.message || r.error || `HTTP ${r.status}`);
  });
}
async function useForTier(key, tier) {
  await act(async () => {
    const profile = activeMainProfile();
    const tiers = profile === "*" ? (await call("tiers.get")) : { ...(S.profiles[profile] || {}) };
    const prev = tiers[tier] || {};
    tiers[tier] = { ...nativeRule(), ...prev, enabled: true, mode: "model", target: key, classes: prev.classes || CLASSES.map(([k]) => k) };
    if (profile === "*") await call("tiers.set", { tier, rule: tiers[tier] });
    else await call("profiles.set", { main_model: profile, tiers });
    await refresh();
    toast(`${tier} → ${modelByKey(key)?.label || key} (${profileLabel(profile)})`);
  });
}

// ---------- tiers ----------
const TIER_HUES = { haiku: "#0ea5c6", sonnet: "#7c5cff", opus: "#e0559b", fable: "#c2410c" };
function renderTiers() {
  let promptProfiles = S.state?.profile_prompt !== false;
  const profileSelect = select({
    value: selectedProfile,
    options: profileKeys().map((k) => ({ value: k, label: profileLabel(k), help: S.pending.includes(k) && !S.profiles[k] ? (defaultFollowMain(k) ? tr("pending_help_follow") : tr("pending_help_configure")) : undefined })),
    onChange: (v) => { selectedProfile = v; renderPage(); },
  });
  const promptToggle = toggle({ checked: promptProfiles, onChange: async (v) => {
    await act(async () => { await call("profiles.prompt", { enabled: v }); await refresh(); });
  } });
  const cards = TIERS.map(tierCard);
  const pendingProfiles = S.pending.filter((p) => !S.dismissedProfiles.has(p));
  fill($("page-in"),
    pageHead(tr("tiers_title"), tr("tiers_sub"), [
      headBtn("refresh", tr("reset_tiers"), () => resetTiers()),
    ]),
    pendingProfiles.length ? el("div", { class: "hint" },
      icon("alert"),
      el("span", { text: tr("tiers_pending", { list: pendingProfiles.map(profileLabel).join(", ") }) }),
      el("button", { class: "btn", type: "button", onclick: () => showProfileModal(pendingProfiles[0]) }, tr("configure")),
    ) : null,
    el("article", { class: "card form-card active" },
      el("div", { class: "c-head" },
        el("div", { class: "avatar", style: "--hue:#7c5cff" }, icon("route")),
        el("div", { class: "c-id" },
          el("div", { class: "c-name", text: tr("internal_profile") }),
          el("div", { class: "c-state" }, badge(selectedProfile === "*" ? tr("all_models") : profileLabel(selectedProfile), selectedProfile === "*" ? "" : "acc"), badge(trn("n_tiers_replaced", TIERS.filter((t) => { const r = tierRule(t.key); return r.enabled && r.mode !== "native"; }).length))),
        ),
      ),
      el("div", { class: "c-body" },
        el("div", { class: "row" },
          el("div", { class: "rl", text: tr("profile") }),
          el("div", { class: "rh", text: tr("profile_help") }),
          el("div", { class: "rc" }, profileSelect),
        ),
        el("div", { class: "row" },
          el("div", { class: "rl", text: tr("ask_each") }),
          el("div", { class: "rh", text: tr("ask_each_help") }),
          el("div", { class: "rc" }, promptToggle),
        ),
        el("div", { class: "muted small", text: selectedProfile === "*"
          ? tr("profile_note_default")
          : tr(defaultFollowMain(selectedProfile) ? "profile_note_follow" : "profile_note_custom", { m: profileLabel(selectedProfile) }) }),
      ),
      el("div", { class: "c-foot" },
        el("span", { class: "muted small", text: tr("main_never_replaced") }),
        el("div", { class: "p-actions" },
          S.state?.last_main_model?.startsWith("passerelle/") && S.state.last_main_model !== selectedProfile ? el("button", { class: "btn flat", type: "button", onclick: () => { selectedProfile = S.state.last_main_model; renderPage(); } }, tr("current_model_profile")) : null,
          selectedProfile !== "*" && S.profiles[selectedProfile] ? el("button", { class: "btn flat", type: "button", onclick: () => removeProfile() }, icon("trash"), tr("delete")) : null,
        ),
      ),
    ),
    el("div", { class: "cards tiers" }, ...cards),
  );
}
function tierCard(t) {
  const r = tierRule(t.key);
  let mode = r.enabled ? r.mode : "native";
  let target = r.target || "";
  const classes = new Set(r.classes || CLASSES.map(([k]) => k));
  let guard = r.context_guard !== false;
  const modeSelect = select({
    value: mode,
    options: [{ value: "native", label: tr("anthropic_native") }, { value: "model", label: tr("replace_with") }, { value: "follow_main", label: tr("follow_main_model") }],
    onChange: (v) => {
      mode = v;
      card.dataset.mode = v;
      const tag = card.querySelector(".tier-tag");
      if (tag) {
        tag.className = "badge tier-tag" + (v === "native" ? "" : " live");
        tag.textContent = v === "native" ? tr("tag_native") : v === "model" ? tr("tag_replaced") : tr("tag_follows");
      }
      const hint = card.querySelector(".tier-hint");
      if (hint) hint.textContent = v === "model" ? tr("hint_model") : v === "follow_main" ? tr("hint_follow") : tr("hint_native");
    },
  });
  const targetOptions = [{ value: "", label: tr("choose_model") }, ...S.models.filter((m) => m.tools).map((m) => ({ value: m.key, label: m.label, help: `${hostLabel(m.host_id)} · ${fmtCtx(m.context)}${m.free ? " · free" : ""}` }))];
  if (target && !S.models.some((m) => m.key === target)) targetOptions.push({ value: target, label: target });
  const targetSelect = select({ value: target, options: targetOptions, onChange: (v) => { target = v; } });
  const classChips = CLASSES.map(([k, label]) => {
    const b = el("button", { class: "class-chip" + (classes.has(k) ? " on" : ""), type: "button" }, classes.has(k) ? icon("check") : null, label);
    b.onclick = () => { if (classes.has(k)) classes.delete(k); else classes.add(k); b.classList.toggle("on"); fill(b, classes.has(k) ? icon("check") : null, label); };
    return b;
  });
  const card = el("article", { class: "card form-card", "data-mode": mode },
    el("div", { class: "c-head" },
      el("div", { class: "avatar", style: `--hue:${TIER_HUES[t.key] || "#7c5cff"}`, text: t.label.slice(0, 1) }),
      el("div", { class: "c-id" },
        el("div", { class: "c-name", text: t.label }),
        el("div", { class: "c-state" },
          badge(mode === "native" ? tr("tag_native") : mode === "model" ? tr("tag_replaced") : tr("tag_follows"), "tier-tag" + (mode === "native" ? "" : " acc")),
          el("span", { text: t.native }),
        ),
      ),
    ),
    el("div", { class: "c-body" },
      field(tr("mode"), modeSelect),
      field(tr("target_model"), targetSelect),
      el("div", {}, el("span", { class: "p-label", text: tr("apply_to") }), el("div", { class: "classes" }, ...classChips)),
      el("div", { class: "set-line" }, el("span", { text: tr("context_guard") }), toggle({ checked: guard, onChange: (v) => { guard = v; } })),
    ),
    el("div", { class: "c-foot" },
      el("span", { class: "muted small tier-hint", text: mode === "model" ? tr("hint_model") : mode === "follow_main" ? tr("hint_follow") : tr("hint_native") }),
      el("button", { class: "btn ink sm", type: "button", onclick: () => saveTier(t.key, { enabled: mode !== "native", mode: mode === "native" ? "native" : mode, target: mode === "model" ? (target || null) : null, classes: [...classes], apply_to_explicit: false, context_guard: guard, max_input_tokens: r.max_input_tokens || null, fallback: r.fallback || [] }) }, tr("save")),
    ),
  );
  return card;
}
async function saveTier(tier, rule) {
  await act(async () => {
    if (rule.enabled && rule.mode === "model" && !rule.target) throw new Error(tr("pick_target"));
    if (selectedProfile === "*") await call("tiers.set", { tier, rule });
    else {
      const tiers = { ...(S.profiles[selectedProfile] || {}) };
      tiers[tier] = rule;
      await call("profiles.set", { main_model: selectedProfile, tiers });
    }
    await refresh();
    toast(tr("tier_saved", { t: tier }));
  });
}
async function resetTiers() {
  const follow = foreignMainDefaultsToFollow(selectedProfile);
  const rule = follow ? followMainRule() : nativeRule();
  const m = modal({
    title: tr("reset_title"),
    body: el("div", { class: "p-modal-note", text: tr(follow ? "reset_body_follow" : "reset_body_native", { m: profileLabel(selectedProfile) }) }),
    actions: [
      { label: tr("cancel") },
      { label: tr("reset"), primary: true, onClick: async () => {
        await act(async () => {
          if (selectedProfile === "*") {
            for (const t of TIERS) await call("tiers.set", { tier: t.key, rule });
          } else {
            const tiers = {};
            for (const t of TIERS) tiers[t.key] = rule;
            await call("profiles.set", { main_model: selectedProfile, tiers });
          }
          await refresh();
          toast(follow ? tr("tiers_reset_follow") : tr("tiers_reset_native"));
        });
        return true;
      } },
    ],
  });
  m.box._modal = true;
}
async function removeProfile() {
  if (selectedProfile === "*" || !S.profiles[selectedProfile]) return;
  await act(async () => {
    await call("profiles.remove", { main_model: selectedProfile });
    selectedProfile = "*";
    await refresh();
    toast(tr("profile_deleted"));
  });
}

// ---------- usage ----------
function renderUsage() {
  if (S.usage === null) {
    fill($("page-in"), pageHead(tr("tab_usage"), tr("usage_sub_loading"), []), el("div", { class: "calm" }, el("span", { class: "ic" }, icon("activity")), el("span", { text: tr("usage_loading") })));
    if (!S.usageLoading) loadUsage();
    return;
  }
  const sum = S.usage.summary || {};
  const records = Array.isArray(S.usage.records) ? S.usage.records : [];
  const cost = sum.cost_usd == null ? "—" : fmtCost(sum.cost_usd);
  const hit = sum.cache_hit_rate == null ? "—" : tr("pct", { n: Math.round(sum.cache_hit_rate * 100) });
  let day = "";
  const body = [];
  for (const r of records) {
    const d = new Date(r.at);
    const label = d.toDateString() === new Date().toDateString() ? tr("today") : d.toLocaleDateString(locale(), { weekday: "long", day: "numeric", month: "long" });
    if (label !== day) { day = label; body.push(el("div", { class: "day", text: label })); }
    const route = [r.host_id ? hostLabel(r.host_id) : null, r.class, r.routed_model && r.routed_model !== r.requested_model ? r.routed_model : null].filter(Boolean).join(" · ");
    const latency = `${r.ttft_ms == null ? "—" : `${r.ttft_ms} ms`} / ${r.duration_ms == null ? "—" : r.duration_ms < 1000 ? `${r.duration_ms} ms` : `${dec((r.duration_ms / 1000).toFixed(1))} s`}`;
    body.push(el("div", { class: "prow use" },
      el("span", { class: "muted", text: fmtClock(r.at) }),
      el("div", { style: "min-width:0" },
        el("div", { class: "model-name ellipsis", text: displayModel(r.requested_model), "data-tip": r.requested_model, "data-tip-sub": latency }),
        el("div", { class: "model-id ellipsis", text: route || "—" }),
      ),
      el("span", {}, el("span", { class: "state " + (r.status >= 400 ? "stop" : "go"), text: String(r.status) })),
      el("span", { class: "muted small", text: tr("tokens_in_out", { i: fmtCompact(r.input_tokens), o: fmtCompact(r.output_tokens) }) }),
      el("span", { class: "muted small", text: `${fmtCompact(r.cache_read_tokens || 0)} / ${fmtCompact(r.cache_write_tokens || 0)}` }),
      el("span", { class: "mono", text: fmtCost(r.cost_usd) }),
    ));
  }
  fill($("page-in"),
    pageHead(tr("tab_usage"), tr("usage_sub"), [
      headBtn("refresh", tr("reload_log"), () => { S.usage = null; renderPage(); }),
      headBtn("trash", tr("clear_log"), () => clearUsage(), { danger: true }),
    ]),
    el("div", { class: "stats" },
      stat(tr("st_requests"), fmtNum(sum.requests), trn("n_errors", sum.errors || 0)),
      stat(tr("st_tokens"), fmtNum((sum.input_tokens || 0) + (sum.output_tokens || 0)), tr("tokens_in_out", { i: fmtNum(sum.input_tokens), o: fmtNum(sum.output_tokens) })),
      stat(tr("st_cache"), hit, tr("cache_read_written", { r: fmtNum(sum.cache_read_tokens), w: fmtNum(sum.cache_write_tokens) })),
      stat(tr("st_cost"), cost, tr("per_catalog")),
    ),
    records.length ? el("div", { class: "panel" },
      el("div", { class: "prow use h" },
        el("span", { text: tr("col_time") }),
        el("span", { text: tr("col_model") }),
        el("span", { text: tr("col_status") }),
        el("span", { text: tr("col_tokens") }),
        el("span", { text: tr("col_cache") }),
        el("span", { text: tr("col_cost") }),
      ),
      ...body,
    ) : el("div", { class: "calm" },
      el("span", { class: "ic" }, icon("activity")),
      el("span", { text: tr("no_requests") }),
    ),
  );
}
async function loadUsage() {
  S.usageLoading = true;
  try {
    const [summary, records] = await Promise.all([call("usage.summary", { limit: 10000 }), call("usage.records", { limit: 200 })]);
    S.usage = { summary, records: Array.isArray(records) ? records : [] };
  } catch (e) {
    S.usage = { summary: {}, records: [] };
    toast(String(e), "bad");
  } finally {
    S.usageLoading = false;
    if (page === "usage") renderPage();
  }
}
async function clearUsage() {
  const m = modal({
    title: tr("clear_title"),
    body: el("div", { class: "p-modal-note", text: tr("clear_body") }),
    actions: [
      { label: tr("cancel") },
      { label: tr("clear"), primary: true, onClick: async () => { await act(async () => { await call("usage.clear"); S.usage = null; loadUsage(); }); return true; } },
    ],
  });
  m.box._modal = true;
}

// ---------- settings ----------
function settingsRow(label, help, control, { stack = false } = {}) {
  return el("div", { class: "row" + (stack ? " stack" : "") },
    el("div", { class: "rl", text: label }),
    help ? el("div", { class: "rh", text: help }) : null,
    el("div", { class: "rc" }, control),
  );
}
function pathControl(path) {
  return el("div", { class: "path-row" },
    el("code", { class: "path", text: path || "—" }),
    path ? el("button", { class: "icon-btn sm", type: "button", "aria-label": tr("copy"), "data-tip": tr("copy"), onclick: () => copyText(path) }, icon("copy")) : null,
  );
}
function openSettings(startTab = S.settingsTab || "integration") {
  const st = S.state || {};
  const paths = st.paths || {};
  const int = st.integration || {};
  const proxy = st.proxy || {};
  let autoMode = st.config?.safety?.auto_mode_native !== false;
  let permissionsNative = st.config?.safety?.permissions_native !== false;
  const checks = S.doctor?.checks || [];
  let tab = startTab;
  let dirty = false;
  let m = null;
  const touch = () => { dirty = true; paintFoot(); };
  const shell = el("div", { class: "settings-shell" });
  const panes = {
    integration: () => [
      settingsRow("Claude Code", tr("s_cc_help"), badge(int.conflicts?.length ? tr("int_fix") : int.picker_rows ? tr("int_ready") : tr("int_install"), int.conflicts?.length ? "warn" : int.picker_rows ? "go dot" : "caution")),
      settingsRow(tr("s_settings"), tr("s_settings_help"), pathControl(paths.claude_settings), { stack: true }),
      settingsRow(tr("base_url"), tr("s_base_url_help"), pathControl(int.base_url || proxy.base_url), { stack: true }),
      settingsRow(tr("picker_projection"), tr("s_projection_help"), el("span", { class: "mono", text: tr("s_projection_val", { rows: trn("n_lines", int.picker_rows || 0), n: int.model_settings || 0 }) })),
      settingsRow(tr("conflicts"), tr("s_conflicts_help"), int.conflicts?.length ? el("div", { class: "caps" }, ...int.conflicts.map((c) => badge(c, "warn"))) : badge(tr("none_m"))),
      settingsRow(tr("s_mod"), tr("s_mod_help"), el("div", { class: "caps" },
        modBadge(S.state?.claude_mod),
        S.state?.claude_mod?.installed
          ? el("button", { class: "btn", type: "button", onclick: async () => { await installMod(); paint(); } }, icon("refresh"), tr("repair_mod"))
          : el("button", { class: "btn", type: "button", onclick: async () => { await installMod(); paint(); } }, tr("install")),
        S.state?.claude_mod?.installed ? el("button", { class: "btn flat", type: "button", onclick: async () => { await uninstallMod(); paint(); } }, tr("remove_mod")) : null,
      ), { stack: true }),
      settingsRow(tr("s_offer_mod"), tr("s_offer_mod_help"), toggle({ checked: S.state?.claude_mod?.prompt !== false, onChange: async (v) => {
        await act(async () => { await call("mod.prompt", { enabled: v }); await refresh(); });
      } })),
      el("div", { class: "settings-pane-actions" },
        el("button", { class: "btn", type: "button", onclick: async () => { await repairIntegration(); paint(); } }, icon("refresh"), tr("repair")),
        el("button", { class: "btn flat", type: "button", onclick: () => uninstallIntegration() }, tr("uninstall")),
        el("button", { class: "btn flat", type: "button", onclick: async () => { await runDoctor(); paint(); } }, icon("activity"), tr("doctor")),
      ),
    ],
    security: () => [
      settingsRow(tr("s_auto_mode"), tr("s_auto_mode_help"), toggle({ checked: autoMode, onChange: (v) => { autoMode = v; touch(); } })),
      settingsRow(tr("s_perms"), tr("s_perms_help"), toggle({ checked: permissionsNative, onChange: (v) => { permissionsNative = v; touch(); } })),
      el("p", { class: "muted small", text: tr("s_safety_note") }),
    ],
    appearance: () => {
      const sw = el("div", { class: "swatches", role: "radiogroup" });
      fill(sw, Object.entries(ACCENTS).map(([k, [l, dk]]) => el("button", {
        class: "swatch" + (k === accent ? " sel" : "") + (k === "graphite" && isDark() ? " light-ink" : ""),
        type: "button", role: "radio", "aria-checked": String(k === accent), "aria-label": ACCENT_NAMES[k] || k, "data-tip": ACCENT_NAMES[k] || k,
        style: `--sw:${isDark() ? dk : l}`,
        onclick: () => { accent = k; store.set("accent", k); applyAccent(); paint(); },
      }, icon("check"))));
      return [
        settingsRow(tr("theme"), tr("theme_help"), segmented({ value: theme, options: THEMES.map((t) => ({ value: t, label: tr("theme_" + t) })), onChange: (v) => { theme = v; store.set("theme", v); applyTheme(); paint(); } })),
        settingsRow(tr("accent"), tr("accent_help"), sw, { stack: true }),
        settingsRow(tr("buttons_order"), tr("buttons_order_help"), segmented({ value: wcOrder, options: [{ value: "classic", label: "Windows / Linux" }, { value: "macos", label: "macOS" }], onChange: (v) => { wcOrder = v; store.set("wcorder", v); renderWindowButtons(); } })),
        settingsRow(tr("buttons_side"), tr("buttons_side_help"), segmented({ value: wcSide, options: [{ value: "left", label: tr("side_left") }, { value: "right", label: tr("side_right") }], onChange: (v) => { wcSide = v; store.set("wcside", v); renderWindowButtons(); } })),
        settingsRow(tr("language"), tr("language_help"), select({
          value: I18N[langPref] ? langPref : "",
          options: [{ value: "", label: tr("lang_system", { l: LANG_NAMES[systemLang()] }) }, ...Object.entries(LANG_NAMES).map(([v, label]) => ({ value: v, label }))],
          onChange: (v) => setLang(v),
        })),
        el("p", { class: "muted small", text: tr("prefs_local") }),
      ];
    },
    paths: () => [
      settingsRow(tr("p_config"), tr("p_config_help"), pathControl(paths.config), { stack: true }),
      settingsRow(tr("p_state"), tr("p_state_help"), pathControl(paths.state), { stack: true }),
      settingsRow(tr("p_claude"), tr("p_claude_help"), pathControl(paths.claude_config), { stack: true }),
      settingsRow(tr("p_claude_settings"), tr("p_claude_settings_help"), pathControl(paths.claude_settings), { stack: true }),
      settingsRow(tr("version"), tr("p_version_help"), el("span", { class: "mono", text: st.version || "—" })),
    ],
    diagnostic: () => [
      el("div", { class: "settings-pane-actions", style: "margin-top:0" },
        el("button", { class: "btn ink", type: "button", onclick: async () => { await runDoctor(); paint(); } }, icon("activity"), tr("run_doctor")),
      ),
      checks.length ? el("div", { class: "sw-list" }, ...checks.map((c) => {
        const ok = c.status === "ok";
        return el("div", { class: "sw-row doctor-check " + (ok ? "ok" : "bad") },
          el("span", { class: "sw-mark" }, icon(ok ? "check" : "alert")),
          el("div", { style: "min-width:0" },
            el("div", { class: "sw-label", text: c.name }),
            el("div", { class: "muted small", text: c.detail || "" }),
            c.fix ? el("div", { class: "fix", text: c.fix }) : null,
          ),
          badge(c.status, ok ? "go" : "warn"),
        );
      })) : el("div", { class: "calm" },
        el("span", { class: "ic" }, icon("activity")),
        el("span", { text: tr("doctor_empty") }),
      ),
    ],
    about: () => [
      el("div", { class: "about" },
        el("div", { class: "mark big", "aria-hidden": "true" }, el("span", { class: "glyph" })),
        el("div", {},
          el("div", { class: "about-name", text: "Passerelle" }),
          el("div", { class: "muted", text: tr("version_v", { v: st.version || "?" }) }),
          el("div", { class: "about-st", text: tr("about_st") }),
        ),
        el("div", { class: "about-act" },
          el("button", { class: "btn flat", type: "button", onclick: () => invoke("open_url", { url: "https://github.com/moukrea/passerelle" }).catch((e) => toast(String(e), "bad")) }, icon("external"), tr("source")),
        ),
      ),
      el("p", { class: "muted small", text: tr("about_note") }),
    ],
  };
  const LABELS = trMap("set_", Object.keys(panes));
  function paint() {
    fill(shell,
      el("div", { class: "stabs", role: "tablist" }, Object.keys(panes).map((k) => el("button", {
        class: "stab" + (k === tab ? " sel" : ""), type: "button", role: "tab",
        onclick: () => { tab = k; S.settingsTab = k; paint(); },
      }, LABELS[k]))),
      el("div", { class: "pane" }, el("h4", { text: LABELS[tab] }), ...panes[tab]()),
    );
  }
  function paintFoot() {
    const foot = m && m.box.querySelector(".m-foot");
    if (!foot) return;
    fill(foot,
      dirty ? el("span", { class: "left", text: tr("unsaved") }) : null,
      el("button", { class: "btn", type: "button", onclick: () => m.close() }, dirty ? tr("cancel") : tr("close")),
      el("button", { class: "btn ink", type: "button", disabled: !dirty, onclick: async () => { await saveSafety(autoMode, permissionsNative); dirty = false; m.close(); } }, tr("save")),
    );
  }
  paint();
  S.settingsTab = tab;
  m = modal({ title: tr("settings"), body: shell, wide: true, actions: [{ label: tr("close") }], onClose: () => { if (settingsRepaint === repaint) settingsRepaint = null; } });
  paintFoot();
  // A language change repaints the dialog in place: title, tabs, pane and footer.
  function repaint() {
    m.box.querySelector(".m-head h3").textContent = tr("settings");
    m.box.querySelector(".m-head .icon-btn").setAttribute("aria-label", tr("close"));
    paint();
    paintFoot();
  }
  settingsRepaint = repaint;
}
async function repairIntegration() {
  await act(async () => { await call("integration.repair"); toast(tr("integration_repaired")); await refresh(); });
}
async function uninstallIntegration() {
  const m = modal({
    title: tr("uninstall_title"),
    body: el("div", { class: "p-modal-note", text: tr("uninstall_body") }),
    actions: [
      { label: tr("cancel") },
      { label: tr("remove"), primary: true, onClick: async () => { await act(async () => { await call("integration.uninstall"); toast(tr("integration_removed")); await refresh(); }); return true; } },
    ],
  });
  m.box._modal = true;
}
async function runDoctor() {
  await act(async () => { S.doctor = await call("doctor.run"); toast(S.doctor.ok ? tr("doctor_ok") : tr("doctor_bad"), S.doctor.ok ? "" : "bad"); renderPage(); });
}
async function saveSafety(autoMode, permissionsNative) {
  await act(async () => { await call("safety.set", { auto_mode_native: autoMode, permissions_native: permissionsNative }); toast(tr("safety_applied")); await refresh(); });
}

// ---------- page dispatch ----------
function renderPage() {
  const root = $("page-in");
  if (S.offline) {
    fill(root,
      pageHead(tr("off_title"), tr("off_sub"), []),
      el("div", { class: "empty" },
        el("div", { class: "empty-ico" }, icon("server")),
        el("h2", { text: tr("off_h") }),
        el("p", { text: tr("off_body") }),
        el("div", { class: "btn-row" },
          el("button", { class: "btn ink", type: "button", onclick: () => act(async () => { await invoke("start_daemon"); setTimeout(() => refresh(), 700); }) }, tr("start_now")),
          el("button", { class: "btn", type: "button", onclick: () => refresh() }, tr("retry")),
        ),
      ),
    );
  } else {
    fill(root);
    ({ overview: renderOverview, hosts: renderHosts, models: renderModels, tiers: renderTiers, usage: renderUsage }[page] || renderOverview)();
  }
  root.classList.remove("enter");
  requestAnimationFrame(() => root.classList.add("enter"));
  renderBar();
  moveTabIndicator(true);
}

// ---------- boot ----------
async function boot() {
  applyTheme();
  applyAccent();
  renderWindowButtons();
  syncMaximized();
  if (!PAGES.some(([p]) => p === page)) page = "overview";
  paintStatic();
  await refresh({ render: false });
  await loadModels();
  renderPage();
  maybePromptProfile();
  setInterval(async () => {
    try {
      const st = await call("state");
      S.state = st;
      S.pending = st.pending_profiles || [];
      S.offline = false;
      renderBar();
      if (page === "overview") renderPage();
      maybePromptProfile();
    } catch {
      S.offline = true;
      renderBar();
      if (page === "overview") renderPage();
    }
  }, 3500);
}
boot();
