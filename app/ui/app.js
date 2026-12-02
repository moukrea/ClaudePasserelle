// Passerelle. A thin client over the daemon's control socket.
// The shell and components follow the reference visual language:
// IBM Plex, flat surfaces, pill tabs, a custom title bar and no outlines.
"use strict";

const T = window.__TAURI__;
const invoke = (cmd, args) => T.core.invoke(cmd, args);
const call = (method, params = {}) => invoke("call", { method, params });
const win = () => T.window.getCurrentWindow();
const $ = (id) => document.getElementById(id);

const PAGES = [
  ["overview", "Aperçu"],
  ["hosts", "Hôtes"],
  ["models", "Modèles"],
  ["tiers", "Tiers"],
  ["usage", "Usage"],
];
const TIERS = [
  { key: "haiku", label: "Haiku", native: "Claude Haiku 5.5 · 200K" },
  { key: "sonnet", label: "Sonnet", native: "Claude Sonnet 5.5 · 1M" },
  { key: "opus", label: "Opus", native: "Claude Opus 5.5 · 1M" },
  { key: "fable", label: "Fable", native: "Claude Fable 5.2 · 1M" },
];
const CLASSES = [
  ["subagent", "Sous-agents"],
  ["workflow", "Workflows"],
  ["compaction", "Compaction"],
  ["auxiliary", "Auxiliaire"],
];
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

const store = {
  get: (k, d) => { try { return localStorage.getItem("passerelle." + k) ?? d; } catch { return d; } },
  set: (k, v) => { try { localStorage.setItem("passerelle." + k, v); } catch {} },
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
const ACCENT_NAMES = { violet: "Violet", blue: "Bleu", teal: "Sarcelle", emerald: "Émeraude", amber: "Ambre", coral: "Corail", rose: "Rose", graphite: "Graphite" };
const ACCENTS = {
  coral: ["#e0532d", "#ff8a65"], amber: ["#c27a0a", "#f2b44f"], rose: ["#d83c79", "#ff7fae"],
  violet: ["#7055f0", "#a594ff"], blue: ["#3f63f0", "#86a0ff"], teal: ["#0d8c9c", "#43c8d6"],
  emerald: ["#11905e", "#4fcf93"], graphite: ["#1d1d1f", "#ededeb"],
};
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
function fmtNum(n) { return Number(n || 0).toLocaleString("fr-FR"); }
function fmtCompact(n) {
  const v = Number(n || 0);
  if (v >= 1_000_000) return (v / 1_000_000).toFixed(v >= 10_000_000 ? 0 : 1).replace(".", ",") + "M";
  if (v >= 100_000) return Math.round(v / 1000) + "K";
  if (v >= 1000) return (v / 1000).toFixed(1).replace(".", ",") + "K";
  return fmtNum(v);
}
function fmtCost(n) {
  if (n == null) return "—";
  return Number(n).toLocaleString("fr-FR", { minimumFractionDigits: 2, maximumFractionDigits: 4 }) + " $";
}
function fmtCtx(n) {
  if (!n) return "—";
  if (n >= 1_000_000) return (n / 1_000_000).toFixed(n % 1_000_000 ? 1 : 0) + "M";
  return Math.round(n / 1000) + "K";
}
function fmtWhen(v) {
  if (!v) return "jamais";
  const d = new Date(v);
  if (Number.isNaN(d.getTime())) return v;
  return d.toLocaleString("fr-FR", { day: "2-digit", month: "short", hour: "2-digit", minute: "2-digit" });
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
  if (key === "*") return "Tous les modèles (défaut)";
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
  const x = el("button", { class: "icon-btn", type: "button", "aria-label": "Fermer" }, icon("x"));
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
  const close = btn("c", "close", "Fermer", () => win().close());
  const min = btn("n", "min", "Réduire", () => win().minimize());
  const max = btn("x", "max", "Agrandir", () => win().toggleMaximize());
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
$("settings-btn").dataset.tip = "Réglages";
$("settings-btn").addEventListener("click", () => openSettings());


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
  fill(link, lamp, el("span", { class: "lt", text: ok ? "proxy" : "proxy arrêté" }));
  link.dataset.tip = ok ? "Le proxy répond." : "Le service Passerelle est arrêté.";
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
    fill(pending, el("span", { class: "lamp warn" }), el("span", { text: "Mod Claude Code à installer" }));
    pending.dataset.tip = "Aide les modèles tiers dans Claude Code.";
    pending.onclick = () => showModModal();
  }
  if (n) {
    fill(pending, el("span", { class: "lamp warn" }), el("span", { text: n === 1 ? "1 profil à choisir" : `${n} profils à choisir` }));
    pending.dataset.tip = "Claude Code utilise un modèle principal sans profil interne.";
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
  return d.toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" });
}
function copyText(text) {
  const done = () => toast("Copié");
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
    { value: "__follow_main", label: "Suivre le modèle principal" },
    { value: "", label: "Anthropic natif" },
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
    title: "Aider les modèles tiers dans Claude Code",
    body: el("div", { class: "p-modal-form" },
      el("div", { class: "p-modal-note", text: "Passerelle peut installer son mod dans Claude Code. Il donne aux modèles non-Claude les consignes et les réflexes du harnais que Claude a appris à l'entraînement : le prompt système complet, un manuel de terrain et des corrections au moment des erreurs." }),
      el("div", { class: "p-modal-note", text: "Il ne change rien quand tu utilises un modèle Claude. Tu peux le retirer à tout moment depuis Réglages." }),
    ),
    actions: [
      { label: "Ne plus demander", onClick: async () => { await act(async () => { await call("mod.prompt", { enabled: false }); await refresh(); }); } },
      { label: "Plus tard", onClick: () => { S.modLater = true; renderBar(); } },
      { label: "Installer", primary: true, onClick: async () => { await installMod(); } },
    ],
    onClose: () => { S.modLater = true; renderBar(); },
  });
}
async function installMod() {
  await act(async () => {
    await call("mod.install", {});
    S.modLater = false;
    toast("Mod installé : actif dans les nouvelles sessions Claude Code, ou après /reload-plugins");
    await refresh();
  });
}
async function uninstallMod() {
  await act(async () => {
    await call("mod.uninstall", {});
    toast("Mod retiré de Claude Code");
    await refresh();
  });
}
function modBadge(m) {
  if (!m) return badge("inconnu");
  return {
    installed: badge(`Installé · ${m.version || m.bundled_version}`, "go"),
    disabled: badge("Désactivé dans Claude Code", "warn"),
    stale: badge("À réparer", "caution"),
    absent: badge("Non installé"),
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
    title: "Modèles internes",
    body: el("div", { class: "p-modal-form" },
      el("div", { class: "p-modal-note", text: follow
        ? `Claude Code utilise ${profileLabel(mainModel)}. Par défaut, les requêtes internes suivent ce même modèle ; tu peux remplacer chaque tier si besoin.`
        : `Claude Code utilise ${profileLabel(mainModel)}. Choisis les remplacements internes pour ce modèle principal ; « Anthropic natif » est le défaut.` }),
      el("div", { class: "p-modal-note", text: "Ces choix ne s'appliquent qu'aux requêtes internes (titres, sous-agents, workflows, compaction, auxiliaire). Le modèle choisi dans /model n'est jamais remplacé." }),
      ...rows,
    ),
    actions: [
      { label: "Tout natif", onClick: async () => { await saveProfile(mainModel, Object.fromEntries(TIERS.map((t) => [t.key, nativeRule()]))); return false; } },
      { label: "Enregistrer", primary: true, onClick: async () => {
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
    toast(`Profil interne enregistré pour ${profileLabel(mainModel)}`);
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
    let value = badge("Anthropic natif");
    if (followDefault) value = badge("Suit le principal");
    else if (profileMissing) value = badge("À configurer", "caution");
    else if (r.enabled && r.mode === "model") value = badge(modelByKey(r.target)?.label || r.target || "modèle manquant", "acc");
    else if (r.enabled && r.mode === "follow_main") value = badge("Suit le principal");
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
    headBtn("activity", "Lancer le diagnostic", () => runDoctor()),
    headBtn("refresh", "Réparer l'intégration Claude Code", () => repairIntegration()),
    headBtn("spark", "Voir les lignes de /model", () => { S.catalogView = "picker"; go("models"); }),
  ];
  const pendingCallout = pending.length ? el("div", { class: "hint" },
    icon("alert"),
    el("span", { text: `Modèle principal sans profil : ${pending.map(profileLabel).join(", ")}. Le profil par défaut s'applique ; tu peux le personnaliser.` }),
    el("button", { class: "btn", type: "button", onclick: () => showProfileModal(pending[0]) }, "Configurer"),
  ) : null;
  const freeHosts = S.hosts.filter((h) => h.enabled && h.free_models > 0).map((h) => `${h.free_models} ${h.label}`).join(" · ");
  const freeCallout = freeCount ? el("div", { class: "about" },
    el("div", { class: "web-ico on" }, icon("gift")),
    el("div", {},
      el("div", { class: "about-name", text: `${freeCount} modèles gratuits disponibles` }),
      el("div", { class: "muted small", text: `${freeHosts} · proposés par défaut dans /model` }),
    ),
    el("div", { class: "about-act" },
      el("button", { class: "btn", type: "button", onclick: () => { S.catalogView = "catalogue"; go("models"); } }, "Voir les modèles"),
    ),
  ) : null;
  fill($("page-in"),
    pageHead("Aperçu", "OAuth Claude natif ; Passerelle ajoute les autres fournisseurs.", actions),
    pendingCallout,
    el("div", { class: "cards" },
      overviewCard({
        iconName: "server", hue: "#7c5cff", title: "Proxy local",
        badges: [badge(proxy.running ? "En ligne" : "Arrêté", proxy.running ? "go dot" : "warn"), badge("passthrough OAuth")],
        body: el("div", { class: "facts" },
          fact("Adresse", el("span", { class: "val code ellipsis", text: proxy.base_url || "—", "data-tip": proxy.base_url || "" })),
          fact("Hôtes connectés", String(S.hosts.filter((h) => h.enabled).length)),
          fact("Modèles au catalogue", String(st.catalog_models || 0)),
          fact("Alias projetés", String(st.aliases || 0)),
        ),
        foot: el("span", { class: "muted small", text: "Depuis " + fmtClock(st.started_at) }),
      }),
      overviewCard({
        iconName: "route", hue: "#0ea5c6", title: "Claude Code",
        badges: [badge(int.conflicts?.length ? "À corriger" : int.picker_rows ? "Prête" : "À installer", int.conflicts?.length ? "warn" : int.picker_rows ? "go dot" : "caution")],
        body: el("div", { class: "facts" },
          fact("Base URL", el("span", { class: "val code ellipsis", text: int.base_url || proxy.base_url || "—" })),
          fact("Lignes /model", String(int.picker_rows || 0)),
          fact("Profils internes", String(Object.keys(S.profiles || {}).length)),
          fact("Conflits", String(int.conflicts?.length || 0)),
        ),
        foot: el("div", { class: "p-actions" },
          el("button", { class: "btn flat", type: "button", onclick: () => repairIntegration() }, icon("refresh"), "Réparer"),
          el("button", { class: "btn flat", type: "button", onclick: () => openSettings("integration") }, icon("gear"), "Réglages"),
        ),
      }),
      overviewCard({
        iconName: "spark", hue: "#e0559b", title: "Profil interne",
        badges: [badge(`${Object.keys(S.profiles || {}).length} profil${Object.keys(S.profiles || {}).length > 1 ? "s" : ""}`), badge(profileMissing ? (followDefault ? "Suit le principal" : "À configurer") : `${replaced}/4 remplacés`, profileMissing ? (followDefault ? "" : "caution") : "")],
        body: el("div", { class: "facts" },
          fact("Modèle principal", el("span", { class: "val ellipsis", text: main ? displayModel(main) : "—", "data-tip": main || "" })),
          fact("Tiers remplacés", `${replaced} / 4`),
          fact("Demande de profil", st.profile_prompt === false ? "Désactivée" : "Activée"),
          fact("Version", st.version || "—"),
        ),
        foot: el("button", { class: "btn flat", type: "button", onclick: () => { selectedProfile = activeMainProfile(); go("tiers"); } }, icon("route"), "Configurer les tiers"),
      }),
    ),
    freeCallout,
    el("h2", { class: "sec", text: "Tiers du modèle principal" }),
    el("div", { class: "panel" },
      el("div", { class: "prow tiers h" },
        el("span", { text: "Tier" }),
        el("span", { text: "Clé" }),
        el("span", { text: "Modèle interne" }),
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
const STATUS_LABEL = { verified: "vérifié", untested: "non testé", blocked: "bloqué" };
const CACHE_TIP = { none: "Ce fournisseur ne met pas les prompts en cache.", automatic: "Le fournisseur met les prompts en cache tout seul.", explicit: "Passerelle pose les points de cache que ce fournisseur demande.", unknown: "Mise en cache non vérifiée pour ce fournisseur." };
const STATUS_TIP = { verified: "Appels d'outils vérifiés avec Claude Code.", untested: "Pas encore vérifié avec Claude Code.", blocked: "Ce fournisseur refuse les requêtes de Claude Code." };
/** Puts a tooltip on an element, as Claude Bascule does on every compact control. */
function tipped(node, tip) { if (tip) node.dataset.tip = tip; return node; }

function renderHosts() {
  const actions = [
    headBtn("plus", "Ajouter un hôte", () => addHostModal()),
    headBtn("key", "Connexion OAuth", () => addOAuthHostModal()),
    headBtn("refresh", "Synchroniser tous les hôtes", () => syncAllHosts()),
  ];
  const cards = S.hosts.map(hostCard);
  fill($("page-in"),
    pageHead("Hôtes", "Fournisseurs connectés ; le trafic Anthropic reste natif.", actions),
    cards.length ? el("div", { class: "cards" }, ...cards) :
      el("div", { class: "empty" },
        el("div", { class: "empty-ico" }, icon("server")),
        el("h2", { text: "Aucun hôte" }),
        el("p", { text: "Ajoute OpenRouter pour récupérer les modèles gratuits." }),
        el("button", { class: "btn ink", type: "button", onclick: () => addHostModal() }, icon("plus"), "Ajouter un hôte"),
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
  const menuBtn = el("button", { class: "icon-btn", type: "button", "aria-label": "Options" }, icon("more"));
  menuBtn.onclick = (e) => {
    e.stopPropagation();
    menu(menuBtn, [
      { label: "Modifier", icon: "gear", onClick: () => editHostModal(h) },
      { label: h.enabled ? "Désactiver" : "Activer", onClick: () => toggleHost(h) },
      { label: "Synchroniser", icon: "refresh", onClick: () => syncHost(h.id) },
      "sep",
      { label: "Supprimer", icon: "trash", danger: true, onClick: () => removeHost(h) },
    ]);
  };
  const auth = h.auth === "vault" ? (h.has_key ? "clé OK" : h.kind === "open_code" ? "sans clé" : "clé manquante") : h.auth === "oauth" ? "OAuth" : "sans clé";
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
          badge(active ? "En service" : "Désactivé", active ? "go dot" : ""),
          badge(auth, h.auth === "vault" && !h.has_key && h.kind !== "open_code" ? "caution" : ""),
          cacheLabel ? tipped(badge("cache " + cacheLabel), CACHE_TIP[integration.cache] || "") : null,
          statusBadge ? tipped(badge(statusBadge, integration.status === "verified" ? "go" : integration.status === "blocked" ? "warn" : ""), STATUS_TIP[integration.status] || "") : null,
        ),
      ),
      el("div", { class: "c-top" }, menuBtn),
    ),
    el("div", { class: "c-body" },
      hostMeter("Modèles projetés", projected, h.models || 0, "non synchronisé"),
      hostMeter("Modèles gratuits", h.free_models || 0, h.models || 0, "aucun modèle"),
      el("div", { class: "fact" },
        el("span", { class: "name", text: "Adresse" }),
        el("span", { class: "mono ellipsis", text: h.base_url || meta.label, "data-tip": h.base_url || meta.label }),
      ),
    ),
    el("div", { class: "c-foot" },
      el("span", { class: "muted", text: "sync " + fmtWhen(h.last_sync) }),
      el("div", { class: "p-actions" },
        oauthKind(h.kind) ? el("button", { class: "btn flat sm", type: "button", onclick: () => oauthHost(h) }, icon("key"), oauthKind(h.kind).short) : null,
        el("button", { class: "btn flat sm", type: "button", onclick: () => syncHost(h.id) }, icon("refresh"), "Synchroniser"),
      ),
    ),
  );
}
function addHostModal() {
  let kind = "openrouter", name = "", base = "", key = "", preset = "";
  const body = el("div", { class: "p-modal-form" },
    field("Fournisseur", select({
      value: preset,
      options: [{ value: "", label: "— choisir un type —" }].concat((S.presets || []).map((p) => ({ value: p.key, label: p.label }))),
      onChange: (v) => {
        preset = v;
        const found = (S.presets || []).find((p) => p.key === v);
        if (found) { kind = found.kind; name = found.label; base = found.base_url || ""; }
        renderPage();
      },
    })),
    field("Type", select({ value: kind, options: KINDS.map(([v, l]) => ({ value: v, label: l })), onChange: (v) => { kind = v; } })),
    field("Nom", el("input", { class: "p-input", type: "text", placeholder: "OpenRouter perso", oninput: (e) => { name = e.target.value; } })),
    field("Base URL (optionnel)", el("input", { class: "p-input", type: "text", placeholder: "https://openrouter.ai/api/v1", oninput: (e) => { base = e.target.value; } })),
    field("API key", el("input", { class: "p-input", type: "password", placeholder: "sk-…", oninput: (e) => { key = e.target.value; } })),
    el("div", { class: "p-modal-note", text: "OpenRouter : les modèles gratuits sont récupérés automatiquement. Une clé = un hôte ; tu peux en ajouter plusieurs." }),
  );
  modal({
    title: "Ajouter un hôte",
    body,
    actions: [
      { label: "Annuler" },
      { label: "Ajouter et synchroniser", primary: true, icon: "plus", onClick: async () => {
        if (!name.trim()) name = KINDS.find(([v]) => v === kind)?.[1] || "Hôte";
        const out = await act(() => call("hosts.add", { kind, label: name.trim(), base_url: base.trim() || undefined, api_key: key.trim() || undefined, preset: preset || undefined }));
        if (!out) return false;
        if (out.sync && !out.sync.ok) toast(`Hôte ajouté, sync échouée : ${out.sync.error}`, "bad");
        else {
          const applied = await act(() => call("picker.apply"));
          toast(`Hôte ajouté (${out.sync?.count || 0} modèles) · ${applied?.rows || 0} lignes /model`);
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
    field("Nom", el("input", { class: "p-input", type: "text", value: name, oninput: (e) => { name = e.target.value; } })),
    field("Base URL", el("input", { class: "p-input", type: "text", value: base, placeholder: "Défaut du fournisseur", oninput: (e) => { base = e.target.value; } })),
    canKey ? field(h.has_key ? "Nouvelle clé API (optionnel)" : "Clé API", el("input", { class: "p-input", type: "password", placeholder: h.has_key ? "Laisser vide pour conserver" : "sk-…", oninput: (e) => { key = e.target.value; } })) : null,
    el("div", { class: "p-modal-note", text: canKey
      ? "Les modèles et le profil interne sont conservés. Une clé vide laisse la clé actuelle en place."
      : `Ce compte est connecté par OAuth ; le jeton est renouvelé automatiquement depuis ${oauthKind(h.kind)?.label || "le fournisseur"}.` }),
  );
  modal({
    title: "Modifier l'hôte",
    body,
    actions: [
      { label: "Annuler" },
      { label: "Enregistrer", primary: true, onClick: async () => {
        const params = { id: h.id, label: name.trim() || h.label, base_url: base.trim() };
        if (canKey && key.trim()) params.api_key = key.trim();
        const updated = await act(() => call("hosts.update", params));
        if (!updated) return false;
        if (h.enabled) {
          await act(async () => {
            const out = await call("catalog.sync", { id: h.id });
            const r = (out.results || [])[0];
            if (r && !r.ok) toast(`Sync échouée : ${r.error}`, "bad");
            await call("picker.apply");
          });
        } else {
          await act(() => call("picker.apply"));
        }
        await refresh();
        await loadModels();
        toast("Hôte mis à jour");
        return true;
      } },
    ],
  });
}
async function syncHost(id) {
  await act(async () => {
    const out = await call("catalog.sync", { id });
    const r = (out.results || [])[0];
    if (r && !r.ok) throw new Error(r.error || "sync échouée");
    const applied = await call("picker.apply");
    toast(`Sync terminée · ${applied.rows} lignes /model`);
    await refresh();
    await loadModels();
  });
}
async function syncAllHosts() {
  await act(async () => {
    const out = await call("catalog.sync", {});
    const failed = (out.results || []).filter((r) => !r.ok);
    await call("picker.apply");
    toast(failed.length ? `${failed.length} sync(s) en échec` : `Sync terminée · ${out.models} modèles`);
    await refresh();
    await loadModels();
  });
}
async function toggleHost(h) {
  await act(async () => { await call("hosts.update", { id: h.id, enabled: !h.enabled }); await refresh(); await loadModels(); });
}
async function removeHost(h) {
  const m = modal({
    title: "Supprimer cet hôte ?",
    body: el("div", { class: "p-modal-note", text: `${h.label} et sa clé seront retirés. Les autres hôtes sont conservés.` }),
    actions: [
      { label: "Annuler" },
      { label: "Supprimer", primary: true, onClick: async () => { await act(async () => { await call("hosts.remove", { id: h.id }); await call("picker.apply"); await refresh(); await loadModels(); }); return true; } },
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
      toast(`${kind.label} utilise le login de son CLI : lance-le puis resynchronise.`);
      await call("catalog.sync", { id: h.id });
      await refresh();
    });
  }
  await act(async () => {
    toast(`Continue dans le navigateur pour connecter ${kind.label}…`);
    const out = await call(kind.start, { host_id: h.id });
    // Two-step device flow: show the code, wait for the browser, then finish.
    if (kind.finish) {
      const url = out.verification_url || "";
      const code = out.user_code || "";
      if (url || code) {
        const confirmed = await new Promise((resolve) => {
          modal({
            title: `Connexion ${kind.label}`,
            body: el("div", { class: "p-modal-form" },
              el("div", { class: "p-modal-note", text: "Ouvre cette page, valide le code, puis reviens cliquer sur Terminer." }),
              url ? el("div", { class: "p-modal-note mono", text: url }) : null,
              code ? el("div", { class: "p-modal-note mono", text: `Code : ${code}` }) : null,
            ),
            actions: [
              { label: "Annuler", onClick: () => { resolve(false); return true; } },
              { label: "Terminer", primary: true, onClick: () => { resolve(true); return true; } },
            ],
            onClose: () => resolve(false),
          });
        });
        if (!confirmed) return;
      }
      const done = await call(kind.finish, { host_id: h.id, start: out.start });
      toast(done.ok ? `${kind.label} connecté · ${done.models || 0} modèles` : (done.error || "connexion échouée"));
    } else {
      toast(out.mode === "api_key" ? `${kind.label} connecté · ${out.models || 0} modèles` : `${kind.label} connecté via OAuth · ${out.models || 0} modèles`);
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
    title: "Connexion OAuth",
    body: el("div", { class: "p-modal-form" },
      el("div", { class: "p-modal-note", text: "Choisis le fournisseur. Un hôte est créé puis le login s'ouvre." }),
      select({ value: chosen, options: kinds, onChange: (v) => { chosen = v; } }),
    ),
    actions: [
      { label: "Annuler" },
      { label: "Continuer", primary: true, onClick: async () => {
        const created = await call("hosts.add", { kind: chosen, label: OAUTH_KINDS[chosen].label });
        const id = created.host?.id;
        if (!id) throw new Error("hôte non créé");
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
    headBtn("plus", "Ajouter un hôte", () => addHostModal()),
    headBtn("refresh", "Recharger le catalogue", () => { S.modelsLoaded = false; loadModels().then(renderPage); }),
  ];
  const view = segmented({
    value: S.catalogView,
    options: [{ value: "catalogue", label: "Catalogue" }, { value: "picker", label: "Picker /model" }],
    onChange: (v) => { S.catalogView = v; renderPage(); },
  });
  fill($("page-in"),
    pageHead("Modèles", "Le catalogue complet, projeté dans /model quand il est compatible.", actions),
  );
  if (S.catalogView === "picker") return renderPicker(view);
  const included = includedKeys();
  const hostFilter = select({
    value: filters.host,
    options: [{ value: "", label: "Tous les hôtes" }, ...S.hosts.map((h) => ({ value: h.id, label: h.label }))],
    onChange: (v) => { filters.host = v; loadModels().then(renderPage); },
  });
  hostFilter.classList.add("compact");
  const toolbar = el("div", { class: "toolbar" },
    view,
    hostFilter,
    el("div", { class: "search" }, icon("search"), el("input", {
      type: "text", placeholder: "Rechercher un modèle…", value: filters.query,
      oninput: (e) => { filters.query = e.target.value; },
      onkeydown: (e) => { if (e.key === "Enter") { loadModels().then(renderPage); } },
    })),
    toggle({ checked: filters.free, label: "Gratuits", onChange: (v) => { filters.free = v; loadModels().then(renderPage); } }),
    toggle({ checked: filters.tools, label: "Tools", onChange: (v) => { filters.tools = v; loadModels().then(renderPage); } }),
    toggle({ checked: filters.latest, label: "Derniers checkpoints", onChange: (v) => { filters.latest = v; loadModels().then(renderPage); } }),
    el("span", { class: "muted", text: `${S.models.length} modèles` }),
  );
  const rows = S.models.map((m) => {
    const inside = included.has(m.key);
    const caps = [];
    if (m.tools) caps.push("tools");
    if (m.reasoning) caps.push("reasoning");
    if (m.vision) caps.push("vision");
    if (m.free) caps.push("free");
    const more = el("button", { class: "icon-btn sm", type: "button", "aria-label": "Options" }, icon("more"));
    more.onclick = (e) => {
      e.stopPropagation();
      menu(more, [
        { label: "Tester (tool call)", icon: "play", onClick: () => probeModel(m.key) },
        { label: "Utiliser pour Haiku", icon: "route", onClick: () => useForTier(m.key, "haiku") },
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
        tipped(toggle({ checked: inside, label: "", onChange: (v) => setPickerOverride(m.key, v) }), inside ? "Dans /model : décocher pour retirer" : "Ajouter à /model"),
        more,
      ),
    );
  });
  $("page-in").append(toolbar);
  $("page-in").append(S.models.length ? el("div", { class: "panel" },
    el("div", { class: "prow model h" },
      el("span", { text: "Modèle" }),
      el("span", { text: "Hôte" }),
      el("span", { text: "Contexte" }),
      el("span", { text: "Capacités" }),
      el("span", { class: "right", text: "Dans /model" }),
    ),
    ...rows,
  ) : el("div", { class: "calm" },
    el("span", { class: "ic" }, icon("box")),
    el("span", { text: S.hosts.length ? "Aucun modèle : lance une synchronisation depuis Hôtes." : "Aucun modèle : ajoute d'abord un hôte." }),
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
    toast("Politique /model enregistrée");
  });
  const apply = () => act(async () => {
    await persist();
    const out = await call("picker.apply");
    toast(`Appliqué : ${out.rows} lignes dans /model`);
    await refresh();
  });
  const providerRows = hosts.map((h) => el("div", { class: "set-line" },
    el("span", { style: "min-width:0" },
      el("b", { text: h.label }),
      el("span", { class: "muted small", text: ` · ${h.models || 0} modèles · ${h.free_models || 0} gratuits` }),
    ),
    select({
      value: effectiveMode(h),
      options: [
        { value: "all", label: "Tout" },
        { value: "free", label: "Gratuits" },
        { value: "select", label: "Sélection" },
      ],
      onChange: (v) => { providerModes[h.id] = v; },
    }),
  ));
  const policy = el("article", { class: "card form-card active" },
    el("div", { class: "c-head" },
      el("div", { class: "avatar", style: "--hue:#7055f0" }, icon("route")),
      el("div", { class: "c-id" },
        el("div", { class: "c-name", text: "Projection /model" }),
        el("div", { class: "c-state" }, badge("Par hôte", "acc"), badge(`${preview.rows?.length || 0} lignes`)),
      ),
    ),
    el("div", { class: "c-body" },
      el("div", { class: "p-label", text: "Par fournisseur" }),
      ...(providerRows.length ? providerRows : [el("div", { class: "muted small", text: "Aucun hôte actif." })]),
      el("div", { class: "fields-2" },
        field("Lignes maximum", el("input", { type: "number", value: maxRows, min: 1, max: 100, oninput: (e) => { maxRows = e.target.value; } })),
        field("Contexte minimum", el("input", { type: "number", value: minContext, min: 100000, step: 1000, oninput: (e) => { minContext = e.target.value; } })),
      ),
      el("div", { class: "set-line" }, el("span", { text: "Tools requis" }), toggle({ checked: requireTools, onChange: (v) => { requireTools = v; } })),
      el("div", { class: "set-line" }, el("span", { text: "Auto-ajouter les nouveaux free" }), toggle({ checked: autoNew, onChange: (v) => { autoNew = v; } })),
      el("div", { class: "set-line" }, el("span", { text: "Dernier checkpoint par famille" }), toggle({ checked: latestOnly, onChange: (v) => { latestOnly = v; } })),
      el("div", { class: "muted small", text: "« Tout » expose aussi les payants de l'hôte ; « Gratuits » ne garde que les free ; « Sélection » n'expose que les modèles ajoutés depuis le Catalogue." }),
    ),
    el("div", { class: "c-foot" },
      el("span", { class: "muted small", text: "La politique est relue à chaque application." }),
      el("div", { class: "p-actions" },
        el("button", { class: "btn flat", type: "button", onclick: () => repairIntegration() }, icon("refresh"), "Réparer"),
        el("button", { class: "btn", type: "button", onclick: save }, "Enregistrer"),
        el("button", { class: "btn ink", type: "button", onclick: apply }, "Appliquer à Claude Code"),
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
  $("page-in").append(el("div", { class: "toolbar" }, view, el("span", { class: "muted", text: `${preview.rows?.length || 0} lignes projetées` })));
  $("page-in").append(policy);
  $("page-in").append(rows.length ? el("div", { class: "panel" },
    el("div", { class: "prow picker h" },
      el("span", { text: "Modèle" }),
      el("span", { text: "Description" }),
      el("span", { text: "behavesAs" }),
    ),
    ...rows,
  ) : el("div", { class: "calm" },
    el("span", { class: "ic" }, icon("route")),
    el("span", { text: "Aucune ligne projetée : vérifie la politique des hôtes." }),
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
    toast(include ? `Modèle ajouté à /model · ${applied.rows} lignes` : `Modèle retiré de /model · ${applied.rows} lignes`);
  });
}
async function probeModel(key) {
  await act(async () => {
    toast("Test du modèle (petit tool call)…");
    const r = await call("catalog.probe", { key });
    if (r.ok && r.tool) toast(`OK · ${r.latency_ms} ms · tool « ${r.tool} »`);
    else if (r.ok) toast(`OK · ${r.latency_ms} ms · aucun tool call`);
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
    options: profileKeys().map((k) => ({ value: k, label: profileLabel(k), help: S.pending.includes(k) && !S.profiles[k] ? (defaultFollowMain(k) ? "suit le principal" : "à configurer") : undefined })),
    onChange: (v) => { selectedProfile = v; renderPage(); },
  });
  const promptToggle = toggle({ checked: promptProfiles, onChange: async (v) => {
    await act(async () => { await call("profiles.prompt", { enabled: v }); await refresh(); });
  } });
  const cards = TIERS.map(tierCard);
  const pendingProfiles = S.pending.filter((p) => !S.dismissedProfiles.has(p));
  fill($("page-in"),
    pageHead("Tiers internes", "Remplacements internes uniquement ; /model choisit le modèle principal.", [
      headBtn("refresh", "Réinitialiser les tiers", () => resetTiers()),
    ]),
    pendingProfiles.length ? el("div", { class: "hint" },
      icon("alert"),
      el("span", { text: `Profils internes à personnaliser : ${pendingProfiles.map(profileLabel).join(", ")}.` }),
      el("button", { class: "btn", type: "button", onclick: () => showProfileModal(pendingProfiles[0]) }, "Configurer"),
    ) : null,
    el("article", { class: "card form-card active" },
      el("div", { class: "c-head" },
        el("div", { class: "avatar", style: "--hue:#7c5cff" }, icon("route")),
        el("div", { class: "c-id" },
          el("div", { class: "c-name", text: "Profil interne" }),
          el("div", { class: "c-state" }, badge(selectedProfile === "*" ? "Tous les modèles" : profileLabel(selectedProfile), selectedProfile === "*" ? "" : "acc"), badge(`${TIERS.filter((t) => { const r = tierRule(t.key); return r.enabled && r.mode !== "native"; }).length} tiers remplacés`)),
        ),
      ),
      el("div", { class: "c-body" },
        el("div", { class: "row" },
          el("div", { class: "rl", text: "Profil" }),
          el("div", { class: "rh", text: "Le modèle principal dont les requêtes internes sont remplacées." }),
          el("div", { class: "rc" }, profileSelect),
        ),
        el("div", { class: "row" },
          el("div", { class: "rl", text: "Demander à chaque nouveau modèle principal" }),
          el("div", { class: "rh", text: "Ouvre la fenêtre de choix quand un modèle principal sans profil apparaît." }),
          el("div", { class: "rc" }, promptToggle),
        ),
        el("div", { class: "muted small", text: selectedProfile === "*"
          ? "Profil par défaut des modèles Anthropic (ou sans suivi), utilisé quand la demande de profil est désactivée."
          : defaultFollowMain(selectedProfile)
            ? `Par défaut, les requêtes internes de ${profileLabel(selectedProfile)} suivent ce modèle. Tu peux remplacer chaque tier.`
            : `Profil de ${profileLabel(selectedProfile)}. Il remplace les modèles internes de ce modèle principal.` }),
      ),
      el("div", { class: "c-foot" },
        el("span", { class: "muted small", text: "Le modèle choisi dans /model n'est jamais remplacé." }),
        el("div", { class: "p-actions" },
          S.state?.last_main_model?.startsWith("passerelle/") && S.state.last_main_model !== selectedProfile ? el("button", { class: "btn flat", type: "button", onclick: () => { selectedProfile = S.state.last_main_model; renderPage(); } }, "Profil du modèle actuel") : null,
          selectedProfile !== "*" && S.profiles[selectedProfile] ? el("button", { class: "btn flat", type: "button", onclick: () => removeProfile() }, icon("trash"), "Supprimer") : null,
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
    options: [{ value: "native", label: "Anthropic natif" }, { value: "model", label: "Remplacer par…" }, { value: "follow_main", label: "Suivre le principal" }],
    onChange: (v) => {
      mode = v;
      card.dataset.mode = v;
      const tag = card.querySelector(".tier-tag");
      if (tag) {
        tag.className = "badge tier-tag" + (v === "native" ? "" : " live");
        tag.textContent = v === "native" ? "natif" : v === "model" ? "remplacé" : "suit";
      }
      const hint = card.querySelector(".tier-hint");
      if (hint) hint.textContent = v === "model" ? "Le modèle demandé reste visible dans Claude Code." : v === "follow_main" ? "Les requêtes internes suivent le modèle principal." : "Aucun changement pour ce tier.";
    },
  });
  const targetOptions = [{ value: "", label: "— choisir un modèle —" }, ...S.models.filter((m) => m.tools).map((m) => ({ value: m.key, label: m.label, help: `${hostLabel(m.host_id)} · ${fmtCtx(m.context)}${m.free ? " · free" : ""}` }))];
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
          badge(mode === "native" ? "natif" : mode === "model" ? "remplacé" : "suit", "tier-tag" + (mode === "native" ? "" : " acc")),
          el("span", { text: t.native }),
        ),
      ),
    ),
    el("div", { class: "c-body" },
      field("Mode", modeSelect),
      field("Modèle cible", targetSelect),
      el("div", {}, el("span", { class: "p-label", text: "Appliquer à" }), el("div", { class: "classes" }, ...classChips)),
      el("div", { class: "set-line" }, el("span", { text: "Context guard" }), toggle({ checked: guard, onChange: (v) => { guard = v; } })),
    ),
    el("div", { class: "c-foot" },
      el("span", { class: "muted small tier-hint", text: mode === "model" ? "Le modèle demandé reste visible dans Claude Code." : mode === "follow_main" ? "Les requêtes internes suivent le modèle principal." : "Aucun changement pour ce tier." }),
      el("button", { class: "btn ink sm", type: "button", onclick: () => saveTier(t.key, { enabled: mode !== "native", mode: mode === "native" ? "native" : mode, target: mode === "model" ? (target || null) : null, classes: [...classes], apply_to_explicit: false, context_guard: guard, max_input_tokens: r.max_input_tokens || null, fallback: r.fallback || [] }) }, "Enregistrer"),
    ),
  );
  return card;
}
async function saveTier(tier, rule) {
  await act(async () => {
    if (rule.enabled && rule.mode === "model" && !rule.target) throw new Error("Choisis un modèle cible.");
    if (selectedProfile === "*") await call("tiers.set", { tier, rule });
    else {
      const tiers = { ...(S.profiles[selectedProfile] || {}) };
      tiers[tier] = rule;
      await call("profiles.set", { main_model: selectedProfile, tiers });
    }
    await refresh();
    toast(`${tier} enregistré`);
  });
}
async function resetTiers() {
  const follow = foreignMainDefaultsToFollow(selectedProfile);
  const rule = follow ? followMainRule() : nativeRule();
  const m = modal({
    title: "Réinitialiser les tiers ?",
    body: el("div", { class: "p-modal-note", text: follow
      ? `Haiku, Sonnet, Opus et Fable reviendront sur ${profileLabel(selectedProfile)} pour ce modèle principal.`
      : `Haiku, Sonnet, Opus et Fable reviendront sur Anthropic natif pour ${profileLabel(selectedProfile)}.` }),
    actions: [
      { label: "Annuler" },
      { label: "Réinitialiser", primary: true, onClick: async () => {
        await act(async () => {
          if (selectedProfile === "*") {
            for (const t of TIERS) await call("tiers.set", { tier: t.key, rule });
          } else {
            const tiers = {};
            for (const t of TIERS) tiers[t.key] = rule;
            await call("profiles.set", { main_model: selectedProfile, tiers });
          }
          await refresh();
          toast(follow ? "Tiers remis sur le modèle principal" : "Tiers remis en natif");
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
    toast("Profil supprimé");
  });
}

// ---------- usage ----------
function renderUsage() {
  if (S.usage === null) {
    fill($("page-in"), pageHead("Usage", "Journal des requêtes.", []), el("div", { class: "calm" }, el("span", { class: "ic" }, icon("activity")), el("span", { text: "Chargement du journal…" })));
    if (!S.usageLoading) loadUsage();
    return;
  }
  const sum = S.usage.summary || {};
  const records = Array.isArray(S.usage.records) ? S.usage.records : [];
  const cost = sum.cost_usd == null ? "—" : fmtCost(sum.cost_usd);
  const hit = sum.cache_hit_rate == null ? "—" : `${Math.round(sum.cache_hit_rate * 100)} %`;
  let day = "";
  const body = [];
  for (const r of records) {
    const d = new Date(r.at);
    const label = d.toDateString() === new Date().toDateString() ? "Aujourd'hui" : d.toLocaleDateString("fr-FR", { weekday: "long", day: "numeric", month: "long" });
    if (label !== day) { day = label; body.push(el("div", { class: "day", text: label })); }
    const route = [r.host_id ? hostLabel(r.host_id) : null, r.class, r.routed_model && r.routed_model !== r.requested_model ? r.routed_model : null].filter(Boolean).join(" · ");
    const latency = `${r.ttft_ms == null ? "—" : `${r.ttft_ms} ms`} / ${r.duration_ms == null ? "—" : r.duration_ms < 1000 ? `${r.duration_ms} ms` : `${(r.duration_ms / 1000).toFixed(1).replace(".", ",")} s`}`;
    body.push(el("div", { class: "prow use" },
      el("span", { class: "muted", text: fmtClock(r.at) }),
      el("div", { style: "min-width:0" },
        el("div", { class: "model-name ellipsis", text: displayModel(r.requested_model), "data-tip": r.requested_model, "data-tip-sub": latency }),
        el("div", { class: "model-id ellipsis", text: route || "—" }),
      ),
      el("span", {}, el("span", { class: "state " + (r.status >= 400 ? "stop" : "go"), text: String(r.status) })),
      el("span", { class: "muted small", text: `${fmtCompact(r.input_tokens)} in · ${fmtCompact(r.output_tokens)} out` }),
      el("span", { class: "muted small", text: `${fmtCompact(r.cache_read_tokens || 0)} / ${fmtCompact(r.cache_write_tokens || 0)}` }),
      el("span", { class: "mono", text: fmtCost(r.cost_usd) }),
    ));
  }
  fill($("page-in"),
    pageHead("Usage", "Journal natif + fournisseurs. Les prompts ne sont jamais enregistrés.", [
      headBtn("refresh", "Recharger le journal", () => { S.usage = null; renderPage(); }),
      headBtn("trash", "Vider le journal", () => clearUsage(), { danger: true }),
    ]),
    el("div", { class: "stats" },
      stat("Requêtes", fmtNum(sum.requests), `${sum.errors || 0} erreurs`),
      stat("Tokens", fmtNum((sum.input_tokens || 0) + (sum.output_tokens || 0)), `${fmtNum(sum.input_tokens)} in · ${fmtNum(sum.output_tokens)} out`),
      stat("Cache", hit, `${fmtNum(sum.cache_read_tokens)} lus · ${fmtNum(sum.cache_write_tokens)} écrits`),
      stat("Coût", cost, "selon le catalogue"),
    ),
    records.length ? el("div", { class: "panel" },
      el("div", { class: "prow use h" },
        el("span", { text: "Heure" }),
        el("span", { text: "Modèle" }),
        el("span", { text: "Statut" }),
        el("span", { text: "Tokens" }),
        el("span", { text: "Cache R / W" }),
        el("span", { text: "Coût" }),
      ),
      ...body,
    ) : el("div", { class: "calm" },
      el("span", { class: "ic" }, icon("activity")),
      el("span", { text: "Aucune requête : lance une session Claude Code." }),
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
    title: "Vider le journal ?",
    body: el("div", { class: "p-modal-note", text: "Les tokens, coûts et latences déjà enregistrés seront perdus." }),
    actions: [
      { label: "Annuler" },
      { label: "Vider", primary: true, onClick: async () => { await act(async () => { await call("usage.clear"); S.usage = null; loadUsage(); }); return true; } },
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
    path ? el("button", { class: "icon-btn sm", type: "button", "aria-label": "Copier", "data-tip": "Copier", onclick: () => copyText(path) }, icon("copy")) : null,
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
      settingsRow("Claude Code", "Le trafic Anthropic garde le login claude.ai d'origine.", badge(int.conflicts?.length ? "À corriger" : int.picker_rows ? "Prête" : "À installer", int.conflicts?.length ? "warn" : int.picker_rows ? "go dot" : "caution")),
      settingsRow("Settings", "Fichier modifié pour pointer Claude Code vers le proxy.", pathControl(paths.claude_settings), { stack: true }),
      settingsRow("Base URL", "Adresse utilisée par Claude Code.", pathControl(int.base_url || proxy.base_url), { stack: true }),
      settingsRow("Projection /model", "Lignes visibles dans le sélecteur de modèle.", el("span", { class: "mono", text: `${int.picker_rows || 0} lignes · ${int.model_settings || 0} modelSettings` })),
      settingsRow("Conflits", "Variables d'environnement ou réglages concurrents.", int.conflicts?.length ? el("div", { class: "caps" }, ...int.conflicts.map((c) => badge(c, "warn"))) : badge("aucun")),
      settingsRow("Mod Claude Code", "Aide les modèles tiers : prompt complet, manuel, corrections. Sans effet sur Claude.", el("div", { class: "caps" },
        modBadge(S.state?.claude_mod),
        S.state?.claude_mod?.installed
          ? el("button", { class: "btn", type: "button", onclick: async () => { await installMod(); paint(); } }, icon("refresh"), "Réparer le mod")
          : el("button", { class: "btn", type: "button", onclick: async () => { await installMod(); paint(); } }, "Installer"),
        S.state?.claude_mod?.installed ? el("button", { class: "btn flat", type: "button", onclick: async () => { await uninstallMod(); paint(); } }, "Retirer le mod") : null,
      ), { stack: true }),
      settingsRow("Proposer le mod", "Demander au lancement tant que le mod n'est pas installé.", toggle({ checked: S.state?.claude_mod?.prompt !== false, onChange: async (v) => {
        await act(async () => { await call("mod.prompt", { enabled: v }); await refresh(); });
      } })),
      el("div", { class: "settings-pane-actions" },
        el("button", { class: "btn", type: "button", onclick: async () => { await repairIntegration(); paint(); } }, icon("refresh"), "Réparer"),
        el("button", { class: "btn flat", type: "button", onclick: () => uninstallIntegration() }, "Désinstaller"),
        el("button", { class: "btn flat", type: "button", onclick: async () => { await runDoctor(); paint(); } }, icon("activity"), "Doctor"),
      ),
    ],
    security: () => [
      settingsRow("Classifieur auto-mode natif", "Les décisions de sécurité restent sur Anthropic natif.", toggle({ checked: autoMode, onChange: (v) => { autoMode = v; touch(); } })),
      settingsRow("Permissions natives", "Les vérifications de permissions restent sur Anthropic natif.", toggle({ checked: permissionsNative, onChange: (v) => { permissionsNative = v; touch(); } })),
      el("p", { class: "muted small", text: "Désactiver ces garde-fous fait passer les requêtes internes de sécurité par le modèle principal." }),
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
        settingsRow("Thème", "Clair, sombre, ou comme le système.", segmented({ value: theme, options: THEMES.map((t) => ({ value: t, label: t === "system" ? "Comme le système" : t === "light" ? "Clair" : "Sombre" })), onChange: (v) => { theme = v; store.set("theme", v); applyTheme(); paint(); } })),
        settingsRow("Couleur principale", "Boutons, interrupteurs et logo suivent cette couleur.", sw, { stack: true }),
        settingsRow("Ordre des boutons de fenêtre", "Windows / Linux : réduire, agrandir, fermer. macOS : fermer, réduire, agrandir.", segmented({ value: wcOrder, options: [{ value: "classic", label: "Windows / Linux" }, { value: "macos", label: "macOS" }], onChange: (v) => { wcOrder = v; store.set("wcorder", v); renderWindowButtons(); } })),
        settingsRow("Position des boutons de fenêtre", "À gauche ou à droite de la barre.", segmented({ value: wcSide, options: [{ value: "left", label: "À gauche" }, { value: "right", label: "À droite" }], onChange: (v) => { wcSide = v; store.set("wcside", v); renderWindowButtons(); } })),
        el("p", { class: "muted small", text: "Ces préférences restent sur cette machine." }),
      ];
    },
    paths: () => [
      settingsRow("Config", "Réglages de Passerelle.", pathControl(paths.config), { stack: true }),
      settingsRow("State", "Journal et état local.", pathControl(paths.state), { stack: true }),
      settingsRow("Claude", "Répertoire de Claude Code.", pathControl(paths.claude_config), { stack: true }),
      settingsRow("Claude settings", "Fichier d'intégration.", pathControl(paths.claude_settings), { stack: true }),
      settingsRow("Version", "Version du daemon.", el("span", { class: "mono", text: st.version || "—" })),
    ],
    diagnostic: () => [
      el("div", { class: "settings-pane-actions", style: "margin-top:0" },
        el("button", { class: "btn ink", type: "button", onclick: async () => { await runDoctor(); paint(); } }, icon("activity"), "Lancer le diagnostic"),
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
        el("span", { text: "Clique sur Lancer le diagnostic pour vérifier l'intégration, le proxy et Claude Code." }),
      ),
    ],
    about: () => [
      el("div", { class: "about" },
        el("div", { class: "mark big", "aria-hidden": "true" }, el("span", { class: "glyph" })),
        el("div", {},
          el("div", { class: "about-name", text: "Passerelle" }),
          el("div", { class: "muted", text: `Version ${st.version || "?"}` }),
          el("div", { class: "about-st", text: "OAuth Claude natif ; les autres fournisseurs passent par le proxy local." }),
        ),
        el("div", { class: "about-act" },
          el("button", { class: "btn flat", type: "button", onclick: () => invoke("open_url", { url: "https://github.com/moukrea/passerelle" }).catch((e) => toast(String(e), "bad")) }, icon("external"), "Source"),
        ),
      ),
      el("p", { class: "muted small", text: "Les clés restent sur cette machine, dans le vault local. Passerelle est un outil indépendant, non affilié à Anthropic. Claude et Claude Code sont des marques d'Anthropic." }),
    ],
  };
  const LABELS = {
    integration: "Intégration", security: "Sécurité", appearance: "Apparence",
    paths: "Chemins", diagnostic: "Diagnostic", about: "À propos",
  };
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
      dirty ? el("span", { class: "left", text: "Modifications non enregistrées" }) : null,
      el("button", { class: "btn", type: "button", onclick: () => m.close() }, dirty ? "Annuler" : "Fermer"),
      el("button", { class: "btn ink", type: "button", disabled: !dirty, onclick: async () => { await saveSafety(autoMode, permissionsNative); dirty = false; m.close(); } }, "Enregistrer"),
    );
  }
  paint();
  S.settingsTab = tab;
  m = modal({ title: "Réglages", body: shell, wide: true, actions: [{ label: "Fermer" }] });
  paintFoot();
}
async function repairIntegration() {
  await act(async () => { await call("integration.repair"); toast("Intégration réparée"); await refresh(); });
}
async function uninstallIntegration() {
  const m = modal({
    title: "Retirer l'intégration ?",
    body: el("div", { class: "p-modal-note", text: "Les hôtes et les clés sont conservés. Claude Code ne passera plus par Passerelle." }),
    actions: [
      { label: "Annuler" },
      { label: "Retirer", primary: true, onClick: async () => { await act(async () => { await call("integration.uninstall"); toast("Intégration retirée"); await refresh(); }); return true; } },
    ],
  });
  m.box._modal = true;
}
async function runDoctor() {
  await act(async () => { S.doctor = await call("doctor.run"); toast(S.doctor.ok ? "Diagnostic OK" : "Diagnostic : des points à corriger", S.doctor.ok ? "" : "bad"); renderPage(); });
}
async function saveSafety(autoMode, permissionsNative) {
  await act(async () => { await call("safety.set", { auto_mode_native: autoMode, permissions_native: permissionsNative }); toast("Réglages de sécurité appliqués"); await refresh(); });
}

// ---------- page dispatch ----------
function renderPage() {
  const root = $("page-in");
  if (S.offline) {
    fill(root,
      pageHead("Passerelle est arrêtée", "Le daemon local ne répond pas. Tes réglages et tes clés sont conservés.", []),
      el("div", { class: "empty" },
        el("div", { class: "empty-ico" }, icon("server")),
        el("h2", { text: "Daemon introuvable" }),
        el("p", { text: "En installation normale, il tourne en service utilisateur. En développement, tu peux lancer le binaire voisin." }),
        el("div", { class: "btn-row" },
          el("button", { class: "btn ink", type: "button", onclick: () => act(async () => { await invoke("start_daemon"); setTimeout(() => refresh(), 700); }) }, "Démarrer maintenant"),
          el("button", { class: "btn", type: "button", onclick: () => refresh() }, "Réessayer"),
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
  $("legal").textContent = "Passerelle · outil indépendant, non affilié à Anthropic. Claude et Claude Code sont des marques d'Anthropic.";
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
