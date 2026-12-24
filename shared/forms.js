// Passwords, as Search does them: a sign-in that was sent is offered for
// saving once the page moves on, and the saved accounts for the site are
// listed under the field when it is clicked. Nothing is ever filled on its own, and only a real
// click (never one a page script makes) fills. Where the browser has script worlds this runs in
// its own, so the page can't post for it; the menu sits in a closed shadow root it can't read.
(function () {
  if (window.__searchForms) return;
  window.__searchForms = true;
  function post(m) {
    var s = JSON.stringify(m);
    if (window.__searchPost) window.__searchPost('searchForms', s);
    else window.webkit.messageHandlers.searchForms.postMessage(s);
  }
  function password(scope) {
    var all = (scope || document).querySelectorAll('input[type=password]');
    for (var i = 0; i < all.length; i++) if (all[i].offsetParent !== null) return all[i];
    return all[0] || null;
  }
  function userFor(p) {
    var scope = (p && p.form) || document;
    var inputs = Array.prototype.slice.call(scope.querySelectorAll('input'));
    for (var j = inputs.indexOf(p) - 1; j >= 0; j--) {
      var t = (inputs[j].type || 'text').toLowerCase();
      if (['text', 'email', 'tel'].indexOf(t) >= 0 && inputs[j].offsetParent !== null) return inputs[j];
    }
    return scope.querySelector('input[autocomplete=username],input[type=email],input[name*=user i],input[name*=login i],input[name*=email i]');
  }
  var last = '';
  function sent(p) {
    if (!p || !p.value) return;
    var u = userFor(p), said = (u ? u.value : '') + '\n' + p.value;
    if (said === last) return;
    last = said;
    post({ kind: 'sent', user: u ? u.value : '', pass: p.value });
  }
  document.addEventListener('submit', function (e) { sent(password(e.target)); }, true);
  document.addEventListener('click', function (e) {
    var b = e.target && e.target.closest && e.target.closest('button,input[type=submit],[role=button]');
    if (b) sent(password(b.form || document));
  }, true);
  document.addEventListener('keydown', function (e) {
    if (e.key === 'Enter' && e.target && e.target.type === 'password') sent(e.target);
  }, true);

  var menu = null, field = null;
  function close() { if (menu) { menu.remove(); menu = null; } }
  function signIn(t) {
    if (!(t instanceof HTMLInputElement)) return false;
    if (t.type === 'password') return true;
    var p = password(t.form || document);
    return !!p && userFor(p) === t;
  }
  function onPress(e) {
    if (!e.isTrusted) return;
    if (menu && e.composedPath()[0] !== menu && !menu.contains(e.target)) close();
    if (signIn(e.target)) { field = e.target; post({ kind: 'focus' }); }
  }
  document.addEventListener('mousedown', onPress, true);
  document.addEventListener('pointerdown', function (e) { if (e.pointerType !== 'mouse') onPress(e); }, true);
  var CSS = ':host{all:initial;position:fixed;z-index:2147483647}' +
    '.m{background:#fff8ee;color:#1e1e1e;border:1px solid #e9dcc8;border-radius:10px;box-shadow:0 10px 30px rgba(0,0,0,.16);' +
    'padding:4px;font:13px system-ui,sans-serif;min-width:200px;box-sizing:border-box;overflow-y:auto;overscroll-behavior:contain}' +
    '.r{padding:7px 10px;border-radius:7px;cursor:default;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}' +
    '.r:hover{background:#fedab8}.n{color:#6b6b6b;font-size:12px;padding:4px 10px 2px}' +
    '@media (prefers-color-scheme:dark){.m{background:#1e1e1e;color:#f2f2f2;border-color:#333}.r:hover{background:#254a50}.n{color:#a3a3a3}}';
  // Each name once (a click fills by name), the one this page asks for first: typed already, else written on it.
  function inOrder(users) {
    var p = password(field.form || document), u = userFor(p);
    var typed = u && u.value.trim().toLowerCase(), page = (document.body.innerText || '').toLowerCase();
    function rank(n) {
      n = n.toLowerCase();
      return n && n === typed ? 0 : n.indexOf('@') > 0 && page.indexOf(n) >= 0 ? 1 : 2;
    }
    return users.filter(function (n, i) { return users.indexOf(n) === i; })
      .sort(function (a, b) { return rank(a) - rank(b); });
  }
  // users: the site's sign-ins by name; locked: the password manager's name when it needs unlocking.
  window.__searchAccounts = function (users, locked) {
    close();
    if (!field || (!users.length && !locked)) return;
    var r = field.getBoundingClientRect();
    menu = document.createElement('div');
    // Under the field, or over it where there is more room; what doesn't fit scrolls.
    var under = innerHeight - r.bottom - 12, over = r.top - 12, up = under < 160 && over > under;
    menu.style.cssText = 'left:' + r.left + 'px;' + (up ? 'bottom:' + (innerHeight - r.top + 4) : 'top:' + (r.bottom + 4)) + 'px';
    var root = menu.attachShadow({ mode: 'closed' });
    var box = document.createElement('div');
    box.className = 'm';
    box.style.maxHeight = Math.max(80, Math.min(320, up ? over : under)) + 'px';
    box.style.minWidth = Math.max(200, r.width) + 'px';
    var style = document.createElement('style');
    style.textContent = CSS;
    root.appendChild(style);
    root.appendChild(box);
    function row(text, message) {
      var d = document.createElement('div');
      d.className = 'r';
      d.textContent = text;
      d.addEventListener('mousedown', function (e) {
        e.preventDefault(); e.stopPropagation();
        if (e.isTrusted) { post(message); if (message.kind === 'unlock') close(); }
      });
      box.appendChild(d);
    }
    if (locked) {
      var n = document.createElement('div');
      n.className = 'n';
      n.textContent = locked + ' is locked';
      box.appendChild(n);
      row('Unlock ' + locked + '…', { kind: 'unlock' });
    }
    inOrder(users).forEach(function (u) { row(u || '(no name)', { kind: 'fill', user: u }); });
    document.documentElement.appendChild(menu);
  };
  function set(el, v) {
    if (!el) return;
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, v);
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  }
  window.__searchFill = function (user, pass) {
    var p = field && field.type === 'password' ? field : password((field && field.form) || document);
    if (!p) return;
    var u = userFor(p);
    if (u && user) set(u, user);
    set(p, pass);
    last = (u ? u.value : '') + '\n' + pass;
    close();
  };
})();
