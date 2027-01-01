// search-rs's way between page and browser on every OS (wry's window.ipc),
// and the page-side pieces each OS's web view doesn't do natively.
// The browser sets window.__searchSetup ({keys, hidden, shieldCss}) before this runs.
(function () {
  if (window.__searchPost) return;
  var setup = window.__searchSetup || {};
  window.__searchPost = function (h, m) {
    var s = typeof m === 'string' ? m : JSON.stringify(m);
    if (window.ipc && window.ipc.postMessage) window.ipc.postMessage(JSON.stringify({ h: h, m: s }));
    else if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers[h])
      window.webkit.messageHandlers[h].postMessage(s);
  };
  var top = window === window.top;

  // A site's own rules, applied before the page draws: hidden things, and the
  // ad blocker's hiding rules where the web view has no rule lists of its own.
  function matches(host, site) {
    site = site.replace(/^\*/, '');
    return host === site || host.slice(-site.length - 1) === '.' + site || (site.charAt(0) === '.' && host.slice(-site.length) === site);
  }
  window.__searchSheet = function (id, css) {
    try {
      var all = window.__searchSheets || (window.__searchSheets = {});
      var made = all[id] || (all[id] = new CSSStyleSheet());
      made.replaceSync(css);
      if (document.adoptedStyleSheets.indexOf(made) < 0) document.adoptedStyleSheets = document.adoptedStyleSheets.concat([made]);
    } catch (e) {
      var el = document.getElementById(id) || document.createElement('style');
      el.id = id;
      el.textContent = css;
      if (!el.parentNode) (document.head || document.documentElement).appendChild(el);
    }
  };
  var host = location.hostname;
  var hidden = [];
  for (var h in (setup.hidden || {})) if (matches(host, h)) hidden.push(setup.hidden[h]);
  if (hidden.length) window.__searchSheet('search-veil', hidden.join('\n'));
  var shield = (setup.shieldCss || []).filter(function (r) {
    return !r.domains || r.domains.some(function (d) { return matches(host, d); });
  }).map(function (r) { return r.selector + '{display:none!important}'; });
  if (shield.length) window.__searchSheet('search-shield', shield.join('\n'));

  if (!top) return;

  // Where the page is now, as a single-page app moves without loading.
  function report() { window.__searchPost('searchPage', { url: location.href, title: document.title }); }
  ['pushState', 'replaceState'].forEach(function (k) {
    var was = history[k];
    history[k] = function () { var r = was.apply(this, arguments); setTimeout(report, 0); return r; };
  });
  window.addEventListener('popstate', report);

  // How far down the page you are, nought to one, for the tab's fill (Search's ReadingFill).
  var read = -1, due = false;
  function reading() {
    due = false;
    var el = document.scrollingElement || document.documentElement;
    var max = el.scrollHeight - window.innerHeight;
    var r = max > 0 ? Math.round(Math.min(1, Math.max(0, window.scrollY / max)) * 100) / 100 : 0;
    if (r !== read) { read = r; window.__searchPost('searchPage', { read: r, y: Math.round(window.scrollY), max: Math.round(max) }); }
  }
  // The first scroll after a quiet spell is reported at once; the rest at most ten a second.
  var last = 0;
  window.addEventListener('scroll', function () {
    if (due) return;
    var wait = 100 - (Date.now() - last);
    if (wait <= 0) { last = Date.now(); reading(); return; }
    due = true;
    setTimeout(function () { last = Date.now(); reading(); }, wait);
  }, { passive: true });
  window.addEventListener('load', reading);
  window.addEventListener('hashchange', report);

  // The page's icon, fetched by the page itself (its own origin, so no CORS trouble).
  function icon() {
    var link = document.querySelector('link[rel~="icon"][href], link[rel="shortcut icon"][href], link[rel="apple-touch-icon"][href]');
    var url = link ? link.href : location.origin + '/favicon.ico';
    fetch(url, { credentials: 'include' }).then(function (r) {
      if (!r.ok) throw r.status;
      var type = (r.headers.get('content-type') || '').split(';')[0];
      return r.arrayBuffer().then(function (b) { return { type: type, bytes: new Uint8Array(b) }; });
    }).then(function (got) {
      if (!got.bytes.length || got.bytes.length > 512 * 1024) return;
      var bin = '';
      for (var i = 0; i < got.bytes.length; i++) bin += String.fromCharCode(got.bytes[i]);
      window.__searchPost('searchPage', { icon: btoa(bin), type: got.type || 'image/x-icon' });
    }).catch(function () {});
  }
  if (location.protocol === 'http:' || location.protocol === 'https:') {
    if (document.readyState === 'complete') icon(); else window.addEventListener('load', icon);
  }

  // The page's own ground, for the card it sits in: its corners are drawn by the browser.
  function ground() {
    var seen = function (el) {
      var c = el ? getComputedStyle(el).backgroundColor : '';
      var m = (c || '').match(/[\d.]+/g);
      return m && m.length >= 3 && (m.length < 4 || +m[3] > 0.5) ? c : null;
    };
    var c = seen(document.body) || seen(document.documentElement);
    // A page with no ground of its own sits on the engine's: white, or dark where the page says it can be dark.
    if (!c) {
      var says = getComputedStyle(document.documentElement).colorScheme || '';
      var meta = document.querySelector('meta[name="color-scheme" i]');
      if (!/dark|light/.test(says) && meta) says = meta.content;
      c = /dark/.test(says) && (!/light/.test(says) || matchMedia('(prefers-color-scheme: dark)').matches) ? 'rgb(30, 30, 30)' : 'rgb(255, 255, 255)';
    }
    // Darkened by the browser (page.js): what shows is the inverse of what the page says.
    if (c && document.getElementById('search-dusk'))
      c = 'rgb(' + c.match(/[\d.]+/g).slice(0, 3).map(function (v) { return 255 - v; }).join(', ') + ')';
    if (c) window.__searchPost('searchPage', { bg: c });
  }
  window.addEventListener('DOMContentLoaded', ground);
  window.addEventListener('load', function () { setTimeout(ground, 300); });
  // A page repainted later (the desktop turning dark, a dark-mode extension) says so again.
  if (top) {
    window.__searchGround = function () { setTimeout(ground, 100); };
    matchMedia('(prefers-color-scheme: dark)').addEventListener('change', window.__searchGround);
    window.addEventListener('load', function () { setTimeout(ground, 2000); });
  }

  // A page being listened to counts as in use, so its tab never sleeps. Only WebKitGTK says so
  // itself. ponytail: media in the page only; sound from an element never added to it isn't seen.
  var heard = 0;
  document.addEventListener('timeupdate', function (e) {
    var m = e.target, now = Date.now();
    if (!m || m.paused || m.muted || !m.volume || now - heard < 20000) return;
    heard = now;
    window.__searchPost('searchPage', { heard: true });
  }, true);

  // A press on the page puts away what floats over it (an extension's popup), as in Chrome.
  if (top) document.addEventListener('pointerdown', function () { window.__searchPost('searchDown', {}); }, true);

  // The browser's keys, where the OS hands every key to the page.
  var keys = setup.keys || [];
  if (keys.length) {
    document.addEventListener('keydown', function (e) {
      var k = e.key.length === 1 ? e.key.toLowerCase() : e.key.toLowerCase().replace('arrow', '');
      if (k === 'shift' || k === 'control' || k === 'alt' || k === 'meta') return;
      var combo = (e.ctrlKey ? 'ctrl+' : '') + (e.metaKey ? 'cmd+' : '') + (e.altKey ? 'alt+' : '') + (e.shiftKey ? 'shift+' : '') + k;
      if (k === 'escape') { window.__searchPost('searchKey', { combo: combo }); return; }
      if (keys.indexOf(combo) < 0) return;
      e.preventDefault();
      e.stopPropagation();
      window.__searchPost('searchKey', { combo: combo });
    }, true);
  }

  // Find on the page, where the web view has no find of its own.
  window.__searchFind = function (text, back) {
    if (!text) { window.getSelection().removeAllRanges(); return '0'; }
    var hay = (document.body ? document.body.innerText : '').toLowerCase();
    var n = 0, at = hay.indexOf(text.toLowerCase());
    while (at >= 0) { n++; at = hay.indexOf(text.toLowerCase(), at + text.length); }
    if (n) window.find(text, false, !!back, true, false, false, false);
    return String(n);
  };

  // Float the video, as the OS's own picture in picture.
  window.__searchPip = function () {
    var v = Array.prototype.slice.call(document.querySelectorAll('video'))
      .sort(function (a, b) { return b.clientWidth * b.clientHeight - a.clientWidth * a.clientHeight; })[0];
    if (!v || !document.pictureInPictureEnabled) return 'none';
    if (document.pictureInPictureElement) { document.exitPictureInPicture(); return 'off'; }
    v.requestPictureInPicture();
    return 'ok';
  };
})();
