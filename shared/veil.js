// Hide anything (Ctrl+Shift+H): point at a thing and it goes, on this site, for good.
// The pattern rule is Search's Curtain.swift (MIT, Office Commun); the rest is this port's.
(function () {
  if (window.__searchVeil) return;
  var live = false, box = null, tag = null, target = null, all = false;
  function post(m) {
    var s = JSON.stringify(m);
    if (window.__searchPost) window.__searchPost('searchVeil', s);
    else window.webkit.messageHandlers.searchVeil.postMessage(s);
  }
  function steady(c) {
    return /^[a-zA-Z][\w-]{2,29}$/.test(c) && !/\d{3,}/.test(c) &&
           !/^(css|sc|jsx|emotion|svelte|styles?)-/.test(c);
  }
  function classes(el) {
    return (typeof el.className === 'string' ? el.className.trim().split(/\s+/) : []).filter(steady);
  }
  // Every element like this one: its kind and every steady class it has.
  function pattern(el) {
    var c = classes(el).slice(0, 6);
    return c.length ? el.tagName.toLowerCase() + '.' + c.map(CSS.escape).join('.') : '';
  }
  function ownId(el) {
    return el.id && /^[a-zA-Z][\w-]*$/.test(el.id) && !/\d{4,}/.test(el.id) ? '#' + CSS.escape(el.id) : '';
  }
  // This one: its own id, else the path to it from the nearest thing with one.
  function selectorFor(el) {
    if (ownId(el)) return ownId(el);
    var parts = [];
    for (var e = el; e && e.nodeType === 1 && e !== document.documentElement; e = e.parentElement) {
      if (e !== el && ownId(e)) { parts.unshift(ownId(e)); break; }
      if (e === document.body) { parts.unshift('body'); break; }
      var part = e.tagName.toLowerCase() + classes(e).slice(0, 2).map(function (c) { return '.' + CSS.escape(c); }).join('');
      var p = e.parentElement;
      if (p) {
        var same = Array.prototype.filter.call(p.children, function (s) { return s.tagName === e.tagName; });
        if (same.length > 1) part += ':nth-of-type(' + (same.indexOf(e) + 1) + ')';
      }
      parts.unshift(part);
    }
    var sel = parts.join(' > ');
    try { if (document.querySelectorAll(sel).length !== 1) return ''; } catch (x) { return ''; }
    return sel;
  }
  function name(el) {
    var said = el.getAttribute('aria-label') || el.getAttribute('alt') || el.getAttribute('title') ||
      (el.textContent || '').replace(/\s+/g, ' ').trim();
    return said ? said.slice(0, 48) : el.tagName.toLowerCase();
  }
  function chrome() {
    if (box) return;
    box = document.createElement('div');
    box.style.cssText = 'position:fixed;pointer-events:none;z-index:2147483647;border:2px solid rgba(23,23,23,.9);' +
      'background:rgba(23,23,23,.08);border-radius:4px;display:none;box-shadow:0 0 0 1px rgba(255,255,255,.8)';
    tag = document.createElement('div');
    tag.style.cssText = 'position:absolute;left:-2px;top:-24px;background:rgba(23,23,23,.9);color:#fff;' +
      'font:500 11px/20px system-ui,sans-serif;padding:0 7px;border-radius:4px;white-space:nowrap';
    box.appendChild(tag);
    document.documentElement.appendChild(box);
  }
  function place(el) {
    if (!el || !box) return;
    var r = el.getBoundingClientRect();
    box.style.display = 'block';
    box.style.left = r.left + 'px'; box.style.top = r.top + 'px';
    box.style.width = r.width + 'px'; box.style.height = r.height + 'px';
    var n = all && pattern(el) ? document.querySelectorAll(pattern(el)).length : 0;
    tag.textContent = all ? (n > 1 ? 'All like this (' + n + ')' : 'Nothing else like this') : name(el);
  }
  function onMove(e) {
    var el = document.elementFromPoint(e.clientX, e.clientY);
    if (!el || el === box || el === document.documentElement || el === document.body) return;
    target = el; place(el);
  }
  function onKey(e) {
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); off(); return; }
    if (e.key === 'Alt') { all = e.type === 'keydown'; place(target); }
    if (e.type === 'keydown' && e.key === 'ArrowUp' && target && target.parentElement &&
        target.parentElement !== document.body) { e.preventDefault(); target = target.parentElement; place(target); }
  }
  function swallow(e) { e.preventDefault(); e.stopPropagation(); }
  function onClick(e) {
    swallow(e);
    if (!target) return;
    var el = target, every = all || e.altKey;
    var sel = every ? pattern(el) : selectorFor(el);
    if (!sel) { post({ trouble: every ? 'nothing else here looks like it' : 'it has no name of its own on this page' }); return; }
    post({ selector: sel, label: every ? 'All like “' + name(el) + '”' : name(el) });
    try { document.querySelectorAll(sel).forEach(function (x) { x.style.setProperty('display', 'none', 'important'); }); } catch (x) {}
    target = null; box.style.display = 'none';
  }
  var kinds = ['mousedown', 'mouseup', 'pointerdown', 'pointerup', 'dblclick', 'contextmenu'];
  function on() {
    if (live) return;
    live = true; chrome();
    document.documentElement.style.cursor = 'crosshair';
    document.addEventListener('mousemove', onMove, true);
    document.addEventListener('keydown', onKey, true);
    document.addEventListener('keyup', onKey, true);
    document.addEventListener('click', onClick, true);
    kinds.forEach(function (k) { document.addEventListener(k, swallow, true); });
    window.addEventListener('pagehide', off);
  }
  function off() {
    if (!live) return;
    live = false; all = false; target = null;
    if (box) box.style.display = 'none';
    document.documentElement.style.cursor = '';
    document.removeEventListener('mousemove', onMove, true);
    document.removeEventListener('keydown', onKey, true);
    document.removeEventListener('keyup', onKey, true);
    document.removeEventListener('click', onClick, true);
    kinds.forEach(function (k) { document.removeEventListener(k, swallow, true); });
    post({ off: true });
  }
  window.__searchVeil = { on: on, off: off };
})();
