/* Standalone runtime: the subset of the claude.ai Dashboard API the page uses (dash.calc, dash.data,
   dash.draw, dash.onData, dash.params / setParams, dash.colors, claude.use, d3.max), so the same
   template/index.html runs from a plain web server, without claude.ai.
   Data: data/<id>.json, each {rows, meta}. Filters (dash params) persist in this browser. */
(function () {
  'use strict';
  var PARAMS_KEY = 'rk-params-v1';
  var sources = {}, calcs = {}, draws = {}, listeners = [], cache = {};
  var started = false;
  var params = Object.assign({}, window.RK_DEFAULT_PARAMS || {});
  try { Object.assign(params, JSON.parse(localStorage.getItem(PARAMS_KEY) || '{}')); } catch (e) { /* no storage */ }

  function data(id) {
    if (Object.prototype.hasOwnProperty.call(sources, id)) return sources[id];
    var c = calcs[id];
    if (!c) return { status: 'missing', data: [] };
    if (cache[id]) return cache[id];
    var args = [];
    for (var i = 0; i < c.inputs.length; i++) {
      var d = data(c.inputs[i]);
      if (d.status !== 'ok') return { status: d.status === 'error' ? 'error' : 'loading', data: null };
      args.push(d.data);
    }
    try {
      cache[id] = { status: 'ok', data: c.fn.apply(null, args) };
    } catch (e) {
      console.error('calc ' + id, e);
      cache[id] = { status: 'error', data: null, message: String(e) };
    }
    return cache[id];
  }

  function runDraw(name) {
    document.querySelectorAll('[data-draw="' + name + '"]').forEach(function (el) {
      try { draws[name](el); } catch (e) { console.error('draw ' + name, e); }
    });
  }

  function refresh() {
    cache = {};
    listeners.forEach(function (fn) { try { fn(); } catch (e) { console.error('onData', e); } });
    Object.keys(draws).forEach(runDraw);
  }

  window.dash = {
    calc: function (id, o) { calcs[id] = { inputs: o.inputs || [], fn: o.fn }; },
    loader: function () {},
    data: data,
    params: function () { return Object.assign({}, params); },
    setParams: function (p) {
      Object.keys(p || {}).forEach(function (k) {
        if (p[k] === null || p[k] === undefined) delete params[k]; else params[k] = p[k];
      });
      try { localStorage.setItem(PARAMS_KEY, JSON.stringify(params)); } catch (e) { /* no storage */ }
      refresh();
    },
    resetParams: function () { params = Object.assign({}, window.RK_DEFAULT_PARAMS || {}); refresh(); },
    draw: function (name, fn) {
      if (typeof fn === 'function') { draws[name] = fn; if (started) runDraw(name); }
      else if (draws[name]) runDraw(name);
    },
    onData: function (fn) { listeners.push(fn); try { fn(); } catch (e) { console.error('onData', e); } },
    // ClaudeBascule palette: monochrome, colour only for a state ([0] paid, [1] free for you).
    colors: ['var(--ink-3)', 'var(--go)'],
    refresh: function () {},
    setLink: function () {}
  };
  // No claude.ai account here: plans are saved in this browser only (the page handles a null db).
  window.claude = { use: function () { return Promise.resolve(null); } };
  window.d3 = window.d3 || {
    max: function (a, f) {
      var m;
      (a || []).forEach(function (x, i) { var v = f ? f(x, i) : x; if (v != null && !isNaN(v) && (m === undefined || +v > m)) m = +v; });
      return m;
    }
  };

  // The page switches language (rk--en) and theme (rk--light / rk--dark) with classes on its root:
  // mirror them on <html> (lang, data-theme) so the frame around the page follows.
  function syncLang() {
    var root = document.querySelector('.rk');
    if (!root) return;
    var h = document.documentElement;
    h.lang = root.classList.contains('rk--en') ? 'en' : 'fr';
    if (root.classList.contains('rk--dark')) h.setAttribute('data-theme', 'dark');
    else if (root.classList.contains('rk--light')) h.setAttribute('data-theme', 'light');
    else h.removeAttribute('data-theme');
  }

  window.rkBoot = function (ids) {
    ids.forEach(function (id) { sources[id] = { status: 'loading', data: [] }; });
    started = true;
    refresh();
    syncLang();
    var root = document.querySelector('.rk');
    if (root && window.MutationObserver) new MutationObserver(syncLang).observe(root, { attributes: true, attributeFilter: ['class'] });
    Promise.all(ids.map(function (id) {
      return fetch('data/' + id + '.json', { cache: 'no-cache' })
        .then(function (r) { if (!r.ok) throw new Error(id + ': HTTP ' + r.status); return r.json(); })
        .then(function (j) { sources[id] = { status: 'ok', data: Array.isArray(j) ? j : (j.rows || []), meta: j.meta }; },
              function (e) { console.error(e); sources[id] = { status: 'error', data: [], message: String(e) }; });
    })).then(refresh);
  };
})();
