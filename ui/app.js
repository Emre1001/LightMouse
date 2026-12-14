/* LightMouse UI. Talks to the Rust side through window.ipc (WebView2) and
   renders everything with small DOM helpers. Translated text only ever goes
   into textContent. */
(function () {
  'use strict';

  // ------------------------------------------------------------------ IPC
  var lm = { seq: 0, waiting: new Map(), listeners: {} };
  lm.call = function (cmd, args) {
    return new Promise(function (resolve, reject) {
      var id = ++lm.seq;
      lm.waiting.set(id, { resolve: resolve, reject: reject });
      transport(JSON.stringify({ id: id, cmd: cmd, args: args || {} }));
    });
  };
  lm.reply = function (id, ok, data) {
    var w = lm.waiting.get(id);
    if (!w) return;
    lm.waiting.delete(id);
    if (ok) w.resolve(data); else w.reject(new Error(typeof data === 'string' ? data : JSON.stringify(data)));
  };
  lm.event = function (name, data) { (lm.listeners[name] || []).forEach(function (fn) { fn(data); }); };
  lm.on = function (name, fn) { (lm.listeners[name] = lm.listeners[name] || []).push(fn); };
  window.lm = lm;

  var transport = window.ipc ? function (s) { window.ipc.postMessage(s); } : mockTransport();

  // ------------------------------------------------------------------ state
  var S = {
    cfg: { theme: 'system', lang: 'system', tray: true, autostart: false, battery_warn: true, auto_switch: true, rules: [], fallback_profile: 1, welcomed: false, tray_icon: 'battery', headset: true },
    version: '', mode: '', headset: null, connected: null, unsupported: null, link: true, status: null,
    profiles: [], editing: null, page: 'dpi', layer: 'buttons', selBtn: null, selStage: null, tab: null,
    recordDelays: true
  };
  var PAGES = ['dpi', 'buttons', 'lighting', 'profiles', 'settings'];
  var t = function (k, p) { return I18n.t(k, p); };
  var DEFAULT_CAPS = { vendor: 'logitech', profiles: true, buttons: true, lighting: true, dpi_min: 100, dpi_max: 25600, dpi_step: 50, stages: 5, rates: [125, 250, 500, 1000], sleep_min: 10, sleep_max: 300 };
  // What the connected mouse can do; pages and controls it lacks are hidden.
  function caps() { return (S.status && S.status.caps) || DEFAULT_CAPS; }
  function pageAvailable(page) {
    var c = caps();
    if (page === 'buttons') return c.buttons;
    if (page === 'lighting') return c.lighting;
    if (page === 'profiles') return c.profiles;
    return true;
  }
  function deviceName() { return (S.status && S.status.name) || 'G502 X PLUS'; }
  function fmtDuration(sec) {
    if (sec < 60) return t('time.s', { n: sec });
    var m = Math.floor(sec / 60), r = sec % 60;
    return r ? t('time.minsec', { m: m, s: r }) : t('time.min', { n: m });
  }
  var $ = function (id) { return document.getElementById(id); };

  // ------------------------------------------------------------------ DOM helpers
  function h(tag, props) {
    var n = document.createElement(tag);
    if (props) {
      Object.keys(props).forEach(function (k) {
        var v = props[k];
        if (v === null || v === undefined || v === false) return;
        if (k === 'class') n.className = v;
        else if (k === 'text') n.textContent = v;
        else if (k.slice(0, 2) === 'on') n.addEventListener(k.slice(2), v);
        else if (k === 'value') n.value = v;
        else n.setAttribute(k, v === true ? '' : v);
      });
    }
    for (var i = 2; i < arguments.length; i++) append(n, arguments[i]);
    return n;
  }
  function append(n, c) {
    if (c === null || c === undefined || c === false) return;
    if (Array.isArray(c)) { c.forEach(function (x) { append(n, x); }); return; }
    n.appendChild(c.nodeType ? c : document.createTextNode(String(c)));
  }
  var ICONS = {
    plus: 'M12 5v14M5 12h14', x: 'M6 6l12 12M18 6L6 18', check: 'M5 12.5l4.5 4.5L19 7',
    back: 'M15 6l-6 6 6 6', more: 'M5 12h.01M12 12h.01M19 12h.01', rec: 'M12 12m-5 0a5 5 0 1 0 10 0a5 5 0 1 0-10 0',
    stop: 'M7 7h10v10H7z', info: 'M12 8h.01M11 12h1v5h1M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18z',
    warn: 'M12 9v4M12 17h.01M10.3 3.9L1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z',
    reset: 'M3 12a9 9 0 1 0 3-6.7L3 8M3 3v5h5', trash: 'M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3',
    ext: 'M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5'
  };
  function icon(name, cls) {
    var s = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    s.setAttribute('viewBox', '0 0 24 24');
    s.setAttribute('aria-hidden', 'true');
    if (cls) s.setAttribute('class', cls);
    var p = document.createElementNS('http://www.w3.org/2000/svg', 'path');
    p.setAttribute('d', ICONS[name]);
    s.appendChild(p);
    return s;
  }

  // ------------------------------------------------------------------ theme
  var mq = matchMedia('(prefers-color-scheme: dark)');
  var reduceMotion = matchMedia('(prefers-reduced-motion: reduce)');
  var root = document.documentElement;
  function syncChrome() {
    var dark = root.dataset.theme === 'dark';
    var bg = getComputedStyle(root).getPropertyValue('--bg').trim() || (dark ? '#0e1013' : '#f3f4f6');
    lm.call('chrome', { dark: dark, bg: bg }).catch(function () {});
  }
  function applyTheme(pref, origin) {
    var dark = pref === 'dark' || (pref === 'system' && mq.matches);
    var set = function () { root.dataset.theme = dark ? 'dark' : 'light'; root.dataset.themePref = pref; syncChrome(); };
    try { localStorage.setItem('theme', pref); } catch (e) {}
    var unchanged = root.dataset.theme === (dark ? 'dark' : 'light');
    if (unchanged || reduceMotion.matches) { set(); return; }
    if (!document.startViewTransition) {
      root.classList.add('theme-fade'); set();
      setTimeout(function () { root.classList.remove('theme-fade'); }, 300);
      return;
    }
    root.classList.add('theme-switching');
    if (origin) root.classList.add('theme-reveal');
    var tr = document.startViewTransition(set);
    if (origin) {
      var x = origin.x, y = origin.y;
      var r = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
      tr.ready.then(function () {
        root.animate({ clipPath: ['circle(0px at ' + x + 'px ' + y + 'px)', 'circle(' + r + 'px at ' + x + 'px ' + y + 'px)'] },
          { duration: 700, easing: 'cubic-bezier(0.22, 1, 0.36, 1)', pseudoElement: '::view-transition-new(root)' });
      });
    }
    tr.finished.finally(function () { root.classList.remove('theme-switching', 'theme-reveal'); });
  }
  mq.addEventListener('change', function () { if (S.cfg.theme === 'system') applyTheme('system'); });
  function originOf(el) { var r = el.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; }

  // ------------------------------------------------------------------ small components
  function segmented(options, value, onChange, label) {
    var wrap = h('div', { class: 'seg', role: 'radiogroup', 'aria-label': label || null });
    var thumb = h('span', { class: 'seg-thumb', 'aria-hidden': 'true' });
    wrap.appendChild(thumb);
    var buttons = options.map(function (o) {
      var b = h('button', { type: 'button', role: 'radio', 'aria-checked': String(o.value === value) }, o.label);
      b.addEventListener('click', function (e) {
        if (o.value === value) return;
        var prev = buttons.find(function (x) { return x.getAttribute('aria-checked') === 'true'; });
        buttons.forEach(function (x) { x.setAttribute('aria-checked', String(x === b)); });
        var from = prev ? prev.offsetLeft : b.offsetLeft;
        place(b);
        Motion.toggle(thumb, b.offsetLeft - from, 0, { blur: 0 });
        value = o.value;
        onChange(o.value, e, b);
      });
      b.addEventListener('keydown', function (e) {
        var i = buttons.indexOf(b), n = null;
        if (e.key === 'ArrowRight' || e.key === 'ArrowDown') n = buttons[(i + 1) % buttons.length];
        if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') n = buttons[(i - 1 + buttons.length) % buttons.length];
        if (n) { e.preventDefault(); n.focus(); n.click(); }
      });
      wrap.appendChild(b);
      return b;
    });
    // Also follows a button that wrapped onto a second line (many polling rates).
    function place(b) {
      thumb.style.width = b.offsetWidth + 'px'; thumb.style.height = b.offsetHeight + 'px';
      thumb.style.transform = 'translate(' + (b.offsetLeft - 3) + 'px, ' + (b.offsetTop - 3) + 'px)'; thumb.style.left = '3px';
    }
    requestAnimationFrame(function () {
      var cur = buttons.find(function (x) { return x.getAttribute('aria-checked') === 'true'; });
      if (cur) { thumb.style.transition = 'none'; place(cur); thumb.offsetWidth; thumb.style.transition = ''; } else thumb.style.opacity = '0';
    });
    return wrap;
  }

  function toggle(checked, onChange, label, disabled) {
    var b = h('button', { type: 'button', class: 'switch', role: 'switch', 'aria-checked': String(!!checked), 'aria-label': label || null, disabled: !!disabled });
    b.addEventListener('click', function () {
      var next = b.getAttribute('aria-checked') !== 'true';
      b.setAttribute('aria-checked', String(next));
      onChange(next);
    });
    return b;
  }

  function row(labelText, hintText, control) {
    return h('div', { class: 'row' },
      h('div', { class: 'row-text' }, h('span', { class: 'row-label', text: labelText }), hintText ? h('p', { class: 'row-hint', text: hintText }) : null),
      control);
  }

  var openMenuEl = null;
  function closeMenu() {
    if (!openMenuEl) return;
    var m = openMenuEl; openMenuEl = null;
    document.removeEventListener('pointerdown', m._outside, true);
    document.removeEventListener('keydown', m._keys, true);
    Motion.exit(m, { to: 'top', distance: 6, remove: true });
    if (m._anchor) { m._anchor.setAttribute('aria-expanded', 'false'); }
  }
  // items: [{ label, sub, checked, onPick }] or { sep: true }; opts.search -> filter field
  function openMenu(anchor, items, opts) {
    opts = opts || {};
    if (openMenuEl && openMenuEl._anchor === anchor) { closeMenu(); return; }
    closeMenu();
    var m = h('div', { class: 'menu', role: 'menu' });
    m._anchor = anchor;
    anchor.setAttribute('aria-expanded', 'true');
    var list = h('div');
    var input = null;
    if (opts.input) {
      input = h('input', { class: 'search menu-input', placeholder: opts.input.placeholder, 'aria-label': opts.input.placeholder });
      input.addEventListener('keydown', function (e) {
        if (e.key === 'Enter' && input.value.trim()) { opts.input.onSubmit(input.value.trim()); closeMenu(); }
      });
      m.appendChild(input);
    }
    function fill() {
      list.textContent = '';
      items.forEach(function (it) {
        if (it.sep) { list.appendChild(h('div', { class: 'menu-sep' })); return; }
        if (it.heading) { list.appendChild(h('div', { class: 'group-title', style: 'padding: 4px 10px' }, it.heading)); return; }
        var b = h('button', { type: 'button', class: 'menu-item', role: 'menuitem' },
          h('span', { class: 'mi-text' }, it.label, it.sub ? h('small', { text: it.sub }) : null),
          it.checked ? icon('check', 'check') : null);
        b.addEventListener('click', function () { closeMenu(); it.onPick(); });
        list.appendChild(b);
      });
    }
    fill();
    m.appendChild(list);
    document.body.appendChild(m);
    var r = anchor.getBoundingClientRect();
    var mw = Math.max(m.offsetWidth, r.width);
    m.style.minWidth = mw + 'px';
    var rtl = root.dir === 'rtl';
    var left = rtl ? r.left : r.right - mw;
    left = Math.max(12, Math.min(left, innerWidth - mw - 12));
    var top = r.bottom + 6;
    if (top + m.offsetHeight > innerHeight - 12) top = Math.max(12, r.top - m.offsetHeight - 6);
    m.style.left = left + 'px'; m.style.top = top + 'px';
    m.style.transformOrigin = (rtl ? 'left' : 'right') + ' top';
    Motion.spring(m, { from: 'top', distance: 8, pull: 3 });
    m._outside = function (e) { if (!m.contains(e.target) && !anchor.contains(e.target)) closeMenu(); };
    m._keys = function (e) {
      if (e.key === 'Escape') { e.preventDefault(); closeMenu(); anchor.focus(); return; }
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        var all = Array.prototype.slice.call(m.querySelectorAll('.menu-item'));
        if (!all.length) return;
        e.preventDefault();
        var i = all.indexOf(document.activeElement);
        var n = e.key === 'ArrowDown' ? all[(i + 1) % all.length] : all[(i - 1 + all.length) % all.length];
        n.focus();
      }
    };
    document.addEventListener('pointerdown', m._outside, true);
    document.addEventListener('keydown', m._keys, true);
    openMenuEl = m;
    setTimeout(function () { (input || m.querySelector('.menu-item')) && (input || m.querySelector('.menu-item')).focus(); }, 30);
  }

  function confirmDialog(o) {
    return new Promise(function (resolve) {
      var prevFocus = document.activeElement;
      var scrim = h('div', { class: 'scrim' });
      var ok = h('button', { type: 'button', class: 'btn ' + (o.danger ? 'btn-danger' : 'btn-primary'), text: o.ok });
      var cancel = h('button', { type: 'button', class: 'btn btn-ghost', text: t('common.cancel') });
      var dlg = h('div', { class: 'dialog', role: 'alertdialog', 'aria-modal': 'true', 'aria-labelledby': 'dlg-t' },
        h('h2', { id: 'dlg-t', text: o.title }), h('p', { text: o.body }), h('div', { class: 'dialog-actions' }, cancel, ok));
      scrim.appendChild(dlg);
      document.body.appendChild(scrim);
      scrim.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 180, easing: 'ease-out' });
      Motion.spring(dlg, { from: 'bottom', distance: 14, pull: 4 });
      function done(v) {
        document.removeEventListener('keydown', keys, true);
        scrim.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 160, easing: Motion.EASE_IN, fill: 'forwards' }).finished.then(function () { scrim.remove(); });
        if (prevFocus && prevFocus.focus) prevFocus.focus();
        resolve(v);
      }
      function keys(e) { if (e.key === 'Escape') { e.preventDefault(); done(false); } if (e.key === 'Tab') { e.preventDefault(); (document.activeElement === ok ? cancel : ok).focus(); } }
      ok.addEventListener('click', function () { done(true); });
      cancel.addEventListener('click', function () { done(false); });
      scrim.addEventListener('pointerdown', function (e) { if (e.target === scrim) done(false); });
      document.addEventListener('keydown', keys, true);
      setTimeout(function () { cancel.focus(); }, 40);
    });
  }

  function toast(text, err) {
    var el = h('div', { class: 'toast' + (err ? ' err' : ''), role: err ? 'alert' : 'status' }, text);
    $('toasts').appendChild(el);
    Motion.spring(el, { from: 'bottom', distance: 16 });
    setTimeout(function () { Motion.exit(el, { to: 'bottom', remove: true }); }, err ? 5200 : 2400);
  }

  function errorText(e) {
    var m = (e && e.message) || '';
    var map = { 'disconnected': 'err.disconnected', 'timeout': 'err.timeout', 'verify-failed': 'err.verify', 'no-macro-space': 'err.macrospace',
      'macro-too-long': 'err.macrolong', 'last-profile': 'err.lastprofile', 'profile-crc': 'err.crc', 'directory-crc': 'err.crc', 'unsupported': 'err.unsupported' };
    var key = Object.keys(map).find(function (k) { return m.indexOf(k) >= 0; });
    return key ? t(map[key]) : t('err.generic', { detail: m });
  }

  // ------------------------------------------------------------------ saving
  var saveTimer = 0, saving = false, queued = false, saveStateTimer = 0;
  function setSaveState(s) {
    var el = $('save-state');
    clearTimeout(saveStateTimer);
    el.className = 'save-state';
    el.textContent = '';
    if (s === 'saving' || s === 'pending') { el.appendChild(h('span', { class: 'spinner', 'aria-hidden': 'true' })); el.appendChild(document.createTextNode(t('save.saving'))); }
    else if (s === 'ok') {
      el.classList.add('ok'); el.appendChild(icon('check')); el.appendChild(document.createTextNode(t('save.ok')));
      saveStateTimer = setTimeout(function () { Motion.exit(el, { to: 'none' }).then(function () { el.textContent = ''; el.hidden = false; }); }, 2200);
    } else if (s === 'err') { el.classList.add('err'); el.appendChild(document.createTextNode(t('save.err'))); }
  }
  var dirty = new Set();
  // Marks a profile as changed (default: the one being edited) and saves it shortly after.
  function changed(now, sector) {
    var target = sector || S.editing;
    if (target == null) return;
    dirty.add(target);
    setSaveState('pending');
    clearTimeout(saveTimer);
    saveTimer = setTimeout(flush, now ? 0 : 550);
  }
  function flush() {
    if (saving) { queued = true; return; }
    var next = dirty.values().next();
    if (next.done) return;
    var sector = next.value;
    dirty.delete(sector);
    var p = S.profiles.find(function (x) { return x.sector === sector; });
    if (!p) { flush(); return; }
    saving = true;
    setSaveState('saving');
    lm.call('save_profile', { profile: p }).then(function (stored) {
      if (stored) mergeStored(p, stored);
      if (!dirty.size) setSaveState('ok');
    }).catch(function (e) {
      setSaveState('err');
      toast(errorText(e), true);
      return reloadProfiles().then(render).catch(function () { S.connected = false; render(); });
    }).finally(function () {
      saving = false;
      if (queued || dirty.size) { queued = false; flush(); }
    });
  }
  // Keep local edits, but take macro storage locations the device assigned.
  function mergeStored(local, stored) {
    ['buttons', 'gshift'].forEach(function (layer) {
      (stored[layer] || []).forEach(function (b, i) {
        var l = local[layer][i];
        if (l && l.kind === 'macro' && b.kind === 'macro') l.sector = b.sector;
      });
    });
  }

  // ------------------------------------------------------------------ data
  function cur() { return S.profiles.find(function (p) { return p.sector === S.editing; }) || null; }
  function profileIndex(p) { return S.profiles.indexOf(p) + 1; }
  function profileName(p) { return p.name || t('profile.n', { n: profileIndex(p) }); }
  function activeSector() { var a = S.profiles.find(function (p) { return p.active; }); return a ? a.sector : null; }

  function reloadProfiles() {
    return lm.call('profiles').then(function (ps) {
      S.profiles = ps;
      if (!cur()) {
        var a = ps.find(function (p) { return p.active; }) || ps.find(function (p) { return p.enabled; }) || ps[0];
        S.editing = a ? a.sector : null;
      }
    });
  }
  function loadAll() {
    return lm.call('status').then(function (st) {
      S.status = st; S.connected = true; S.link = true;
      return reloadProfiles();
    }).then(function () {
      var a = activeSector();
      if (a) S.editing = a;
      render();
    }).catch(function () {
      S.connected = false; render();
    });
  }

  // Every 10 s: retry when the device is there but did not answer (asleep while
  // loading), and once a minute refresh Razer battery, which sends no events.
  var tick = 0, loading = false;
  setInterval(function () {
    tick++;
    if (saving || document.hidden || loading) return;
    if (S.present && !S.connected && !S.unsupported) {
      loading = true;
      loadAll().finally(function () { loading = false; });
      return;
    }
    if (S.connected && caps().vendor === 'razer' && tick % 6 === 0) {
      lm.call('status').then(function (st) { S.status = st; updateDeviceCard(); }).catch(function () {});
    }
  }, 10000);

  function syncNav() {
    var moved = false;
    document.querySelectorAll('.nav-item').forEach(function (b) {
      var hide = !pageAvailable(b.dataset.page);
      if (b.hidden !== hide) { b.hidden = hide; moved = true; }
    });
    if (!pageAvailable(S.page)) {
      S.page = 'dpi';
      document.querySelectorAll('.nav-item').forEach(function (b) {
        if (b.dataset.page === 'dpi') b.setAttribute('aria-current', 'page'); else b.removeAttribute('aria-current');
      });
      moved = true;
    }
    if (moved) placeIndicator(false);
  }

  // ------------------------------------------------------------------ chrome: sidebar + header
  function updateDeviceCard() {
    var card = $('device-card');
    card.hidden = !S.connected;
    if (!S.connected || !S.status) return;
    $('device-card-name').textContent = deviceName();
    var dot = $('link-dot');
    dot.className = 'dot ' + (S.link ? 'on' : 'sleep');
    var b = S.status.battery;
    var fill = $('battery-fill');
    fill.style.width = (b == null ? 0 : b) + '%';
    fill.className = S.status.charging ? 'charging' : (b != null && b <= 15 ? 'low' : '');
    $('battery-text').textContent = b == null ? t('battery.unknown') : (S.status.charging ? t('battery.charging', { level: b }) : t('battery.level', { level: b }));
    $('link-text').textContent = !S.link ? t('link.sleep') : (S.status.wired ? t('link.usb') : t(caps().vendor === 'razer' ? 'link.hyperspeed' : 'link.wireless'));
  }

  // Headset on a 2.4 GHz dongle: read on start and every 30 s while the window is open.
  function updateHeadsetCard() {
    var hs = S.headset, card = $('headset-card');
    card.hidden = !hs;
    if (!hs) return;
    $('hs-name').textContent = hs.name;
    $('hs-dot').className = 'dot ' + (hs.connected ? 'on' : 'sleep');
    var b = hs.connected ? hs.battery : null;
    var fill = $('hs-fill');
    fill.style.width = (b == null ? 0 : b) + '%';
    fill.className = b != null && b <= 15 ? 'low' : '';
    $('hs-text').textContent = !hs.connected ? t('headset.off') : (b == null ? t('battery.unknown') : t('battery.level', { level: b }));
    $('hs-link').textContent = t('headset.link');
  }
  function pollHeadset() {
    if (document.hidden) return;
    lm.call('headset').then(function (hs) {
      var had = !!S.headset;
      S.headset = hs; updateHeadsetCard();
      if (had !== !!hs && S.page === 'settings') render();
    }).catch(function () {});
  }
  setInterval(pollHeadset, 30000);

  function updateHeader() {
    var titles = { dpi: 'page.dpi', buttons: 'page.buttons', lighting: 'page.lighting', profiles: 'page.profiles', settings: 'page.settings' };
    $('page-title').textContent = t(titles[S.page]);
    var p = cur();
    var sub = '';
    if (S.page === 'settings') sub = t('page.settings.sub', { version: S.version });
    else if (S.page === 'profiles') sub = t('page.profiles.sub');
    else if (S.page === 'lighting') sub = t('page.lighting.sub');
    else if (p && !caps().profiles) sub = t('page.dpi.sub.device', { device: deviceName() });
    else if (p) sub = t('page.' + S.page + '.sub', { profile: profileName(p) });
    $('page-sub').textContent = S.connected || S.page === 'settings' ? sub : '';
    var sw = $('profile-switch');
    sw.hidden = !(S.connected && p) || !caps().profiles || S.page === 'settings' || S.page === 'profiles';
    if (p) $('profile-switch-name').textContent = p.name ? profileIndex(p) + ' · ' + p.name : String(profileIndex(p));
  }

  $('profile-switch').addEventListener('click', function (e) {
    var anchor = e.currentTarget;
    var items = S.profiles.filter(function (p) { return p.enabled || p.sector === S.editing; }).map(function (p) {
      return {
        label: profileIndex(p) + ' · ' + profileName(p),
        sub: p.active ? t('profile.active') : null,
        checked: p.sector === S.editing,
        onPick: function () { selectProfile(p.sector, true); }
      };
    });
    items.push({ sep: true });
    items.push({ label: t('profile.manage'), onPick: function () { navigate('profiles'); } });
    openMenu(anchor, items);
  });

  function selectProfile(sector, activate) {
    S.editing = sector;
    var p = cur();
    if (activate && p && p.enabled && !p.active) {
      lm.call('set_current', { sector: sector }).then(function () {
        S.profiles.forEach(function (x) { x.active = x.sector === sector; });
        render();
      }).catch(function (e) { toast(errorText(e), true); });
    }
    render();
  }

  // ------------------------------------------------------------------ navigation
  var navIndicator = $('nav-indicator');
  function placeIndicator(animate) {
    var btn = document.querySelector('.nav-item[data-page="' + S.page + '"]');
    if (!btn) return;
    var nav = $('nav');
    var y = btn.offsetTop;
    if (!animate) { navIndicator.style.transition = 'none'; }
    navIndicator.style.transform = 'translateY(' + y + 'px)';
    navIndicator.style.height = btn.offsetHeight + 'px';
    if (!animate) { navIndicator.offsetWidth; navIndicator.style.transition = ''; }
    void nav;
  }
  document.querySelectorAll('.nav-item').forEach(function (b) {
    b.addEventListener('click', function () { navigate(b.dataset.page); });
  });
  function navigate(page) {
    if (page === S.page) return;
    closeMenu();
    var dir = PAGES.indexOf(page) > PAGES.indexOf(S.page) ? 'forward' : 'back';
    S.page = page;
    S.selBtn = null;
    var run = function () { render(); $('scroll').scrollTop = 0; };
    placeIndicator(true);
    document.querySelectorAll('.nav-item').forEach(function (b) {
      if (b.dataset.page === page) b.setAttribute('aria-current', 'page'); else b.removeAttribute('aria-current');
    });
    if (!document.startViewTransition || reduceMotion.matches) { run(); return; }
    root.dataset.nav = dir;
    document.startViewTransition(run).finished.finally(function () { delete root.dataset.nav; });
  }

  // ------------------------------------------------------------------ render
  function render() {
    // A macro recording must not outlive its editor: its key capture would swallow all typing.
    if (recording) recording.finish();
    syncNav();
    updateDeviceCard();
    updateHeader();
    var page = $('page');
    page.textContent = '';
    if (S.page === 'settings') { page.appendChild(pageSettings()); stagger(page); return; }
    if (S.unsupported) { page.appendChild(connectState(true)); return; }
    if (S.connected === null) { page.appendChild(skeleton()); return; }
    if (!S.connected) { page.appendChild(connectState(false)); return; }
    if (!cur()) { page.appendChild(skeleton()); return; }
    if (!pageAvailable(S.page)) S.page = 'dpi';
    var view = { dpi: pageDpi, buttons: pageButtons, lighting: pageLighting, profiles: pageProfiles }[S.page]();
    page.appendChild(view);
    stagger(page);
  }
  function stagger(page) {
    var cards = page.querySelectorAll('.card, .banner');
    if (root.dataset.nav) return; // the view transition already moves the page
    Motion.stagger(Array.prototype.slice.call(cards, 0, 8), function (el, i, delay) { return Motion.enter(el, { from: 'bottom', distance: 10, delay: delay, blur: 0 }); });
  }

  function skeleton() {
    var f = document.createDocumentFragment();
    f.appendChild(h('div', { class: 'skeleton', style: 'height: 220px' }));
    f.appendChild(h('div', { class: 'skeleton', style: 'height: 120px' }));
    return f;
  }

  function connectState(unsupported) {
    return h('div', { class: 'connect' },
      h('div', { class: 'pulse-mouse' }, (function () {
        var s = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
        s.setAttribute('viewBox', '0 0 24 24');
        var r = document.createElementNS('http://www.w3.org/2000/svg', 'rect');
        r.setAttribute('x', '6'); r.setAttribute('y', '3'); r.setAttribute('width', '12'); r.setAttribute('height', '18'); r.setAttribute('rx', '6');
        var l = document.createElementNS('http://www.w3.org/2000/svg', 'path'); l.setAttribute('d', 'M12 3v5');
        s.appendChild(r); s.appendChild(l);
        return s;
      })()),
      h('h2', { text: t(unsupported ? 'connect.unsupported.title' : 'connect.title') }),
      h('p', { text: unsupported ? t('connect.unsupported.body', { detail: S.unsupported }) : t('connect.body') }));
  }

  function banners() {
    var out = [];
    if (!S.cfg.welcomed) {
      var dismiss = h('button', { type: 'button', class: 'btn btn-sm', text: t('welcome.ok') });
      var b = h('div', { class: 'banner', role: 'note' }, icon('info'),
        h('div', { class: 'banner-text' }, h('p', { class: 'banner-title', text: t('welcome.title') }), h('p', { class: 'banner-body', text: t('welcome.body', { device: deviceName() }) })),
        dismiss);
      dismiss.addEventListener('click', function () {
        S.cfg.welcomed = true; saveConfig();
        Motion.exit(b, { to: 'top', remove: true });
      });
      out.push(b);
    }
    if (caps().vendor === 'razer') out.push(deviceCard());
    if (S.status && !S.status.onboard) {
      out.push(h('div', { class: 'banner warn', role: 'note' }, icon('warn'),
        h('div', { class: 'banner-text' }, h('p', { class: 'banner-title', text: t('hostmode.title') }), h('p', { class: 'banner-body', text: t('hostmode.body') }))));
    }
    return out;
  }

  // Razer: the mouse itself, with what LightMouse can and cannot set on it.
  function deviceCard() {
    var st = S.status || {};
    var art = MouseArt.build({ model: 'viper' });
    var b = st.battery;
    var facts = [
      [t('device.connection'), st.wired ? t('link.usb') : t('link.hyperspeed')],
      [t('device.battery'), b == null ? t('battery.unknown') : (st.charging ? t('battery.charging', { level: b }) : t('battery.level', { level: b }))],
      [t('device.firmware'), st.firmware || '—']
    ];
    return h('section', { class: 'card device-hero' },
      h('div', { class: 'device-hero-art' }, art.svg),
      h('div', { class: 'device-hero-text' },
        h('h2', { class: 'card-title', text: deviceName() }),
        h('dl', { class: 'device-facts' }, facts.map(function (f) { return [h('dt', { text: f[0] }), h('dd', { class: 'num', text: f[1] })]; })),
        h('p', { class: 'card-hint', text: t('razer.note') })));
  }

  // ------------------------------------------------------------------ DPI page
  // Piecewise scale: 100–4000 (where almost everyone plays) gets 62 % of the track, linear;
  // 4000–25600 shares the rest on a log scale.
  var KNEE = 4000, KNEE_POS = 0.62;
  function dpiMax() { return caps().dpi_max; }
  function dpiMin() { return caps().dpi_min; }
  function dpiToPos(v) {
    var lo = dpiMin();
    if (v <= KNEE) return KNEE_POS * (v - lo) / (KNEE - lo);
    return KNEE_POS + (1 - KNEE_POS) * Math.log(v / KNEE) / Math.log(dpiMax() / KNEE);
  }
  function posToDpi(p) {
    p = Math.min(1, Math.max(0, p));
    var lo = dpiMin();
    var v = p <= KNEE_POS ? lo + (p / KNEE_POS) * (KNEE - lo) : KNEE * Math.pow(dpiMax() / KNEE, (p - KNEE_POS) / (1 - KNEE_POS));
    return snapDpi(v);
  }
  function snapDpi(v) { var st = caps().dpi_step; v = Math.round(v / st) * st; return Math.max(dpiMin(), Math.min(dpiMax(), v)); }

  function pageDpi() {
    var p = cur();
    var f = document.createDocumentFragment();
    banners().forEach(function (b) { f.appendChild(b); });

    var card = h('section', { class: 'card' });
    card.appendChild(h('div', { class: 'card-head' }, h('div', {}, h('h2', { class: 'card-title', text: t('dpi.title') }), h('p', { class: 'card-hint', text: t('dpi.hint') }))));

    var wrap = h('div', { class: 'dpi-track-wrap' });
    var track = h('div', { class: 'dpi-track' });
    var fill = h('div', { class: 'dpi-fill' });
    track.appendChild(fill);
    [100, 1000, 2000, 3000, 4000, 8000, 16000].filter(function (v) { return v < dpiMax() * 0.8; }).concat([dpiMax()]).forEach(function (v) {
      var tk = h('span', { class: 'dpi-tick num', text: v >= 1000 ? I18n.number(v / 1000, { maximumFractionDigits: 1 }) + 'k' : String(v) });
      tk.style.left = dpiToPos(v) * 100 + '%';
      track.appendChild(tk);
    });
    var knobs = [];
    function paintFill() {
      var vals = p.dpi.slice();
      var lo = dpiToPos(Math.min.apply(null, vals)), hi = dpiToPos(Math.max.apply(null, vals));
      fill.style.left = lo * 100 + '%'; fill.style.width = (hi - lo) * 100 + '%';
    }
    p.dpi.forEach(function (v, i) {
      var k = h('button', { type: 'button', class: 'dpi-knob', role: 'slider', 'aria-valuemin': String(dpiMin()), 'aria-valuemax': String(dpiMax()), 'aria-valuenow': String(v), 'aria-label': t('dpi.stage', { n: i + 1 }) },
        h('span', { class: 'dpi-knob-label', text: String(v) }));
      k.style.left = dpiToPos(v) * 100 + '%';
      if (i === p.dpi_default) k.classList.add('default');
      if (i === p.dpi_shift && caps().vendor !== 'razer') k.classList.add('shift');
      if (i === S.selStage) k.classList.add('selected');
      var label = k.firstChild;
      function setVal(nv) {
        p.dpi[i] = nv;
        k.style.left = dpiToPos(nv) * 100 + '%';
        label.textContent = String(nv);
        k.setAttribute('aria-valuenow', String(nv));
        var input = card.querySelector('.stage-value[data-i="' + i + '"]');
        if (input) input.value = String(nv);
        paintFill();
      }
      k.addEventListener('pointerdown', function (e) {
        e.preventDefault();
        k.setPointerCapture(e.pointerId);
        k.classList.add('dragging');
        S.selStage = i;
        var r = track.getBoundingClientRect();
        function move(ev) {
          var x = (ev.clientX - r.left) / r.width;
          if (root.dir === 'rtl') x = 1 - x;
          setVal(posToDpi(x));
        }
        function up() {
          k.classList.remove('dragging');
          k.removeEventListener('pointermove', move);
          k.removeEventListener('pointerup', up);
          k.removeEventListener('pointercancel', up);
          commitDpi(p);
        }
        k.addEventListener('pointermove', move);
        k.addEventListener('pointerup', up);
        k.addEventListener('pointercancel', up);
      });
      k.addEventListener('keydown', function (e) {
        var step = e.shiftKey ? 500 : 50;
        if (e.key === 'ArrowRight' || e.key === 'ArrowUp') { e.preventDefault(); setVal(snapDpi(p.dpi[i] + step)); changed(); }
        if (e.key === 'ArrowLeft' || e.key === 'ArrowDown') { e.preventDefault(); setVal(snapDpi(p.dpi[i] - step)); changed(); }
      });
      k.addEventListener('blur', function () { if (!k.classList.contains('dragging')) sortIfNeeded(p); });
      knobs.push(k);
      track.appendChild(k);
    });
    paintFill();
    wrap.appendChild(track);
    card.appendChild(wrap);

    var stages = h('div', { class: 'stages' });
    p.dpi.forEach(function (v, i) {
      var input = h('input', { class: 'stage-value', inputmode: 'numeric', value: String(v), 'data-i': String(i), 'aria-label': t('dpi.stage', { n: i + 1 }) });
      input.addEventListener('change', function () {
        var n = parseInt(input.value.replace(/\D/g, ''), 10);
        if (!n) { input.value = String(p.dpi[i]); return; }
        p.dpi[i] = snapDpi(n);
        commitDpi(p);
      });
      input.addEventListener('keydown', function (e) { if (e.key === 'Enter') input.blur(); });
      var def = h('button', { type: 'button', class: 'tag-btn', 'aria-pressed': String(i === p.dpi_default), text: t('dpi.default') });
      def.addEventListener('click', function (e) { e.stopPropagation(); p.dpi_default = i; changed(); render(); });
      var sh = caps().vendor === 'razer' ? null : h('button', { type: 'button', class: 'tag-btn', 'aria-pressed': String(i === p.dpi_shift), text: '◆ ' + t('dpi.shift') });
      if (sh) sh.addEventListener('click', function (e) { e.stopPropagation(); p.dpi_shift = i; changed(); render(); });
      var rm = p.dpi.length > 1 ? h('button', { type: 'button', class: 'btn btn-ghost icon-btn stage-remove', 'aria-label': t('dpi.remove', { n: i + 1 }) }, icon('x')) : null;
      if (rm) rm.addEventListener('click', function (e) {
        e.stopPropagation();
        p.dpi.splice(i, 1);
        if (p.dpi_default >= i && p.dpi_default > 0) p.dpi_default--;
        if (p.dpi_shift >= i && p.dpi_shift > 0) p.dpi_shift--;
        S.selStage = null;
        changed(); render();
      });
      var st = h('div', { class: 'stage' + (i === S.selStage ? ' selected' : '') },
        h('div', { class: 'stage-top' }, h('span', { text: t('dpi.stage', { n: i + 1 }) }), h('span', { class: 'num', text: 'DPI' })),
        input, h('div', { class: 'stage-tags' }, def, sh), rm);
      st.addEventListener('click', function (e) {
        if (e.target === input) return;
        S.selStage = i;
        card.querySelectorAll('.stage').forEach(function (x, j) { x.classList.toggle('selected', j === i); });
        knobs.forEach(function (x, j) { x.classList.toggle('selected', j === i); });
      });
      stages.appendChild(st);
    });
    if (p.dpi.length < caps().stages) {
      var add = h('button', { type: 'button', class: 'stage-add' }, icon('plus'), h('span', { text: t('dpi.add') }));
      add.addEventListener('click', function () {
        var max = Math.max.apply(null, p.dpi);
        var nv = snapDpi(max >= dpiMax() / 2 ? max / 2 : max * 1.5);
        while (p.dpi.indexOf(nv) >= 0) nv = snapDpi(nv + 100);
        p.dpi.push(nv);
        sortIfNeeded(p, true);
        changed(); render();
      });
      stages.appendChild(add);
    }
    card.appendChild(stages);
    card.appendChild(h('div', { class: 'legend' },
      h('span', {}, h('i', { class: 'l-default' }), t('dpi.legend.default')),
      caps().vendor === 'razer' ? null : h('span', {}, h('i', { class: 'l-shift', text: '◆' }), t('dpi.legend.shift'))));
    f.appendChild(card);

    var rateSeg = segmented(caps().rates.map(function (r) { return { value: r, label: r >= 1000 ? I18n.number(r / 1000) + ' kHz' : r + ' Hz' }; }), p.rate, function (v) { p.rate = v; changed(); }, t('rate.title'));
    // Many rates (HyperPolling) get their own line instead of wrapping beside the text.
    var wide = caps().rates.length > 4;
    var rate = h('section', { class: 'card' + (wide ? ' controls' : '') },
      h('div', { class: 'card-head' },
        h('div', {}, h('h2', { class: 'card-title', text: t('rate.title') }), h('p', { class: 'card-hint', text: t('rate.hint') })),
        wide ? null : rateSeg),
      wide ? rateSeg : null);
    rate.querySelector('.card-head').style.marginBottom = '0';
    f.appendChild(rate);

    // Razer: the sleep timer. (Logitech's power-save time sits on the lighting page.)
    if (caps().vendor === 'razer') {
      var c = caps();
      var power = h('section', { class: 'card controls' },
        h('div', {}, h('h2', { class: 'card-title', text: t('power.title') }), h('p', { class: 'card-hint', text: t('power.hint') })),
        slider(t('power.sleep'), c.sleep_min, c.sleep_max, 30, Math.max(c.sleep_min, Math.min(c.sleep_max, p.sleep_s)), fmtDuration,
          function (v, live) { p.sleep_s = v; if (!live) changed(); }));
      f.appendChild(power);
    }
    return f;
  }

  // Keeps stages ascending (the DPI buttons step through them in order) and remaps the markers.
  function sortIfNeeded(p, silent) {
    var tagged = p.dpi.map(function (v, i) { return { v: v, d: i === p.dpi_default, s: i === p.dpi_shift, sel: i === S.selStage }; });
    var sorted = tagged.slice().sort(function (a, b) { return a.v - b.v; });
    var same = sorted.every(function (x, i) { return x === tagged[i]; });
    if (same) return false;
    p.dpi = sorted.map(function (x) { return x.v; });
    p.dpi_default = Math.max(0, sorted.findIndex(function (x) { return x.d; }));
    p.dpi_shift = Math.max(0, sorted.findIndex(function (x) { return x.s; }));
    var sel = sorted.findIndex(function (x) { return x.sel; });
    S.selStage = sel >= 0 ? sel : null;
    if (!silent) render();
    return true;
  }
  function commitDpi(p) {
    if (!sortIfNeeded(p)) render();
    changed();
  }

  // ------------------------------------------------------------------ bindings
  var FACTORY = {
    buttons: [{ kind: 'mouse', mask: 1 }, { kind: 'mouse', mask: 2 }, { kind: 'mouse', mask: 4 }, { kind: 'mouse', mask: 8 }, { kind: 'special', code: 0x0b },
      { kind: 'mouse', mask: 16 }, { kind: 'special', code: 1 }, { kind: 'special', code: 2 }, { kind: 'special', code: 0x0a }, { kind: 'special', code: 3 },
      { kind: 'special', code: 4 }, { kind: 'special', code: 0x10 }, { kind: 'special', code: 0x11 }],
    gshift: [{ kind: 'mouse', mask: 1 }, { kind: 'mouse', mask: 2 }, { kind: 'key', mods: 1, key: 0x17 }, { kind: 'mouse', mask: 8 }, { kind: 'none' },
      { kind: 'mouse', mask: 16 }, { kind: 'key', mods: 3, key: 0x2b }, { kind: 'key', mods: 1, key: 0x2b }, { kind: 'key', mods: 1, key: 0x27 },
      { kind: 'key', mods: 1, key: 0x1d }, { kind: 'key', mods: 1, key: 0x1b }, { kind: 'consumer', usage: 0xea }, { kind: 'consumer', usage: 0xe9 }]
  };
  function same(a, b) { return JSON.stringify(normalize(a)) === JSON.stringify(normalize(b)); }
  function normalize(b) { var c = Object.assign({}, b); if (c.kind === 'macro') { delete c.sector; } return c; }

  function bindingLabel(b) {
    switch (b.kind) {
      case 'none': return [t('bind.none')];
      case 'mouse': { var m = Keys.MOUSE.find(function (x) { return x.mask === b.mask; }); return [m ? t(m.key) : t('bind.mousemask', { mask: b.mask })]; }
      case 'special': { var s = Keys.SPECIAL.find(function (x) { return x.code === b.code; }); return [s ? t(s.key) : (b.code === 0 ? t('bind.nofunction') : t('bind.unknown'))]; }
      case 'consumer': { var c = Keys.CONSUMER.find(function (x) { return x.usage === b.usage; }); return [c ? t(c.key) : t('bind.consumer', { usage: '0x' + b.usage.toString(16) })]; }
      case 'key': {
        var cmd = null;
        Keys.COMMANDS.forEach(function (g) { g.items.forEach(function (it) { if (it.mods === b.mods && it.hid === b.key) cmd = it; }); });
        return Keys.comboParts(b.mods, b.key).map(function (x) { return { kbd: x }; }).concat(cmd ? [{ hint: t(cmd.key) }] : []);
      }
      case 'macro': return [t('bind.macro', { count: macroKeyCount(b) })];
      default: return [t('bind.unknown')];
    }
  }
  function macroKeyCount(b) { return (b.steps || []).filter(function (s) { return s.t === 'down'; }).length; }
  function renderLabel(parts) {
    var out = [];
    var kbds = parts.filter(function (p) { return p.kbd; });
    kbds.forEach(function (p, i) { if (i) out.push(h('span', { class: 'plus', text: '+' })); out.push(h('span', { class: 'kbd', text: p.kbd })); });
    parts.forEach(function (p) { if (typeof p === 'string') out.push(document.createTextNode(p)); });
    return out;
  }
  function plainLabel(b) {
    return bindingLabel(b).map(function (p) { return typeof p === 'string' ? p : (p.kbd || ''); }).filter(Boolean).join(' + ');
  }

  function btnInfo(i) { return MouseArt.BUTTONS.find(function (b) { return b.i === i; }); }
  function btnName(i) { return t(btnInfo(i).key); }

  // ------------------------------------------------------------------ buttons page
  var art = null;
  function pageButtons() {
    var p = cur();
    var layer = S.layer;
    var grid = h('div', { class: 'grid-2 grid-buttons' });

    var left = h('section', { class: 'card' });
    var bar = h('div', { class: 'layer-bar' },
      segmented([{ value: 'buttons', label: t('layer.base') }, { value: 'gshift', label: t('layer.gshift') }], layer, function (v) { S.layer = v; render(); }, t('layer.label')));
    left.appendChild(bar);
    left.appendChild(h('p', { class: 'card-hint', style: 'margin: 12px 0 8px', text: t(layer === 'gshift' ? 'layer.gshift.hint' : 'layer.base.hint') }));
    if (layer === 'gshift' && !p.buttons.some(function (b) { return b.kind === 'special' && b.code === 0x0b; })) {
      left.appendChild(h('div', { class: 'banner warn', style: 'margin-bottom: 10px' }, icon('warn'),
        h('div', { class: 'banner-text' }, h('p', { class: 'banner-body', text: t('layer.gshift.missing') }))));
    }
    art = MouseArt.build({
      interactive: true,
      onPick: function (i) { S.selBtn = i; S.tab = null; render(); },
      onHover: function (i, on) { var r = document.querySelector('.brow[data-i="' + i + '"]'); if (r) r.style.background = on ? 'var(--inset)' : ''; }
    });
    art.setLabels(function (b) { return t(b.key); });
    art.setLight(p.lighting);
    if (S.selBtn !== null) art.setActive(S.selBtn);
    left.appendChild(h('div', { class: 'mouse-stage' }, art.svg));
    grid.appendChild(left);

    var right = h('section', { class: 'card' });
    if (S.selBtn === null) right.appendChild(buttonList(p, layer));
    else right.appendChild(editor(p, layer, S.selBtn));
    grid.appendChild(right);
    return grid;
  }

  function buttonList(p, layer) {
    var list = h('div', { class: 'blist' });
    MouseArt.ORDER.forEach(function (i, n) {
      var b = p[layer][i];
      var info = btnInfo(i);
      var isDefault = same(b, FACTORY[layer][i]);
      var r = h('button', { type: 'button', class: 'brow', 'data-i': String(i) },
        h('span', { class: 'brow-num', text: String(n + 1) }),
        h('span', { class: 'brow-name' }, t(info.key), info.hint ? h('small', { text: info.hint }) : null),
        h('span', { class: 'brow-action' + (isDefault ? '' : ' changed') }, renderLabel(bindingLabel(b))));
      r.addEventListener('click', function () { S.selBtn = i; S.tab = null; render(); });
      r.addEventListener('mouseenter', function () { art && art.setActive(i); });
      r.addEventListener('mouseleave', function () { art && art.setActive(S.selBtn); });
      list.appendChild(r);
    });
    return list;
  }

  function tabFor(b) {
    if (b.kind === 'mouse') return 'mouse';
    if (b.kind === 'special') { var s = Keys.SPECIAL.find(function (x) { return x.code === b.code; }); return s && s.group === 'mouse' ? 'mouse' : 'functions'; }
    if (b.kind === 'consumer') return 'media';
    if (b.kind === 'key') return 'keys';
    if (b.kind === 'macro') return 'macro';
    return 'mouse';
  }

  function editor(p, layer, i) {
    var b = p[layer][i];
    var tab = S.tab || tabFor(b);
    var wrap = h('div', { class: 'editor' });
    var backBtn = h('button', { type: 'button', class: 'btn btn-ghost icon-btn', 'aria-label': t('common.back') }, icon('back'));
    backBtn.addEventListener('click', function () { S.selBtn = null; render(); });
    var reset = h('button', { type: 'button', class: 'btn btn-ghost btn-sm' }, icon('reset'), t('bind.reset'));
    reset.disabled = same(b, FACTORY[layer][i]);
    reset.addEventListener('click', function () { assign(p, layer, i, JSON.parse(JSON.stringify(FACTORY[layer][i]))); });
    wrap.appendChild(h('div', { class: 'editor-head' }, backBtn, h('h3', { text: btnName(i) }), reset));
    wrap.appendChild(h('div', { class: 'brow-action changed', style: 'justify-content: flex-start' }, h('span', { class: 'badge', text: t('bind.current') }), renderLabel(bindingLabel(b))));

    var tabs = ['mouse', 'functions', 'media', 'keys', 'macro'];
    var tabBar = h('div', { class: 'tabs', role: 'tablist' });
    var ink = h('span', { class: 'tab-ink', 'aria-hidden': 'true' });
    tabBar.appendChild(ink);
    var tabEls = tabs.map(function (k) {
      var el = h('button', { type: 'button', class: 'tab', role: 'tab', 'aria-selected': String(k === tab), text: t('tab.' + k) });
      el.addEventListener('click', function () { S.tab = k; render(); });
      tabBar.appendChild(el);
      return el;
    });
    requestAnimationFrame(function () {
      var a = tabEls[tabs.indexOf(tab)];
      if (a) { ink.style.width = a.offsetWidth + 'px'; ink.style.transform = 'translateX(' + a.offsetLeft + 'px)'; }
    });
    wrap.appendChild(tabBar);

    var body = h('div', { class: 'editor' });
    var opt = function (label, binding) {
      var el = h('button', { type: 'button', class: 'opt', 'aria-pressed': String(same(b, binding)) }, h('span', { text: label }));
      el.addEventListener('click', function () { assign(p, layer, i, binding); });
      return el;
    };
    if (tab === 'mouse') {
      body.appendChild(h('div', { class: 'options' },
        Keys.MOUSE.map(function (m) { return opt(t(m.key), { kind: 'mouse', mask: m.mask }); }),
        Keys.SPECIAL.filter(function (s) { return s.group === 'mouse'; }).map(function (s) { return opt(t(s.key), { kind: 'special', code: s.code }); }),
        opt(t('bind.none'), { kind: 'none' })));
    } else if (tab === 'functions') {
      body.appendChild(h('p', { class: 'group-title', text: t('group.dpi') }));
      body.appendChild(h('div', { class: 'options' }, Keys.SPECIAL.filter(function (s) { return s.group === 'dpi'; }).map(function (s) { return opt(t(s.key), { kind: 'special', code: s.code }); })));
      body.appendChild(h('p', { class: 'group-title', text: t('group.profile') }));
      body.appendChild(h('div', { class: 'options' }, Keys.SPECIAL.filter(function (s) { return s.group === 'profile'; }).map(function (s) { return opt(t(s.key), { kind: 'special', code: s.code }); })));
    } else if (tab === 'media') {
      body.appendChild(h('div', { class: 'options' }, Keys.CONSUMER.map(function (c) { return opt(t(c.key), { kind: 'consumer', usage: c.usage }); })));
    } else if (tab === 'keys') {
      body.appendChild(keyEditor(p, layer, i, b));
    } else if (tab === 'macro') {
      body.appendChild(macroEditor(p, layer, i, b));
    }
    wrap.appendChild(body);
    return wrap;
  }

  function assign(p, layer, i, binding) {
    var prev = p[layer][i];
    var apply = function () {
      p[layer][i] = binding;
      changed();
      render();
    };
    // Never let the left button lose its click without asking.
    if (layer === 'buttons' && i === 0 && !(binding.kind === 'mouse' && binding.mask === 1) && prev.kind === 'mouse' && prev.mask === 1) {
      confirmDialog({ title: t('guard.left.title'), body: t('guard.left.body'), ok: t('guard.left.ok'), danger: true }).then(function (ok) { if (ok) apply(); });
      return;
    }
    apply();
  }

  function keyEditor(p, layer, i, b) {
    var box = h('div', { class: 'editor' });
    var current = b.kind === 'key' ? { mods: b.mods, key: b.key } : { mods: 0, key: 0 };
    var rec = h('div', { class: 'recorder', tabindex: '0', role: 'textbox', 'aria-label': t('keys.record') });
    function paint(live) {
      rec.textContent = '';
      var m = live ? live.mods : current.mods, k = live ? live.key : current.key;
      if (!m && !k) { rec.appendChild(document.createTextNode(t('keys.record'))); return; }
      append(rec, renderLabel(Keys.comboParts(m, k).map(function (x) { return { kbd: x }; })));
    }
    paint();
    var held = 0;
    rec.addEventListener('keydown', function (e) {
      e.preventDefault(); e.stopPropagation();
      var bit = Keys.MOD_BITS[e.code];
      if (bit) { held |= bit; paint({ mods: held, key: 0 }); return; }
      var hid = Keys.CODE_TO_HID[e.code];
      if (!hid) return;
      var mods = (e.ctrlKey ? 1 : 0) | (e.shiftKey ? 2 : 0) | (e.altKey ? 4 : 0) | (e.metaKey ? 8 : 0);
      if (e.getModifierState && e.getModifierState('AltGraph')) mods = (mods & ~5) | 64;
      current = { mods: mods, key: hid };
      held = 0;
      assign(p, layer, i, { kind: 'key', mods: mods, key: hid });
    });
    rec.addEventListener('keyup', function (e) { var bit = Keys.MOD_BITS[e.code]; if (bit) { held &= ~bit; paint(held ? { mods: held, key: 0 } : null); } });
    rec.addEventListener('blur', function () { held = 0; paint(); });
    box.appendChild(rec);

    // modifier toggles + picker for keys the window cannot capture (Win, F13–F24 …)
    var mods = h('div', { class: 'mods' });
    [{ bit: 1, key: 'key.ctrl' }, { bit: 2, key: 'key.shift' }, { bit: 4, key: 'key.alt' }, { bit: 8, key: 'key.win' }].forEach(function (m) {
      var on = (current.mods & m.bit) !== 0;
      var tb = h('button', { type: 'button', class: 'tag-btn', 'aria-pressed': String(on), text: t(m.key) });
      tb.addEventListener('click', function () {
        var nm = current.mods ^ m.bit;
        if (!current.key) { current.mods = nm; tb.setAttribute('aria-pressed', String((nm & m.bit) !== 0)); paint(); return; }
        assign(p, layer, i, { kind: 'key', mods: nm, key: current.key });
      });
      mods.appendChild(tb);
    });
    box.appendChild(h('div', { class: 'layer-bar' }, h('span', { class: 'group-title', text: t('keys.modifiers') }), mods));

    var search = h('input', { class: 'search', placeholder: t('keys.search'), 'aria-label': t('keys.search') });
    var grid = h('div', { class: 'keygrid' });
    function fillGrid() {
      grid.textContent = '';
      var q = search.value.trim().toLowerCase();
      Keys.PICKER.forEach(function (hid) {
        var name = Keys.keyName(hid);
        if (q && name.toLowerCase().indexOf(q) < 0) return;
        var el = h('button', { type: 'button', class: 'opt', 'aria-pressed': String(current.key === hid), text: name });
        el.addEventListener('click', function () { assign(p, layer, i, { kind: 'key', mods: current.mods, key: hid }); });
        grid.appendChild(el);
      });
    }
    search.addEventListener('input', fillGrid);
    fillGrid();
    box.appendChild(search);
    box.appendChild(grid);

    Keys.COMMANDS.forEach(function (g) {
      box.appendChild(h('p', { class: 'group-title', text: t(g.group) }));
      box.appendChild(h('div', { class: 'options' }, g.items.map(function (it) {
        var bind = { kind: 'key', mods: it.mods, key: it.hid };
        var el = h('button', { type: 'button', class: 'opt', 'aria-pressed': String(same(b, bind)), title: plainLabel(bind) }, h('span', { text: t(it.key) }));
        el.addEventListener('click', function () { assign(p, layer, i, bind); });
        return el;
      })));
    });
    return box;
  }

  var MACRO_MAX = 84; // (255 - 2 CRC - 3 end) / 3 bytes per record
  var recording = null;
  function macroEditor(p, layer, i, b) {
    var box = h('div', { class: 'editor' });
    var steps = b.kind === 'macro' ? b.steps.slice() : [];
    box.appendChild(h('p', { class: 'card-hint', text: t('macro.hint') }));

    var list = h('div', { class: 'macro-steps', 'aria-live': 'polite' });
    function paint() {
      list.textContent = '';
      if (!steps.length) { list.appendChild(h('span', { class: 'capacity', text: t(recording ? 'macro.listening' : 'macro.empty') })); }
      steps.forEach(function (s, idx) {
        var label = s.t === 'delay' ? t('macro.delay', { ms: s.ms }) : (s.key ? Keys.keyName(s.key) : Keys.modNames(s.mods).join(' + '));
        var del = h('button', { type: 'button', 'aria-label': t('macro.removestep') }, icon('x'));
        del.addEventListener('click', function () { steps.splice(idx, 1); paint(); commit(); });
        list.appendChild(h('span', { class: 'mstep' + (s.t === 'delay' ? ' delay' : '') },
          s.t === 'delay' ? null : h('span', { class: 'arrow', text: s.t === 'down' ? '↓' : '↑' }), label, recording ? null : del));
      });
      cap.textContent = t('macro.capacity', { used: steps.length, max: MACRO_MAX });
    }
    var cap = h('span', { class: 'capacity' });
    function commit() {
      if (!steps.length) { if (b.kind === 'macro') assign(p, layer, i, { kind: 'none' }); return; }
      var sector = b.kind === 'macro' ? b.sector : 0;
      p[layer][i] = { kind: 'macro', sector: sector, steps: steps.slice() };
      b = p[layer][i];
      changed();
    }

    var recBtn = h('button', { type: 'button', class: 'btn btn-primary' });
    function paintRec() {
      recBtn.textContent = '';
      if (recording) { recBtn.appendChild(h('span', { class: 'rec-dot' })); recBtn.appendChild(document.createTextNode(t('macro.stop'))); }
      else { recBtn.appendChild(icon('rec')); recBtn.appendChild(document.createTextNode(t('macro.record'))); }
    }
    paintRec();
    recBtn.addEventListener('click', function () {
      if (recording) stop(); else start();
    });
    function start() {
      steps = [];
      var last = performance.now();
      var down = new Set();
      function push(step) {
        if (steps.length >= MACRO_MAX - 1) return;
        var now = performance.now();
        var gap = Math.round(now - last);
        last = now;
        if (steps.length) {
          var ms = S.recordDelays ? Math.min(65535, gap) : 20;
          if (ms > 0) steps.push({ t: 'delay', ms: ms });
        }
        steps.push(step);
        paint();
      }
      function kd(e) {
        e.preventDefault(); e.stopPropagation();
        if (e.repeat) return;
        var bit = Keys.MOD_BITS[e.code];
        var hid = Keys.CODE_TO_HID[e.code];
        if (!bit && !hid) return;
        down.add(e.code);
        push(bit ? { t: 'down', key: 0, mods: bit } : { t: 'down', key: hid, mods: 0 });
      }
      function ku(e) {
        e.preventDefault(); e.stopPropagation();
        if (!down.has(e.code)) return;
        down.delete(e.code);
        var bit = Keys.MOD_BITS[e.code];
        push(bit ? { t: 'up', key: 0, mods: bit } : { t: 'up', key: Keys.CODE_TO_HID[e.code], mods: 0 });
      }
      document.addEventListener('keydown', kd, true);
      document.addEventListener('keyup', ku, true);
      recording = { finish: function () { stop(); }, stop: function () {
        document.removeEventListener('keydown', kd, true);
        document.removeEventListener('keyup', ku, true);
        // Release anything still held so the mouse never leaves a key stuck down.
        down.forEach(function (code) {
          var bit = Keys.MOD_BITS[code];
          steps.push(bit ? { t: 'up', key: 0, mods: bit } : { t: 'up', key: Keys.CODE_TO_HID[code], mods: 0 });
        });
      } };
      paintRec(); paint();
      recBtn.focus();
    }
    function stop() {
      if (!recording) return;
      recording.stop();
      recording = null;
      paintRec(); paint();
      commit();
    }
    var clear = h('button', { type: 'button', class: 'btn btn-ghost' }, icon('trash'), t('macro.clear'));
    clear.addEventListener('click', function () { if (recording) stop(); steps = []; paint(); commit(); });
    var delays = toggle(S.recordDelays, function (v) { S.recordDelays = v; }, t('macro.delays'));
    box.appendChild(h('div', { class: 'layer-bar' }, h('div', { class: 'mods' }, recBtn, clear), h('label', { class: 'mods', style: 'align-items:center' }, h('span', { class: 'capacity', text: t('macro.delays') }), delays)));
    box.appendChild(list);
    box.appendChild(cap);
    paint();
    return box;
  }

  // ------------------------------------------------------------------ lighting page
  var SWATCHES = ['#38cdd8', '#ffffff', '#ff3b30', '#ff8a00', '#ffd60a', '#34c759', '#0a84ff', '#5e5ce6', '#bf5af2', '#ff2d92'];
  function pageLighting() {
    var p = cur();
    var L = p.lighting;
    var grid = h('div', { class: 'grid-2 grid-buttons' });
    var prev = h('section', { class: 'card' });
    var a = MouseArt.build({ interactive: false });
    a.setLight(L);
    prev.appendChild(h('div', { class: 'mouse-stage' }, a.svg));
    prev.appendChild(h('p', { class: 'card-hint', style: 'text-align:center; margin: 8px auto 0', text: t('light.onboard') }));
    grid.appendChild(prev);

    var ctl = h('section', { class: 'card controls' });
    ctl.appendChild(h('div', {}, h('h2', { class: 'card-title', text: t('light.effect') })));
    var effects = h('div', { class: 'effects', role: 'radiogroup', 'aria-label': t('light.effect') });
    ['off', 'static', 'breathe', 'cycle', 'factory'].forEach(function (eff) {
      var el = h('button', { type: 'button', class: 'effect', role: 'radio', 'aria-checked': String(L.effect === eff) },
        h('span', { class: 'effect-swatch sw-' + eff }), h('span', { text: t('light.' + eff) }));
      el.addEventListener('click', function () {
        if (L.effect === eff) return;
        L.effect = eff;
        Motion.press(el);
        changed();
        render();
      });
      effects.appendChild(el);
    });
    ctl.appendChild(effects);
    if (L.effect === 'custom') ctl.appendChild(h('p', { class: 'card-hint', text: t('light.custom') }));
    if (L.effect === 'factory') ctl.appendChild(h('p', { class: 'card-hint', text: t('light.factory.hint') }));

    if (L.effect === 'static' || L.effect === 'breathe') ctl.appendChild(colorPicker(L, function (live) { a.setLight(L); if (!live) changed(); }));
    if (L.effect === 'breathe' || L.effect === 'cycle') {
      ctl.appendChild(slider(t('light.speed'), 1000, 20000, 500, L.speed, function (v) { return I18n.number(v / 1000, { maximumFractionDigits: 1 }) + ' s'; },
        function (v, live) { L.speed = v; a.setLight(L); if (!live) changed(); }));
    }
    if (L.effect === 'static' || L.effect === 'breathe' || L.effect === 'cycle') {
      ctl.appendChild(slider(t('light.brightness'), 5, 100, 5, L.brightness, function (v) { return v + ' %'; },
        function (v, live) { L.brightness = v; a.setLight(L); if (!live) changed(); }));
    }
    grid.appendChild(ctl);

    // Power-save lighting: kept apart from the active effect, so the LEDs can go dark at rest.
    var c = caps();
    var idle = h('section', { class: 'card controls idle-card' });
    idle.appendChild(h('div', { class: 'card-head', style: 'margin-bottom: 0' },
      h('div', {}, h('h2', { class: 'card-title', text: t('light.idle.title') }), h('p', { class: 'card-hint', text: t('light.idle.hint') })),
      segmented(['off', 'factory', 'same'].map(function (v) { return { value: v, label: t('light.idle.' + v) }; }), p.idle_light,
        function (v) { p.idle_light = v; changed(); render(); }, t('light.idle.title'))));
    if (p.idle_light === 'custom') idle.appendChild(h('p', { class: 'card-hint', text: t('light.idle.custom') }));
    if (p.idle_light !== 'same') {
      idle.appendChild(slider(t('light.idle.after'), c.sleep_min, c.sleep_max, 10, Math.max(c.sleep_min, Math.min(c.sleep_max, p.sleep_s)), fmtDuration,
        function (v, live) { p.sleep_s = v; if (!live) changed(); }));
    }
    var f = document.createDocumentFragment();
    f.appendChild(grid);
    f.appendChild(idle);
    return f;
  }

  function slider(label, min, max, step, value, fmt, onChange) {
    var out = h('b', { class: 'num', text: fmt(value) });
    var r = h('input', { type: 'range', class: 'range', min: String(min), max: String(max), step: String(step), value: String(value), 'aria-label': label });
    function paint() { r.style.setProperty('--p', ((r.value - min) / (max - min)) * 100 + '%'); out.textContent = fmt(Number(r.value)); }
    paint();
    r.addEventListener('input', function () { paint(); onChange(Number(r.value), true); });
    r.addEventListener('change', function () { onChange(Number(r.value), false); });
    return h('div', {}, h('div', { class: 'field-label' }, h('span', { text: label }), out), r);
  }

  function hexToHsv(hex) {
    var n = parseInt(hex.slice(1), 16), r = (n >> 16 & 255) / 255, g = (n >> 8 & 255) / 255, b = (n & 255) / 255;
    var max = Math.max(r, g, b), min = Math.min(r, g, b), d = max - min, hh = 0;
    if (d) { if (max === r) hh = ((g - b) / d) % 6; else if (max === g) hh = (b - r) / d + 2; else hh = (r - g) / d + 4; hh *= 60; if (hh < 0) hh += 360; }
    return { h: hh, s: max ? d / max : 0, v: max };
  }
  function hsvToHex(c) {
    var f = function (n) { var k = (n + c.h / 60) % 6; return c.v - c.v * c.s * Math.max(0, Math.min(k, 4 - k, 1)); };
    return '#' + [f(5), f(3), f(1)].map(function (x) { return Math.round(x * 255).toString(16).padStart(2, '0'); }).join('');
  }
  function colorPicker(L, onChange) {
    var hsv = hexToHsv(L.color || '#38cdd8');
    var sv = h('div', { class: 'sv', role: 'slider', 'aria-label': t('light.color'), tabindex: '0' });
    var svDot = h('span', { class: 'sv-dot' });
    sv.appendChild(svDot);
    var hue = h('div', { class: 'hue', role: 'slider', 'aria-label': t('light.hue'), tabindex: '0' });
    var hueDot = h('span', { class: 'hue-dot' });
    hue.appendChild(hueDot);
    var hex = h('input', { class: 'hex', value: (L.color || '').toUpperCase(), 'aria-label': 'HEX', maxlength: '7' });
    var sw = h('div', { class: 'swatches' });
    function paint() {
      sv.style.background = 'hsl(' + hsv.h + ' 100% 50%)';
      svDot.style.left = hsv.s * 100 + '%'; svDot.style.top = (1 - hsv.v) * 100 + '%';
      hueDot.style.left = (hsv.h / 360) * 100 + '%';
      svDot.style.background = L.color; hueDot.style.background = 'hsl(' + hsv.h + ' 100% 50%)';
      if (document.activeElement !== hex) hex.value = L.color.toUpperCase();
      sw.querySelectorAll('.swatch').forEach(function (s) { s.setAttribute('aria-pressed', String(s.dataset.c === L.color.toLowerCase())); });
    }
    function set(live) { L.color = hsvToHex(hsv); paint(); onChange(live); }
    function drag(el, fn) {
      el.addEventListener('pointerdown', function (e) {
        el.setPointerCapture(e.pointerId);
        var r = el.getBoundingClientRect();
        var mv = function (ev) { fn(Math.min(1, Math.max(0, (ev.clientX - r.left) / r.width)), Math.min(1, Math.max(0, (ev.clientY - r.top) / r.height))); set(true); };
        var up = function () { el.removeEventListener('pointermove', mv); el.removeEventListener('pointerup', up); set(false); };
        mv(e);
        el.addEventListener('pointermove', mv);
        el.addEventListener('pointerup', up);
      });
    }
    drag(sv, function (x, y) { hsv.s = x; hsv.v = 1 - y; });
    drag(hue, function (x) { hsv.h = x * 360; });
    sv.addEventListener('keydown', function (e) {
      var d = { ArrowLeft: [-0.05, 0], ArrowRight: [0.05, 0], ArrowUp: [0, 0.05], ArrowDown: [0, -0.05] }[e.key];
      if (!d) return; e.preventDefault();
      hsv.s = Math.min(1, Math.max(0, hsv.s + d[0])); hsv.v = Math.min(1, Math.max(0, hsv.v + d[1])); set(false);
    });
    hue.addEventListener('keydown', function (e) {
      var d = { ArrowLeft: -10, ArrowRight: 10, ArrowUp: 10, ArrowDown: -10 }[e.key];
      if (!d) return; e.preventDefault(); hsv.h = (hsv.h + d + 360) % 360; set(false);
    });
    hex.addEventListener('change', function () {
      var v = hex.value.trim(); if (v[0] !== '#') v = '#' + v;
      if (/^#[0-9a-f]{6}$/i.test(v)) { hsv = hexToHsv(v.toLowerCase()); L.color = v.toLowerCase(); paint(); onChange(false); } else paint();
    });
    SWATCHES.forEach(function (c) {
      var s = h('button', { type: 'button', class: 'swatch', 'data-c': c, 'aria-label': c, 'aria-pressed': 'false' });
      s.style.background = c;
      s.addEventListener('click', function () { hsv = hexToHsv(c); L.color = c; paint(); onChange(false); Motion.press(s); });
      sw.appendChild(s);
    });
    sw.appendChild(hex);
    requestAnimationFrame(paint);
    return h('div', { class: 'picker' }, h('div', { class: 'field-label' }, h('span', { text: t('light.color') })), sv, hue, sw);
  }

  // ------------------------------------------------------------------ profiles page
  function pageProfiles() {
    var f = document.createDocumentFragment();
    var card = h('section', { class: 'card' },
      h('div', { class: 'card-head' }, h('div', {}, h('h2', { class: 'card-title', text: t('profiles.title') }), h('p', { class: 'card-hint', text: t('profiles.hint') }))));
    var list = h('div', { class: 'plist' });
    S.profiles.forEach(function (p, idx) {
      var name = h('input', { class: 'pname-input', value: p.name, placeholder: t('profile.n', { n: idx + 1 }), maxlength: '23', 'aria-label': t('profiles.name', { n: idx + 1 }) });
      name.addEventListener('change', function () {
        p.name = name.value.trim().slice(0, 23);
        changed(true, p.sector);
        updateHeader();
      });
      name.addEventListener('keydown', function (e) { if (e.key === 'Enter') name.blur(); });
      var meta = h('div', { class: 'pmeta' },
        p.active ? h('span', { class: 'badge accent', text: t('profile.active') }) : null,
        p.sector === S.editing ? h('span', { class: 'badge', text: t('profile.editingbadge') }) : null,
        h('span', { class: 'num', text: t('profiles.summary', { dpi: I18n.number(p.dpi[p.dpi_default] || p.dpi[0]), rate: p.rate }) }));
      var actions = h('div', { class: 'pactions' });
      if (p.sector !== S.editing) {
        var edit = h('button', { type: 'button', class: 'btn btn-sm', text: t('profiles.edit') });
        edit.addEventListener('click', function () { S.editing = p.sector; navigate('dpi'); });
        actions.appendChild(edit);
      }
      if (p.enabled && !p.active) {
        var act = h('button', { type: 'button', class: 'btn btn-sm btn-ghost', text: t('profiles.activate') });
        act.addEventListener('click', function () { selectProfile(p.sector, true); });
        actions.appendChild(act);
      }
      actions.appendChild(toggle(p.enabled, function (v) {
        lm.call('set_enabled', { sector: p.sector, enabled: v }).then(function (ps) { S.profiles = ps; render(); toast(t(v ? 'profiles.enabled' : 'profiles.disabled')); })
          .catch(function (e) { toast(errorText(e), true); render(); });
      }, t('profiles.toggle', { n: idx + 1 })));
      var more = h('button', { type: 'button', class: 'btn btn-ghost icon-btn', 'aria-label': t('common.more'), 'aria-haspopup': 'menu' }, icon('more', 'dots'));
      more.addEventListener('click', function () {
        openMenu(more, [{ label: t('profiles.reset'), onPick: function () {
          confirmDialog({ title: t('profiles.reset.title', { name: profileName(p) }), body: t('profiles.reset.body'), ok: t('profiles.reset.ok'), danger: true }).then(function (ok) {
            if (!ok) return;
            lm.call('reset_profile', { sector: p.sector }).then(function (ps) { S.profiles = ps; render(); toast(t('profiles.reset.done')); })
              .catch(function (e) { toast(errorText(e), true); });
          });
        } }]);
      });
      actions.appendChild(more);
      list.appendChild(h('div', { class: 'pcard' + (p.active ? ' active' : '') + (p.enabled ? '' : ' disabled') + (p.sector === S.editing ? ' editing' : '') },
        h('div', { class: 'pnum', text: String(idx + 1) }), h('div', { class: 'pmain' }, name, meta), actions));
    });
    card.appendChild(list);
    f.appendChild(card);
    f.appendChild(rulesCard());
    return f;
  }

  function rulesCard() {
    var c = S.cfg;
    var card = h('section', { class: 'card' });
    card.appendChild(h('div', { class: 'card-head' },
      h('div', {}, h('h2', { class: 'card-title', text: t('rules.title') }), h('p', { class: 'card-hint', text: t('rules.hint') })),
      toggle(c.auto_switch && c.tray, function (v) { c.auto_switch = v; if (v && !c.tray) c.tray = true; saveConfig().then(render); }, t('rules.title'))));
    if (!c.tray) {
      card.appendChild(h('div', { class: 'banner warn' }, icon('info'), h('div', { class: 'banner-text' }, h('p', { class: 'banner-body', text: t('rules.needtray') }))));
      return card;
    }
    var enabled = S.profiles.filter(function (p) { return p.enabled; });
    var rules = h('div', { class: 'rules' });
    if (!c.rules.length) rules.appendChild(h('div', { class: 'empty', text: t('rules.empty') }));
    c.rules.forEach(function (r, idx) {
      var p = S.profiles.find(function (x) { return x.sector === r.profile; });
      var sel = h('button', { type: 'button', class: 'select', 'aria-haspopup': 'menu' }, h('span', { text: p ? profileIndex(p) + ' · ' + profileName(p) : '—' }), (function () { var s = icon('back'); s.setAttribute('class', 'chev'); s.style.transform = 'rotate(-90deg)'; return s; })());
      sel.addEventListener('click', function () {
        openMenu(sel, enabled.map(function (q) { return { label: profileIndex(q) + ' · ' + profileName(q), checked: q.sector === r.profile, onPick: function () { r.profile = q.sector; saveConfig().then(render); } }; }));
      });
      var rm = h('button', { type: 'button', class: 'btn btn-ghost icon-btn', 'aria-label': t('rules.remove', { exe: r.exe }) }, icon('x'));
      rm.addEventListener('click', function () { c.rules.splice(idx, 1); saveConfig().then(render); });
      rules.appendChild(h('div', { class: 'rule' }, h('span', { class: 'rule-exe', text: r.exe }), sel, rm));
    });
    card.appendChild(rules);
    var add = h('button', { type: 'button', class: 'btn', style: 'margin-top: 12px' }, icon('plus'), t('rules.add'));
    add.addEventListener('click', function () {
      lm.call('running_apps').then(function (apps) {
        var target = (enabled.find(function (p) { return !p.active; }) || enabled[0] || {}).sector || 1;
        var addRule = function (exe) {
          exe = exe.toLowerCase();
          if (!/\.exe$/.test(exe)) exe += '.exe';
          if (c.rules.some(function (r) { return r.exe === exe; })) return;
          c.rules.push({ exe: exe, profile: target });
          saveConfig().then(render);
        };
        var items = apps.filter(function (a) { return !c.rules.some(function (r) { return r.exe === a.exe; }); })
          .map(function (a) { return { label: a.exe, sub: a.title, onPick: function () { addRule(a.exe); } }; });
        if (items.length) items.unshift({ heading: t('rules.running') });
        openMenu(add, items, { input: { placeholder: t('rules.manual'), onSubmit: addRule } });
      });
    });
    card.appendChild(add);
    var fb = S.profiles.find(function (x) { return x.sector === c.fallback_profile; });
    var fbSel = h('button', { type: 'button', class: 'select', 'aria-haspopup': 'menu' }, h('span', { text: fb ? profileIndex(fb) + ' · ' + profileName(fb) : t('rules.fallback.none') }));
    fbSel.addEventListener('click', function () {
      var items = [{ label: t('rules.fallback.none'), checked: c.fallback_profile === 0, onPick: function () { c.fallback_profile = 0; saveConfig().then(render); } }];
      enabled.forEach(function (q) { items.push({ label: profileIndex(q) + ' · ' + profileName(q), checked: q.sector === c.fallback_profile, onPick: function () { c.fallback_profile = q.sector; saveConfig().then(render); } }); });
      openMenu(fbSel, items);
    });
    card.appendChild(h('div', { class: 'rows', style: 'margin-top: 18px' }, row(t('rules.fallback'), t('rules.fallback.hint'), fbSel)));
    return card;
  }

  // ------------------------------------------------------------------ settings page
  function saveConfig() {
    return lm.call('set_config', S.cfg).then(function (c) { S.cfg = c; }).catch(function (e) { toast(errorText(e), true); });
  }

  // Two small previews of the tray icon; both show the level without digits.
  function trayIconPicker(c) {
    var level = S.status && S.status.battery != null ? S.status.battery : 70;
    var NS = 'http://www.w3.org/2000/svg';
    function el(tag, attrs) { var n = document.createElementNS(NS, tag); Object.keys(attrs).forEach(function (k) { n.setAttribute(k, attrs[k]); }); return n; }
    function preview(kind) {
      var s = el('svg', { viewBox: '0 0 24 24', class: 'tray-preview', 'aria-hidden': 'true' });
      if (kind === 'battery') {
        // Same layout as the tray: battery on top, small mouse badge below on the left.
        s.appendChild(el('rect', { x: '2', y: '3', width: '18', height: '11', rx: '2.5', class: 'tp-line' }));
        s.appendChild(el('rect', { x: '20.5', y: '6.5', width: '1.8', height: '4', rx: '0.9', class: 'tp-fill' }));
        s.appendChild(el('rect', { x: '4', y: '5', width: String(Math.max(1.2, 14 * level / 100)), height: '7', rx: '1', class: 'tp-fill' }));
        s.appendChild(el('rect', { x: '3', y: '15', width: '5', height: '8', rx: '2.5', class: 'tp-line tp-badge' }));
      } else {
        s.appendChild(el('rect', { x: '6.5', y: '2', width: '11', height: '20', rx: '5.5', class: 'tp-line' }));
        s.appendChild(el('path', { d: 'M12 2.5v5', class: 'tp-line' }));
        var hgt = 14 * level / 100;
        s.appendChild(el('rect', { x: '8.5', y: String(20 - hgt), width: '7', height: String(hgt), rx: '2', class: 'tp-fill' }));
      }
      return s;
    }
    var wrap = h('div', { class: 'tray-pick', role: 'radiogroup', 'aria-label': t('settings.trayicon') });
    ['battery', 'mouse'].forEach(function (kind) {
      var b = h('button', { type: 'button', class: 'tray-opt', role: 'radio', 'aria-checked': String(c.tray_icon === kind), disabled: !c.tray },
        preview(kind), h('span', { text: t('trayicon.' + kind) }));
      b.addEventListener('click', function () {
        if (c.tray_icon === kind) return;
        c.tray_icon = kind;
        wrap.querySelectorAll('.tray-opt').forEach(function (x) { x.setAttribute('aria-checked', String(x === b)); });
        Motion.press(b);
        saveConfig();
      });
      wrap.appendChild(b);
    });
    return wrap;
  }

  function pageSettings() {
    var c = S.cfg;
    var f = document.createDocumentFragment();
    var look = h('section', { class: 'card' }, h('div', { class: 'card-head' }, h('div', {}, h('h2', { class: 'card-title', text: t('settings.appearance') }))));
    var themeSeg = segmented([
      { value: 'system', label: t('theme.system') }, { value: 'light', label: t('theme.light') }, { value: 'dark', label: t('theme.dark') }
    ], c.theme, function (v, e, btn) { c.theme = v; applyTheme(v, originOf(btn)); saveConfig(); }, t('settings.theme'));
    var langBtn = h('button', { class: 'lang-trigger', id: 'lang-trigger', type: 'button', 'aria-haspopup': 'dialog', 'aria-expanded': 'false' },
      h('span', { 'data-lang-current': '' }), (function () {
        var s = document.createElementNS('http://www.w3.org/2000/svg', 'svg'); s.setAttribute('class', 'lang-chevron'); s.setAttribute('viewBox', '0 0 20 20'); s.setAttribute('aria-hidden', 'true');
        var pth = document.createElementNS('http://www.w3.org/2000/svg', 'path'); pth.setAttribute('d', 'M5 8l5 5 5-5'); s.appendChild(pth); return s;
      })());
    look.appendChild(h('div', { class: 'rows' },
      row(t('settings.theme'), t('settings.theme.hint'), themeSeg),
      row(t('settings.language'), t('settings.language.hint'), langBtn)));
    f.appendChild(look);
    requestAnimationFrame(function () { initLanguagePicker(langBtn); });

    var bg = h('section', { class: 'card' }, h('div', { class: 'card-head' }, h('div', {}, h('h2', { class: 'card-title', text: t('settings.background') }), h('p', { class: 'card-hint', text: t('settings.background.hint') }))));
    bg.appendChild(h('div', { class: 'rows' },
      row(t('settings.tray'), t('settings.tray.hint'), toggle(c.tray, function (v) { c.tray = v; if (!v) c.autostart = false; saveConfig().then(render); }, t('settings.tray'))),
      row(t('settings.autostart'), t('settings.autostart.hint'), toggle(c.autostart && c.tray, function (v) { c.autostart = v; saveConfig(); }, t('settings.autostart'), !c.tray)),
      row(t('settings.battery'), t('settings.battery.hint'), toggle(c.battery_warn, function (v) { c.battery_warn = v; saveConfig(); }, t('settings.battery'), !c.tray)),
      row(t('settings.trayicon'), t('settings.trayicon.hint'), trayIconPicker(c)),
      row(t('settings.headset'), S.headset ? t('settings.headset.hint', { name: S.headset.name }) : t('settings.headset.none'),
        toggle(c.headset && c.tray, function (v) { c.headset = v; saveConfig(); }, t('settings.headset'), !c.tray))));
    f.appendChild(bg);

    var ghub = h('button', { type: 'button', class: 'btn' }, icon('ext'), t('ghub.open'));
    ghub.addEventListener('click', function () { lm.call('open_url', { url: 'ms-settings:appsfeatures' }); });
    f.appendChild(h('section', { class: 'card' },
      h('div', { class: 'card-head' }, h('div', {}, h('h2', { class: 'card-title', text: t('ghub.title') }), h('p', { class: 'card-hint', text: t('ghub.body') })), ghub)));

    var link = function (label, url) { var b = h('button', { type: 'button', class: 'link', text: label }); b.addEventListener('click', function () { lm.call('open_url', { url: url }); }); return b; };
    f.appendChild(h('section', { class: 'card' },
      h('div', { class: 'card-head' }, h('div', {}, h('h2', { class: 'card-title', text: t('about.title') }))),
      h('div', { class: 'about' },
        h('span', { text: t('about.version', { version: S.version }) }),
        S.mode ? h('span', { text: t('about.mode.' + S.mode) }) : null,
        h('span', { text: t('about.license') }),
        h('span', {}, t('about.credits'), ' ', link('OpenMouse', 'https://github.com/OpenMouse-Project/openmouse'), ' · ', link('libratbag', 'https://github.com/libratbag/libratbag')),
        h('span', { text: t('about.trademark') }))));
    return f;
  }

  // ------------------------------------------------------------------ events from Rust
  lm.on('connection', function (ok) {
    S.present = ok;
    if (ok) { S.unsupported = null; loadAll(); }
    else { S.connected = false; render(); }
  });
  lm.on('unsupported', function (detail) { S.unsupported = detail || null; render(); });
  lm.on('link', function (awake) {
    S.link = awake; updateDeviceCard();
    if (awake) lm.call('status').then(function (st) { S.status = st; updateDeviceCard(); }).catch(function () {});
  });
  lm.on('battery', function (b) { if (S.status) { S.status.battery = b.level; S.status.charging = b.charging; updateDeviceCard(); } });
  lm.on('profile', function (sector) {
    if (!S.profiles.some(function (p) { return p.sector === sector; })) return;
    var followed = S.editing === activeSector();
    S.profiles.forEach(function (p) { p.active = p.sector === sector; });
    if (followed) S.editing = sector;
    render();
  });

  // ------------------------------------------------------------------ start
  lm.call('init').then(function (init) {
    S.cfg = init.config; S.version = init.version; S.mode = init.mode || '';
    try { localStorage.setItem('lang', S.cfg.lang || 'system'); } catch (e) {}
    I18n.init({ language: S.cfg.lang || 'system' });
    I18n.onChange(function () {
      var pref = I18n.preference();
      if (pref !== S.cfg.lang) { S.cfg.lang = pref; saveConfig(); }
      render();
    });
    applyTheme(S.cfg.theme || 'system');
    syncChrome();
    document.querySelector('.nav-item[data-page="dpi"]').setAttribute('aria-current', 'page');
    I18n.apply();
    placeIndicator(false);
    render();
    requestAnimationFrame(function () { lm.call('ready'); });
    pollHeadset();
    return loadAll();
  });
  addEventListener('resize', function () { placeIndicator(false); });
  // Another tool (or the tray) may have changed the mouse while the window was in the background.
  addEventListener('focus', function () {
    if (!S.connected || saving || dirty.size || recording) return;
    if (document.activeElement && /INPUT|TEXTAREA/.test(document.activeElement.tagName)) return;
    reloadProfiles().then(render).catch(function () {});
  });

  // ------------------------------------------------------------------ browser preview (no WebView2 host)
  function mockTransport() {
    var factory = function (sector, name, active, enabled) {
      return { sector: sector, enabled: enabled, active: active, name: name, rate: 1000, dpi: [800, 1200, 1600, 2400, 3200], dpi_default: 2, dpi_shift: 0,
        buttons: JSON.parse(JSON.stringify(FACTORY.buttons)), gshift: JSON.parse(JSON.stringify(FACTORY.gshift)),
        lighting: { effect: 'factory', color: '#38cdd8', speed: 4000, brightness: 100 }, idle_light: 'off', sleep_s: 60 };
    };
    var profiles = null;
    var razer = /razer/.test(location.search);
    function ensure() {
      if (profiles) return;
      if (razer) {
        profiles = [{ sector: 1, enabled: true, active: true, name: '', rate: 1000, dpi: [400, 800, 1600, 3200, 6400], dpi_default: 1, dpi_shift: 0,
          buttons: [], gshift: [], lighting: { effect: 'off', color: '#38cdd8', speed: 4000, brightness: 100 }, idle_light: 'off', sleep_s: 300 }];
        return;
      }
      profiles = [factory(1, '', true, true), factory(2, 'Valorant', false, true), factory(3, '', false, false), factory(4, '', false, false), factory(5, '', false, false)];
      profiles[0].buttons[9] = { kind: 'key', mods: 0, key: 0x6f };
      profiles[0].buttons[10] = { kind: 'key', mods: 0, key: 0x6e };
    }
    var cfg = null;
    var handlers = {
      init: function () { return { config: cfg || S.cfg, version: '1.2.0', mode: 'installed' }; },
      status: function () {
        if (razer) return { name: 'Razer Viper V3 Pro', wired: false, battery: 64, charging: false, firmware: 'v1.3', onboard: true, current: 1, dpi_now: 800,
          caps: { vendor: 'razer', profiles: false, buttons: false, lighting: false, dpi_min: 100, dpi_max: 35000, dpi_step: 50, stages: 5, rates: [125, 250, 500, 1000, 2000, 4000, 8000], sleep_min: 60, sleep_max: 900 } };
        return { name: 'G502 X PLUS', wired: false, battery: 75, charging: false, firmware: 'MPM 27.00.0016', onboard: true, current: 1, dpi_now: 1600, caps: DEFAULT_CAPS };
      },
      profiles: function () { return JSON.parse(JSON.stringify(profiles)); },
      save_profile: function (a) { var i = profiles.findIndex(function (p) { return p.sector === a.profile.sector; }); profiles[i] = JSON.parse(JSON.stringify(a.profile)); return a.profile; },
      set_current: function (a) { profiles.forEach(function (p) { p.active = p.sector === a.sector; }); return a.sector; },
      set_enabled: function (a) { profiles.find(function (p) { return p.sector === a.sector; }).enabled = a.enabled; return JSON.parse(JSON.stringify(profiles)); },
      reset_profile: function () { return JSON.parse(JSON.stringify(profiles)); },
      set_config: function (a) { cfg = a; return a; },
      running_apps: function () { return [{ exe: 'valorant.exe', title: 'VALORANT' }, { exe: 'chrome.exe', title: 'Google Chrome' }, { exe: 'code.exe', title: 'Visual Studio Code' }]; },
      headset: function () { return { name: 'Attack Shark L90', connected: true, battery: 85, millivolts: 3796 }; },
      chrome: function () { return null; }, ready: function () { return null; }, open_url: function () { return null; }
    };
    return function (s) {
      var m = JSON.parse(s);
      setTimeout(function () {
        ensure();
        var fn = handlers[m.cmd];
        if (fn) lm.reply(m.id, true, fn(m.args)); else lm.reply(m.id, false, 'unknown');
      }, 60);
    };
  }
})();
