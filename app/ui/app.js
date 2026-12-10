// Claude Passerelle. A thin client over the daemon's control socket.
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

const PAGES = trPairs("tab_", ["hosts", "tiers", "models", "usage"]);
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
  right: "M9 6l6 6-6 6",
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
  download: "M12 4v11M7 10l5 5 5-5M5 20h14",
};

let S = {
  state: null,
  hosts: [],
  tiers: {},
  picker: null,
  preview: null,
  models: [],
  modelsLoaded: false,
  presets: [],
  integrations: [],
  usage: null,
  usageLoading: false,
  doctor: null,
  offline: false,
  modalOpen: false,
  modLater: false,
  catalogView: "catalogue",
  settingsTab: "integration",
  usageFilter: "all",
};
let page = store.get("page", "hosts");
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
  if (alias?.label) return alias.label;
  if (modelByKey(id)?.label) return modelByKey(id).label;
  const row = /^passerelle\/(?:tier\/|claude-tier-)(\w+)-(auto|handpicked)$/.exec(id || "");
  if (row) return `Passerelle: ${row[1][0].toUpperCase()}${row[1].slice(1)} tier (${row[2]})`;
  return String(id || "—").replace(/^passerelle\//, "");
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
    copilot: { icon: "key", hue: "#8b949e" },
    grok: { icon: "spark", hue: "#1d9bf0" },
    codebuddy: { icon: "box", hue: "#00b96b" },
    antigravity: { icon: "globe", hue: "#4285f4" },
  }[kind] || { icon: "globe", hue: "#7055f0" };
}
// A search field that keeps the focus and the caret when its screen is redrawn.
let searchFocus = null;
function searchBox(id, value, placeholder, onInput) {
  const input = el("input", { type: "search", class: "tr-search sc-search", placeholder, value: value || "", "data-sid": id, "aria-label": placeholder });
  input.addEventListener("input", () => onInput(input.value));
  input.addEventListener("focus", () => { searchFocus = id; });
  // A redraw removes the focused field (and fires blur): only a blur that leaves
  // no field of this id focused afterwards means the person left the search.
  input.addEventListener("blur", () => setTimeout(() => {
    if (searchFocus === id && document.activeElement?.dataset?.sid !== id) searchFocus = null;
  }, 50));
  input.addEventListener("keydown", (e) => { if (e.key === "Escape" && input.value) { e.stopPropagation(); input.value = ""; onInput(""); } });
  if (searchFocus === id) queueMicrotask(() => { input.focus(); const n = input.value.length; input.setSelectionRange(n, n); });
  return input;
}
/** Does any of these texts contain every word of the query? */
function matches(query, ...texts) {
  const words = String(query || "").toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return true;
  const hay = texts.filter(Boolean).join(" ").toLowerCase();
  return words.every((w) => hay.includes(w));
}

// Real logos (app/ui/logos, LobeHub Icons, MIT). "-color" files keep their colors;
// the others are one-colour marks painted in the text colour, so they follow the theme.
const LOGO_BY_KIND = {
  openrouter: "openrouter-color", open_code: "opencode", copilot: "githubcopilot", openai: "openai",
  grok: "grok", mistral: "mistral-color", antigravity: "antigravity-color", codebuddy: "codebuddy-color",
  ollama: "ollama", anthropic_native: "claude-color", claude_code: "claudecode-color",
};
const LOGO_BY_PROVIDER = {
  anthropic: "anthropic", xai: "xai", google: "gemini-color", tencent: "hunyuan-color", alibaba: "qwen-color", baidu: "wenxin-color",
  byteplus: "bytedance-color", cerebras: "cerebras-color", cohere: "cohere-color", deepseek: "deepseek-color",
  groq: "groq", meta: "meta-color", microsoft: "azureai-color", minimax: "minimax-color", moonshot: "kimi",
  nvidia: "nvidia-color", reflection: "reflection-color", stepfun: "stepfun-color", xiaomi: "xiaomimimo", zai: "zai",
  or: "openrouter-color", oc: "opencode", copilot: "githubcopilot", openai: "openai", mistral: "mistral-color",
};
/** A provider's avatar: its logo when known, else the generic icon in its hue. */
function providerAvatar(kind, providerKey, cls = "avatar") {
  const file = (kind !== "custom_openai" && LOGO_BY_KIND[kind]) || LOGO_BY_PROVIDER[providerKey] || LOGO_BY_KIND[kind];
  if (!file) {
    const meta = providerMeta(kind);
    return el("div", { class: cls, style: `--hue:${meta.hue}` }, icon(meta.icon));
  }
  const url = `logos/${file}.svg`;
  const mark = file.endsWith("-color")
    ? el("span", { class: "logo", style: `background-image:url(${url})` })
    : el("span", { class: "logo mono", style: `-webkit-mask-image:url(${url});mask-image:url(${url})` });
  return el("div", { class: cls + " has-logo" }, mark);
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
        class: "opt" + (o.value === current ? " sel" : "") + (o.disabled ? " dis" : ""), type: "button", role: "option",
        disabled: !!o.disabled, "aria-disabled": String(!!o.disabled),
        onclick: () => { if (o.disabled) return; current = o.value; paint(); closePop(); onChange && onChange(current); },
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
    el("div", { class: "m-foot" }),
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
  let closable = true;
  x.onclick = () => { if (closable) close(); };
  $("layer").append(scrim);
  modalStack.push(close);
  S.modalOpen = true;
  closePop();
  setTimeout(() => { const f = box.querySelector("input:not([type=checkbox]), textarea, .m-foot .btn.ink"); if (f) f.focus(); }, 30);
  const foot = box.querySelector(".m-foot");
  const actionBtn = (a) => el("button", {
    class: "btn" + (a.primary ? " ink" : "") + (a.danger ? " danger" : ""), type: "button", disabled: !!a.disabled,
    onclick: async () => { if (a.onClick) { const keep = await a.onClick(api); if (keep === false) return; } close(); },
  }, a.icon ? icon(a.icon) : null, a.label);
  const api = {
    close, box,
    open: () => scrim.isConnected,
    setTitle: (t) => { box.querySelector(".m-head h3").textContent = t; },
    setBody: (b) => fill(box.querySelector(".m-body"), b),
    setActions: (list) => { fill(foot, ...list.map(actionBtn)); box.classList.toggle("no-foot", !list.length); },
    // An installing dialog cannot be closed: the installer closes the window.
    setClosable: (on) => { closable = on; x.hidden = !on; scrim.onmousedown = on ? (e) => { if (e.target === scrim) close(); } : null; },
  };
  // Every action, first ones included, gets the dialog's api (showUpdate's install needs it).
  fill(foot, ...actions.map(actionBtn));
  return api;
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
// ---------- updates (as in Claude Bascule) ----------
function renderUpdatePill() {
  const up = S.state?.update || {};
  const updEl = $("upd");
  updEl.hidden = !up.available;
  if (up.available) fill(updEl, el("button", { class: "upd-pill", type: "button", "data-tip": tr("update_tip", { v: up.latest }), onclick: openUpdate }, icon("download"), el("span", { text: tr("update_pill") })));
}
function notesView(md) {
  const box = el("div", { class: "notes" });
  let list = null;
  for (const raw of String(md || "").split(/\r?\n/)) {
    const line = raw.replace(/\*\*(.+?)\*\*/g, "$1").replace(/\[([^\]]+)\]\([^)]+\)/g, "$1").replace(/`([^`]+)`/g, "$1").trim();
    if (!line) { list = null; continue; }
    if (/^Install or update/.test(line)) continue;
    if (/^#\s/.test(line)) { list = null; box.append(el("div", { class: "notes-ver", text: line.replace(/^#\s*/, "") })); continue; }
    if (/^#{2,6}\s/.test(line)) {
      list = null;
      const h = line.replace(/^#+\s*/, "");
      const k = { "New": "notes_new", "Fixes": "notes_fixes", "Faster": "notes_faster", "Breaking changes": "notes_breaking", "Other changes": "notes_other" }[h];
      box.append(el("h5", { text: k ? tr(k) : h }));
      continue;
    }
    if (/^[-*]\s/.test(line)) { if (!list) { list = el("ul"); box.append(list); } list.append(el("li", { text: line.slice(2) })); continue; }
    list = null;
    box.append(el("p", { text: line }));
  }
  return box;
}
// What is new, then an installing state the window cannot leave (the installer closes and
// reopens the app); if the app is still here after two minutes, it did not work.
function updHero(title, sub) {
  return el("div", { class: "upd-hero" }, el("div", { class: "mark big", "aria-hidden": "true" }, el("span", { class: "glyph" })),
    el("div", { class: "upd-hero-t" }, el("div", { class: "upd-v", text: title }), el("div", { class: "muted", text: sub })));
}
function openUpdate() {
  // What the daemon knew may be an hour old: look again before offering.
  const m0 = modal({ title: tr("update_avail_title"), body: el("div", { class: "wait" }, el("span", { class: "spinner" }), tr("update_checking")) });
  call("update.check").then((fresh) => {
    if (!m0.open()) return;
    m0.close();
    if (fresh && S.state) S.state.update = fresh;
    if (fresh && !fresh.available && !fresh.error) {
      modal({ title: tr("update_none_title"), body: el("p", { text: tr("update_none", { v: fresh.current }) }), actions: [{ label: tr("close"), primary: true }] });
      renderUpdatePill();
      return;
    }
    showUpdate();
  }).catch(() => { if (m0.open()) { m0.close(); showUpdate(); } });
}
function showUpdate() {
  const up = S.state?.update || {};
  const ask = () => [
    { label: tr("update_later") },
    { label: tr("update_go"), primary: true, icon: "download", onClick: (m) => { install(m); return false; } },
  ];
  const offer = () => el("div", { class: "upd" },
    updHero(`Claude Passerelle ${up.latest}`, tr("update_body", { c: up.current })),
    up.notes ? el("div", { class: "upd-notes" }, el("div", { class: "upd-h", text: tr("update_notes") }), notesView(up.notes)) : null);
  async function install(m) {
    m.setTitle(tr("update_installing_title"));
    m.setClosable(false);
    m.setActions([]);
    m.setBody(el("div", { class: "upd" },
      updHero(tr("update_installing", { v: up.latest }), tr("update_restart_note")),
      el("div", { class: "progress indeterminate", role: "progressbar", "aria-label": tr("update_installing_title") }, el("span"))));
    const failed = (why) => {
      m.setTitle(tr("update_avail_title"));
      m.setClosable(true);
      m.setBody(el("div", { class: "upd" }, updHero(`Claude Passerelle ${up.latest}`, tr("update_failed")), why ? el("p", { class: "muted small", text: why }) : null));
      m.setActions(ask());
    };
    try { await invoke("apply_update"); } catch (e) { failed(String(e)); return; }
    setTimeout(() => { if (m.open()) failed(""); }, 120000);
  }
  modal({ title: tr("update_avail_title"), body: offer(), actions: ask() });
}
/** A window opened after a while, or brought back after an hour: look now, not at the next hourly check. */
function maybeCheckUpdate(maxAge) {
  const st = S.state;
  if (!st || st.config?.app?.check_updates === false) return;
  const up = st.update || {};
  if (!up.checked_at || Date.now() - up.checked_at > maxAge) call("update.check").then((r) => { st.update = r; renderUpdatePill(); }).catch(() => {});
}
window.addEventListener("focus", () => maybeCheckUpdate(3600000));

// ---------- quick switch: native only / native + providers ----------
async function setNativeOnly(on) {
  await act(async () => {
    await call("routing.native_only", { on });
    await refresh();
  });
}
function renderModeSwitch() {
  const box = $("mode");
  const nativeOnly = !!S.state?.native_only;
  box.hidden = !S.state || S.offline;
  box.dataset.tip = tr(nativeOnly ? "mode_native_tip" : "mode_all_tip");
  fill(box, ...[[true, tr("mode_native")], [false, tr("mode_all")]].map(([v, label]) => el("button", {
    type: "button", class: v === nativeOnly ? "sel" : "", "aria-pressed": String(v === nativeOnly),
    onclick: () => { if (v !== nativeOnly) setNativeOnly(v); },
  }, label)));
}

function renderBar() {
  const counts = { hosts: S.hosts.length || null, tiers: null, models: null, usage: null };
  for (const [p, label] of PAGES) {
    const b = tabBtns[p];
    const c = counts[p];
    fill(b, label, c ? el("span", { class: "n", text: c }) : null);
    b.classList.toggle("sel", p === page);
    b.setAttribute("aria-selected", String(p === page));
  }
  moveTabIndicator(!firstBar);
  firstBar = false;
  setOnline(!S.offline && !!S.state?.proxy?.running);
  renderUpdatePill();
  renderModeSwitch();
  const pending = $("pending");
  const modReminder = S.modLater && modOffered();
  pending.hidden = !modReminder;
  if (modReminder) {
    fill(pending, el("span", { class: "lamp warn" }), el("span", { text: tr("mod_reminder") }));
    pending.dataset.tip = tr("mod_reminder_tip");
    pending.onclick = () => showModModal();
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
    const [state, hosts, tiers, picker, preview, presets, integrations] = await Promise.all([
      call("state"), call("hosts.list"), call("tiers.get"), call("picker.get"), call("picker.preview"), call("hosts.presets"), call("integrations.list"),
    ]);
    S.state = state;
    S.hosts = hosts || [];
    S.tiers = tiers || {};
    S.picker = picker;
    S.preview = preview;
    S.presets = presets || [];
    S.integrations = integrations || [];
    S.offline = false;
  } catch {
    S.offline = true;
  }
  if (render) renderPage();
  else renderBar();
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


// ---------- Claude Code mod ----------
// The mod Claude Passerelle ships for Claude Code (crates/passerelle-core/src/claude_mod.rs).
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

// ---------- overview ----------
function fact(name, value) {
  return el("div", { class: "fact" },
    el("span", { class: "name", text: name }),
    typeof value === "string" ? el("span", { class: "val", text: value }) : value,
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
  // These sign in through their own CLI; the host adopts that session.
  antigravity: { short: "Google", start: "auth.antigravity.import", finish: null, label: "Google (Antigravity)" },
  gemini_cli: { short: "Google", start: "auth.gemini.import", finish: null, label: "Google (Gemini CLI)" },
};
function oauthKind(kind) { return OAUTH_KINDS[kind] || null; }
const CACHE_LABEL = { none: "off", automatic: "auto", explicit: "breakpoints", unknown: "?" };
const STATUS_LABEL = trMap("status_", ["verified", "untested", "blocked"]);
const CACHE_TIP = trMap("cache_tip_", ["none", "automatic", "explicit", "unknown"]);
const STATUS_TIP = trMap("status_tip_", ["verified", "untested", "blocked"]);
/** Puts a tooltip on an element, as Claude Bascule does on every compact control. */
function tipped(node, tip) { if (tip) node.dataset.tip = tip; return node; }

function editHostModal(h) {
  let name = h.label;
  let base = h.base_url || "";
  let key = "";
  const canKey = h.auth !== "oauth" && h.kind !== "ollama" && h.kind !== "antigravity" && h.kind !== "gemini_cli";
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
            if (r && !r.ok) {
              toast(r.code === "plan_no_api"
                ? tr(h.kind === "grok" ? "pv_plan_no_api_grok" : "pv_plan_no_api_why", { p: h.label })
                : tr("sync_failed_e", { e: r.error }), "bad");
            }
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
    if (r && !r.ok) {
      const row = (PV.list || []).find((p) => p.id === id);
      const label = row?.label || id;
      throw new Error(r.code === "plan_no_api"
        ? tr(row?.kind === "grok" ? "pv_plan_no_api_grok" : "pv_plan_no_api_why", { p: label })
        : (r.error || tr("sync_failed")));
    }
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
    const noApi = failed.filter((r) => r.code === "plan_no_api");
    await call("picker.apply");
    if (failed.length && noApi.length === failed.length) {
      const rows = noApi.map((r) => (PV.list || []).find((p) => p.id === r.host_id));
      const names = rows.map((p, i) => p?.label || noApi[i].host_id).join(", ");
      const allGrok = rows.every((p) => p?.kind === "grok");
      toast(allGrok ? tr("pv_plan_no_api_grok") : tr("pv_plan_no_api_sync", { p: names }));
    } else {
      toast(failed.length ? trn("n_syncs_failed", failed.length) : tr("sync_done_models", { models: trn("n_models", out.models) }));
    }
    await refresh();
    await loadModels();
  });
}
/** A provider row shows its change at once and stays busy until the daemon has it. */
function hostBusy(id, on) {
  if (on) PV.busy.add(id); else PV.busy.delete(id);
  if (page === "hosts") renderPage();
}
/** After a provider changed: its list first (what the person looks at), then /model and the models. */
async function afterHostChange() {
  if (typeof TS !== "undefined") { TS.cfg = null; TS.cands = {}; }
  if (typeof MS !== "undefined") MS.data = null;
  await loadProviders(true);
  await refresh();
  call("picker.apply").catch((e) => toast(String(e), "bad")).then(() => loadModels());
}
async function toggleHost(h) {
  // A host turned off leaves /model and the tier rows at once; turned on, it comes back.
  const on = !h.enabled;
  const row = PV.list?.find((p) => p.id === h.id);
  if (row) row.enabled = on;
  hostBusy(h.id, true);
  const done = await act(async () => {
    await call("hosts.update", { id: h.id, enabled: on });
    return true;
  }, on ? tr("host_on_done", { host: h.label }) : tr("host_off_done", { host: h.label }));
  if (!done && row) row.enabled = !on;
  try { await afterHostChange(); } finally { hostBusy(h.id, false); }
}
async function removeHost(h) {
  const m = modal({
    title: tr("remove_host_title"),
    body: el("div", { class: "p-modal-note", text: tr("remove_host_body", { h: h.label }) }),
    actions: [
      { label: tr("cancel") },
      { label: tr("delete"), primary: true, onClick: () => {
        // The dialog closes at once; the row stays, busy, until the daemon has removed it.
        hostBusy(h.id, true);
        (async () => {
          const done = await act(async () => { await call("hosts.remove", { id: h.id }); return true; }, tr("host_removed", { host: h.label }));
          if (done && PV.list) PV.list = PV.list.filter((p) => p.id !== h.id);
          try { await afterHostChange(); } finally { hostBusy(h.id, false); }
        })();
        return true;
      } },
    ],
  });
  m.box._modal = true;
}
/// Run a browser/device login for any OAuth host, then sync its catalog.
async function oauthHost(h) {
  const known = oauthKind(h.kind);
  // A way in may name its own method (adopt a CLI's session instead of the
  // browser login the kind defaults to). `method` is a control method, not
  // the host's auth mode; a CLI import needs no browser flow and no kind.
  const start = h.method || known?.start;
  if (!start) return;
  const imported = start.endsWith(".import");
  if (!known && !imported) return;
  const kind = known || { start, finish: null, label: h.label || "CLI" };
  await act(async () => {
    toast(tr(imported ? "oauth_import" : "oauth_browser", { p: kind.label }));
    const out = await call(start, { host_id: h.id });
    if (out && out.ok === false) {
      toast(out.code === "plan_no_api"
        ? tr(h.kind === "grok" ? "pv_plan_no_api_grok" : "pv_plan_no_api_why", { p: kind.label })
        : (out.error || tr("connect_failed")), "bad");
      await refresh();
      return;
    }
    // Two-step device flow: show the code, wait for the browser, then finish.
    // Only when the browser flow itself started; an imported CLI session is
    // complete as soon as it returns.
    if (kind.finish && !imported) {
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
      if (done.ok) toast(tr("connected_models", { p: kind.label, models: trn("n_models", done.models || 0) }));
      else if (done.code === "plan_no_api") toast(tr(kind.label && h.kind === "grok" ? "pv_plan_no_api_grok" : "pv_plan_no_api_why", { p: kind.label }), "bad");
      else toast(done.error || tr("connect_failed"), "bad");
    } else {
      toast(tr(out.mode === "api_key" ? "connected_models" : "connected_oauth_models", { p: kind.label, models: trn("n_models", out.models || 0) }));
    }
    await refresh();
    await loadModels();
  });
}



// ---------- tiers ----------
const TIER_HUES = { haiku: "#0ea5c6", sonnet: "#7c5cff", opus: "#e0559b", fable: "#c2410c" };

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
    const route = [r.host_id ? hostLabel(r.host_id) : null, r.class, r.routed_model && r.routed_model !== r.requested_model ? r.routed_model : null,
      r.effort ? tr("usage_effort", { e: r.effort }) : null, r.fallback_from ? tr("usage_fallback", { from: r.fallback_from }) : null].filter(Boolean).join(" · ");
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
    modelShare(sum.by_served || sum.by_model || {}),
    records.length ? el("div", { class: "panel" },
      el("div", { class: "us-share-h us-last-h" }, el("span", { class: "us-share-t", text: tr("usage_last") })),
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
/** Which models answered, as a share of the requests; below 1 % they are left out. */
function modelShare(counts) {
  const total = Object.values(counts).reduce((a, b) => a + b, 0);
  if (!total) return null;
  const rows = Object.entries(counts).map(([id, n]) => ({ id, n, share: n / total })).sort((a, b) => b.n - a.n);
  const shown = rows.filter((r) => r.share >= 0.01);
  const hidden = rows.length - shown.length;
  const top = shown[0]?.share || 1;
  const name = (id) => /^claude-[a-z]+-\d/.test(id) ? claudeName(id) : displayModel(id).replace(/^[\w.-]+\//, "");
  const pct = (x) => x >= 0.1 ? `${Math.round(x * 100)} %` : `${dec((x * 100).toFixed(1))} %`;
  return el("div", { class: "panel us-share" },
    el("div", { class: "us-share-h" },
      el("span", { class: "us-share-t", text: tr("usage_models") }),
      el("span", { class: "muted small", text: hidden ? tr("usage_models_hidden", { n: hidden }) : trn("n_requests", total) })),
    ...shown.map((r) => el("div", { class: "us-bar", "data-tip": r.id, "data-tip-sub": `${trn("n_requests", r.n)} · ${pct(r.share)}` },
      el("span", { class: "us-bar-name ellipsis", text: name(r.id) }),
      el("span", { class: "us-bar-track" }, el("span", { class: "us-bar-fill", style: `width:${Math.max(0.6, (r.share / top) * 100)}%` })),
      el("span", { class: "us-bar-val", text: pct(r.share) }))));
}
async function loadUsage() {
  S.usageLoading = true;
  try {
    const [summary, records] = await Promise.all([call("usage.summary", { limit: 10000 }), call("usage.records", { limit: 10 })]);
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
/** Claude Bascule: told at once when Claude Code's own quota is refused here. */
function basculeRow() {
  const b = S.state?.bascule || {};
  const last = b.last || {};
  const a = last.answer || null;
  let note = "";
  if (last.error) note = tr("bascule_err", { e: shortError(last.error) });
  else if (a?.switched) note = tr("bascule_switched", { from: a.from || "?", to: a.to || "?" });
  else if (a) note = tr("bascule_reason_" + (a.reason || "none"), { a: a.back?.account || "", t: a.back?.at_ms ? new Date(a.back.at_ms).toLocaleTimeString(locale(), { hour: "2-digit", minute: "2-digit" }) : "" });
  const when = last.reported_at ? new Date(last.reported_at).toLocaleString(locale(), { hour: "2-digit", minute: "2-digit", day: "numeric", month: "short" }) : "";
  return settingsRow(tr("s_bascule"), tr("s_bascule_help"), el("div", { class: "caps" },
    b.installed ? null : badge(tr("bascule_missing"), "caution"),
    toggle({ checked: !!b.enabled, onChange: (v) => act(async () => { await call("bascule.set", { enabled: v }); S.state = await call("state"); }) }),
  ), note ? { stack: false, extra: el("div", { class: "muted small", text: (when ? when + " · " : "") + note }) } : {});
}

function settingsRow(label, help, control, { stack = false, extra = null } = {}) {
  return el("div", { class: "row" + (stack ? " stack" : "") },
    el("div", { class: "rl", text: label }),
    help ? el("div", { class: "rh" }, help, extra) : extra,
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
      basculeRow(),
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
    about: () => {
      const up = S.state?.update || {};
      const status = up.available ? tr("update_avail", { v: up.latest }) : up.error ? tr("update_err", { e: up.error }) : up.checked_at ? tr("up_to_date") : "";
      const when = up.checked_at ? tr("checked_at", { t: new Date(up.checked_at).toLocaleTimeString(locale(), { hour: "2-digit", minute: "2-digit" }) }) : "";
      const checkBtn = el("button", { class: "btn", type: "button", onclick: async () => {
        checkBtn.disabled = true;
        try { const r = await call("update.check"); if (S.state) S.state.update = r; renderUpdatePill(); } catch (e) { toast(String(e), "bad"); }
        paint();
      } }, icon("refresh"), tr("check_now"));
      const checking = st.config?.app?.check_updates !== false;
      return [
        el("div", { class: "about" },
          el("div", { class: "mark big", "aria-hidden": "true" }, el("span", { class: "glyph" })),
          el("div", {},
            el("div", { class: "about-name", text: "Claude Passerelle" }),
            el("div", { class: "muted", text: tr("version_v", { v: up.current || st.version || "?" }) }),
            el("div", { class: "about-st" + (up.available ? " hot" : up.error ? " bad" : ""), text: [status, when].filter(Boolean).join(" · ") }),
          ),
          el("div", { class: "about-act" }, up.available
            ? el("button", { class: "btn ink", type: "button", onclick: () => { m.close(); openUpdate(); } }, icon("download"), tr("update_go"))
            : checkBtn),
        ),
        settingsRow(tr("s_check_updates"), tr("h_check_updates"), toggle({ checked: checking, onChange: (v) => act(async () => {
          const cfg = await call("settings.get");
          cfg.app = { ...(cfg.app || {}), check_updates: v };
          await call("settings.set", { settings: cfg });
          S.state = await call("state");
        }) })),
        el("p", { class: "muted small" },
          el("a", { href: "#", onclick: (e) => { e.preventDefault(); invoke("open_url", { url: "https://github.com/moukrea/ClaudePasserelle" }).catch((er) => toast(String(er), "bad")); } }, tr("source")),
          " · ", tr("about_note")),
      ];
    },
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
    ({ hosts: renderProviders, tiers: renderTierScreen, models: renderModelScreen, usage: renderUsage }[page] || renderProviders)();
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
  if (!PAGES.some(([p]) => p === page)) page = "hosts";
  paintStatic();
  await refresh({ render: false });
  await loadModels();
  renderPage();
  maybePromptMod();
  maybeCheckUpdate(600000);
  setInterval(async () => {
    const was = S.offline;
    try {
      S.state = await call("state");
      S.offline = false;
    } catch {
      S.offline = true;
    }
    if (S.offline !== was) renderPage();
    else { renderBar(); screenTick(); }
  }, 3500);
}
boot();
