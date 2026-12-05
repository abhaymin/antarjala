// Passwords, as Search does them: a sign-in that was sent is offered for
// saving once the page moves on, and the saved accounts for the site are
// listed under the field when it is clicked. Nothing is ever filled on its own.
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
  document.addEventListener('mousedown', function (e) {
    if (menu && !menu.contains(e.target)) close();
    if (signIn(e.target)) { field = e.target; post({ kind: 'focus' }); }
  }, true);
  window.__searchAccounts = function (users) {
    close();
    if (!users.length || !field) return;
    var r = field.getBoundingClientRect();
    menu = document.createElement('div');
    menu.style.cssText = 'position:fixed;z-index:2147483647;background:#fff;color:#171717;border:1px solid #e8e8e8;' +
      'border-radius:10px;box-shadow:0 10px 30px rgba(0,0,0,.15);padding:4px;font:13px system-ui,sans-serif;min-width:' +
      Math.max(200, r.width) + 'px;left:' + r.left + 'px;top:' + (r.bottom + 4) + 'px';
    users.forEach(function (u) {
      var row = document.createElement('div');
      row.textContent = '🔑  ' + (u || '(no name)');
      row.style.cssText = 'padding:7px 10px;border-radius:7px;cursor:default';
      row.onmouseenter = function () { row.style.background = '#efefef'; };
      row.onmouseleave = function () { row.style.background = ''; };
      row.onmousedown = function (e) { e.preventDefault(); e.stopPropagation(); post({ kind: 'fill', user: u }); };
      menu.appendChild(row);
    });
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
