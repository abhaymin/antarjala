// Passwords and 2FA/TOTP codes, as Search does them: a sign-in that was sent is offered for
// saving once the page moves on, and saved accounts (or authenticator codes on a second-step 2FA
// screen) are listed under the field when it is focused. Nothing is ever filled on its own, and
// only a real click (never one a page script makes) fills. Where the browser has script worlds
// this runs in its own, so the page can't post for it; the menu sits in a closed shadow root it
// can't read.
(function () {
  if (window.__searchForms) return;
  window.__searchForms = true;
  function post(m) {
    var s = JSON.stringify(m);
    if (window.__searchPost) window.__searchPost('searchForms', s);
    else window.webkit.messageHandlers.searchForms.postMessage(s);
  }
  function isVisible(el) {
    if (!el || el.offsetParent === null) return false;
    var r = el.getBoundingClientRect();
    if (r.width === 0 || r.height === 0) return false;
    try {
      var st = window.getComputedStyle(el);
      if (st && (st.display === 'none' || st.visibility === 'hidden' || st.opacity === '0')) return false;
    } catch (e) {}
    return true;
  }
  function password(scope) {
    var all = (scope || document).querySelectorAll('input[type=password]');
    for (var i = 0; i < all.length; i++) if (all[i].offsetParent !== null) return all[i];
    return all[0] || null;
  }
  function visiblePasswords(scope) {
    return Array.prototype.slice.call((scope || document).querySelectorAll('input[type=password]')).filter(function (el) {
      return el.offsetParent !== null && !el.disabled && !el.readOnly;
    });
  }
  function isNewPasswordField(el) {
    if (!(el instanceof HTMLInputElement) || el.type !== 'password') return false;
    var ac = (el.getAttribute('autocomplete') || '').toLowerCase();
    if (ac.split(/\s+/).indexOf('new-password') >= 0) return true;
    var list = visiblePasswords(el.form || document);
    return list.length >= 2 && list.indexOf(el) > 0;
  }
  // Prefer autocomplete="new-password", else on change-password forms pick the new (different) value.
  function newPassword(scope) {
    var list = visiblePasswords(scope);
    if (!list.length) return password(scope);
    for (var i = 0; i < list.length; i++) {
      var ac = (list[i].getAttribute('autocomplete') || '').toLowerCase();
      if (ac.split(/\s+/).indexOf('new-password') >= 0 && list[i].value) return list[i];
    }
    if (list.length >= 2) {
      var first = list[0].value;
      for (var j = list.length - 1; j >= 1; j--) {
        if (list[j].value && list[j].value !== first) return list[j];
      }
      for (var k = list.length - 1; k >= 0; k--) {
        if (list[k].value) return list[k];
      }
    }
    return list[0];
  }
  function userFor(p) {
    if (!p) return null;
    var scope = (p && p.form) || document;
    var inputs = Array.prototype.slice.call(scope.querySelectorAll('input'));
    for (var j = inputs.indexOf(p) - 1; j >= 0; j--) {
      var t = (inputs[j].type || 'text').toLowerCase();
      if (['text', 'email', 'tel'].indexOf(t) >= 0 && inputs[j].offsetParent !== null) return inputs[j];
    }
    return scope.querySelector('input[autocomplete=username],input[type=email],input[name*=user i],input[name*=login i],input[name*=email i]');
  }

  // ---- TOTP / 2FA second-screen detection ----
  var EXCLUDE_RE = /\b(zip|postal|coupon|promo|discount|referral|voucher|gift|search|phone|mobile|card|cvv|cvc|expir|ssn|tax|iban|routing|account.?number|tracking|order|invoice|amount|price|qty|quantity)\b/i;
  var TOTP_ATTR_RE = /\b(totp|otp|2fa|mfa|two.?factor|multi.?factor|auth(enticator)?\s*code|verification\s*code|security\s*code|one.?time|passcode|app.?code|token.?code|login.?code|mfa.?code|otp.?code)\b/i;
  var TOTP_NAME_RE = /^(otp|totp|2fa|mfa|code|token|pin|vcode|authcode|otpcode|totpcode|passcode|verification.?code|security.?code|app_otp|totp_code|mfa_code|two_factor_code|otp_attempt)$/i;
  var TOTP_CTX_RE = /\b(authenticator|two.?factor|2fa|2-step|two.?step|verification code|one.?time (code|password|passcode)|security code|mfa|totp|6.?digit)\b/i;
  var TOTP_SOFT_RE = /(code|digit|token|verify|auth|otp|2fa|mfa|totp)/i;

  function labelTextFor(el) {
    var parts = [];
    if (el.getAttribute('aria-label')) parts.push(el.getAttribute('aria-label'));
    var lb = el.getAttribute('aria-labelledby');
    if (lb) {
      lb.split(/\s+/).forEach(function (id) {
        var node = id && document.getElementById(id);
        if (node) parts.push(node.innerText || node.textContent || '');
      });
    }
    if (el.id) {
      var labels = document.querySelectorAll('label[for]');
      for (var i = 0; i < labels.length; i++) {
        if (labels[i].htmlFor === el.id) parts.push(labels[i].innerText || labels[i].textContent || '');
      }
    }
    var wrap = el.closest && el.closest('label');
    if (wrap) parts.push(wrap.innerText || wrap.textContent || '');
    if (el.placeholder) parts.push(el.placeholder);
    if (el.name) parts.push(el.name);
    if (el.id) parts.push(el.id);
    return parts.join(' ').replace(/\s+/g, ' ').trim();
  }
  function isTotpCandidateType(el) {
    if (!(el instanceof HTMLInputElement)) return false;
    if (el.disabled || el.readOnly) return false;
    var t = (el.type || 'text').toLowerCase();
    return t === 'text' || t === 'tel' || t === 'number' || t === '';
  }
  function totpGroup(el) {
    if (!isTotpCandidateType(el) || el.maxLength !== 1) return [];
    var scope = el.form || el.parentElement;
    if (!scope) return [];
    var all = Array.prototype.slice.call(scope.querySelectorAll('input')).filter(function (inp) {
      return isTotpCandidateType(inp) && inp.maxLength === 1 && isVisible(inp);
    });
    if (all.length < 4 || all.length > 8) return [];
    return all.indexOf(el) >= 0 ? all : [];
  }
  function hasTotpContext(scope) {
    var root = scope || document;
    var nodes = root.querySelectorAll('h1, h2, h3, label, legend, p');
    var limit = Math.min(nodes.length, 40);
    for (var i = 0; i < limit; i++) {
      var txt = (nodes[i].innerText || nodes[i].textContent || '').trim();
      if (txt && txt.length < 240 && TOTP_CTX_RE.test(txt)) return true;
    }
    return false;
  }
  function isTotpField(el) {
    if (!isTotpCandidateType(el) || !isVisible(el)) return false;
    var scope = el.form || document;
    var p = password(scope);
    if (p && userFor(p) === el) return false;
    var ac = (el.getAttribute('autocomplete') || '').toLowerCase();
    if (ac === 'one-time-code' || ac.split(/\s+/).indexOf('one-time-code') >= 0) return true;
    var attrs = labelTextFor(el);
    if (EXCLUDE_RE.test(attrs)) return false;
    if (TOTP_ATTR_RE.test(attrs)) return true;
    if (el.name && TOTP_NAME_RE.test(el.name.trim())) return true;
    if (el.id && TOTP_NAME_RE.test(el.id.trim())) return true;
    var ctx = hasTotpContext(el.form) || (!p && hasTotpContext(document));
    if (!ctx) return false;
    var im = (el.getAttribute('inputmode') || '').toLowerCase();
    var pat = el.getAttribute('pattern') || '';
    if (im === 'numeric' || im === 'decimal') return true;
    if (/\\d|\[0-9\]/.test(pat)) return true;
    if (el.maxLength >= 1 && el.maxLength <= 8) return true;
    if (TOTP_SOFT_RE.test(attrs)) return true;
    if (totpGroup(el).length >= 4) return true;
    // Sole visible text/tel/number input on a 2FA verification screen.
    var peers = Array.prototype.slice.call(scope.querySelectorAll('input')).filter(function (inp) {
      return isTotpCandidateType(inp) && isVisible(inp);
    });
    return peers.length === 1 && peers[0] === el;
  }
  function totpField(scope) {
    var all = (scope || document).querySelectorAll('input');
    for (var i = 0; i < all.length; i++) {
      if (isTotpField(all[i])) return all[i];
    }
    return null;
  }

  var last = '';
  function sent(p) {
    if (!p || !p.value) return;
    var u = userFor(p), said = (u ? u.value : '') + '\n' + p.value;
    if (said === last) return;
    last = said;
    post({ kind: 'sent', user: u ? u.value : '', pass: p.value });
  }
  document.addEventListener('submit', function (e) { sent(newPassword(e.target)); }, true);
  document.addEventListener('click', function (e) {
    var b = e.target && e.target.closest && e.target.closest('button,input[type=submit],[role=button]');
    if (b) sent(newPassword(b.form || document));
  }, true);
  document.addEventListener('keydown', function (e) {
    if (e.key === 'Enter' && e.target && e.target.type === 'password') sent(newPassword(e.target.form || document));
  }, true);
  // Written in, not sent: the site may never take it, so it is offered and not saved.
  function typed(p) {
    if (!p || !p.value) return;
    var u = userFor(p);
    post({ kind: 'typed', user: u ? u.value : '', pass: p.value });
  }
  document.addEventListener('change', function (e) {
    if (e.isTrusted && e.target && isNewPasswordField(e.target)) typed(newPassword(e.target.form || document));
  }, true);

  var menu = null, menuBox = null, field = null, menuMode = 'pass';
  var vkHost = null, vkField = null, vkTimer = null, vkButton = null;
  var VK_SVG = '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' +
    '<rect x="2" y="4" width="20" height="16" rx="3"/>' +
    '<path d="M6 8h.01M10 8h.01M14 8h.01M18 8h.01M8 12h.01M12 12h.01M16 12h.01M7 16h10"/>' +
    '</svg>';
  var VK_SM = '<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' +
    '<rect x="2" y="4" width="20" height="16" rx="3"/>' +
    '<path d="M6 8h.01M10 8h.01M14 8h.01M18 8h.01M8 12h.01M12 12h.01M16 12h.01M7 16h10"/>' +
    '</svg>';
  var VK_CSS = ':host{all:initial;position:fixed;z-index:2147483646;pointer-events:auto}' +
    '.b{width:24px;height:22px;display:flex;align-items:center;justify-content:center;border-radius:6px;' +
    'border:1px solid rgba(128,128,128,.32);background:rgba(255,248,238,.94);color:#16697A;' +
    'box-shadow:0 1px 3px rgba(0,0,0,.08);cursor:pointer;padding:0;box-sizing:border-box}' +
    '.b:hover{background:#16697A;color:#fff;border-color:#16697A}' +
    '@media (prefers-color-scheme:dark){.b{background:rgba(30,30,30,.92);color:#7cc2cf;border-color:rgba(255,255,255,.18)}' +
    '.b:hover{background:#16697A;color:#fff;border-color:#16697A}}';
  function hideVkIcon() {
    if (vkTimer) { clearTimeout(vkTimer); vkTimer = null; }
    if (vkHost) { vkHost.remove(); vkHost = null; }
    vkField = null;
  }
  // A page zoomed in on a field, as the iPhone does with a small one, keeps what is fixed somewhere else than where
  // it measures: what was placed is measured, and moved by what it is off.
  function settle(el, left, top) {
    var is = el.getBoundingClientRect(), x = left - is.left, y = top - is.top;
    if (Math.abs(x) >= 1) el.style.left = (parseFloat(el.style.left) + x) + 'px';
    if (Math.abs(y) >= 1) el.style.top = (parseFloat(el.style.top) + y) + 'px';
  }
  // The menu under its field, or over it where there is more room; what doesn't fit scrolls. Never past the side
  // of the screen: moved back as far as it takes.
  function placeMenu() {
    if (!menu || !field) return;
    var r = field.getBoundingClientRect();
    var under = innerHeight - r.bottom - 12, over = r.top - 12, up = under < 160 && over > under;
    menuBox.style.maxHeight = Math.max(80, Math.min(320, up ? over : under)) + 'px';
    menuBox.style.minWidth = Math.min(innerWidth - 16, Math.max(200, r.width)) + 'px';
    menuBox.style.maxWidth = innerWidth - 16 + 'px';
    menu.style.left = '0px';
    menu.style.top = r.bottom + 4 + 'px';
    settle(menu, Math.max(8, Math.min(r.left, innerWidth - 8 - menu.getBoundingClientRect().width)), up ? r.top - 4 - menu.getBoundingClientRect().height : r.bottom + 4);
  }
  function positionVkIcon() {
    placeMenu();
    if (!vkHost || !vkField) return;
    if (!isVisible(vkField)) { hideVkIcon(); return; }
    var r = vkField.getBoundingClientRect();
    if (r.width < 64 || r.bottom < 0 || r.top > innerHeight || r.right < 0 || r.left > innerWidth) {
      hideVkIcon();
      return;
    }
    var padRight = 0;
    try {
      var cs = window.getComputedStyle && window.getComputedStyle(vkField);
      padRight = parseFloat((cs && cs.paddingRight) || '0') || 0;
    } catch (e) {}
    var left = padRight >= 28
      ? Math.max(r.left + 4, r.right - Math.min(padRight, 48) - 22)
      : Math.max(r.left + 4, r.right - 28);
    var top = r.top + (r.height - 22) / 2;
    vkHost.style.cssText = 'left:' + Math.round(left) + 'px;top:' + Math.round(top) + 'px';
    settle(vkHost, left, top);
  }
  // A phone has its own keyboard on screen, and its app has no other to open.
  var PHONE = /Android|iPhone|iPad|iPod/.test(navigator.userAgent) || (window.matchMedia && matchMedia('(pointer: coarse)').matches);
  function showVkIcon(el) {
    if (PHONE || !(el instanceof HTMLInputElement) || el.type !== 'password' || el.disabled || el.readOnly || !isVisible(el)) {
      hideVkIcon();
      return;
    }
    var r = el.getBoundingClientRect();
    if (r.width < 64) {
      hideVkIcon();
      return;
    }
    if (vkTimer) { clearTimeout(vkTimer); vkTimer = null; }
    vkField = el;
    if (!vkHost) {
      vkHost = document.createElement('div');
      var root = vkHost.attachShadow({ mode: 'closed' });
      var style = document.createElement('style');
      style.textContent = VK_CSS;
      var btn = document.createElement('div');
      btn.className = 'b';
      vkButton = btn;
      btn.title = word('Type with the virtual keyboard');
      btn.innerHTML = VK_SVG;
      btn.addEventListener('mousedown', function (e) {
        e.preventDefault();
        e.stopPropagation();
        if (e.isTrusted && vkField) {
          field = vkField;
          post({ kind: 'vtype_icon' });
        }
      });
      root.appendChild(style);
      root.appendChild(btn);
      document.documentElement.appendChild(vkHost);
    }
    positionVkIcon();
  }
  var promptedTotp = typeof WeakSet === 'function' ? new WeakSet() : null;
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
    if (signIn(e.target)) {
      field = e.target;
      if (e.target.type === 'password') showVkIcon(e.target);
      else hideVkIcon();
      post({ kind: 'focus', mode: isNewPasswordField(e.target) ? 'new_pass' : 'pass' });
    } else if (isTotpField(e.target)) {
      hideVkIcon();
      field = e.target;
      post({ kind: 'focus', mode: 'totp' });
    } else if (!vkHost || e.composedPath()[0] !== vkHost) {
      hideVkIcon();
    }
  }
  document.addEventListener('mousedown', onPress, true);
  document.addEventListener('pointerdown', function (e) { if (e.pointerType !== 'mouse') onPress(e); }, true);
  document.addEventListener('focusin', function (e) {
    if (e.target instanceof HTMLInputElement && e.target.type === 'password') {
      field = e.target;
      showVkIcon(e.target);
    } else if (isTotpField(e.target)) {
      hideVkIcon();
      field = e.target;
      post({ kind: 'focus', mode: 'totp', auto: true });
    } else {
      hideVkIcon();
    }
  }, true);
  document.addEventListener('focusout', function () {
    if (!vkField) return;
    if (vkTimer) clearTimeout(vkTimer);
    vkTimer = setTimeout(function () {
      var ae = deepActiveElement();
      if (ae !== vkField) hideVkIcon();
    }, 60);
  }, true);
  window.addEventListener('scroll', positionVkIcon, { capture: true, passive: true });
  window.addEventListener('resize', positionVkIcon, { passive: true });
  if (window.visualViewport) visualViewport.addEventListener('resize', positionVkIcon, { passive: true });

  // Auto-detect second-screen TOTP inputs on both full navigations and SPA transitions.
  function scanTotp() {
    if (password(document)) return;
    var el = totpField(document);
    if (!el || el.value) return;
    if (promptedTotp) {
      if (promptedTotp.has(el)) return;
      promptedTotp.add(el);
    }
    field = el;
    post({ kind: 'focus', mode: 'totp', auto: true });
  }
  setTimeout(scanTotp, 150);
  var scanTimer = null;
  try {
    var obs = new MutationObserver(function () {
      if (scanTimer) clearTimeout(scanTimer);
      scanTimer = setTimeout(scanTotp, 200);
    });
    if (document.documentElement) {
      obs.observe(document.documentElement, { childList: true, subtree: true });
    }
  } catch (e) {}

  var CSS = ':host{all:initial;position:fixed;z-index:2147483647}' +
    '.m{background:#fff8ee;color:#1e1e1e;border:1px solid #e9dcc8;border-radius:10px;box-shadow:0 10px 30px rgba(0,0,0,.16);' +
    'padding:4px;font:13px system-ui,sans-serif;min-width:200px;box-sizing:border-box;overflow-y:auto;overscroll-behavior:contain}' +
    '.r{display:flex;align-items:center;justify-content:space-between;gap:8px;padding:7px 10px;border-radius:7px;cursor:default}' +
    '.r:hover{background:#fedab8}.lbl{flex:1;min-width:0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}' +
    '.vk{flex:none;display:inline-flex;align-items:center;gap:4px;font-size:11px;padding:2px 6px;border-radius:5px;border:1px solid rgba(128,128,128,.35);opacity:.85;line-height:1.2}' +
    '.vk:hover{opacity:1;border-color:currentColor;background:rgba(128,128,128,.12)}' +
    '.sep{height:1px;margin:4px 8px;background:rgba(128,128,128,.22)}' +
    '.n{color:#6b6b6b;font-size:12px;padding:4px 10px 2px}' +
    '@media (prefers-color-scheme:dark){.m{background:#1e1e1e;color:#f2f2f2;border-color:#333}.r:hover{background:#254a50}.n{color:#a3a3a3}}';
  function isPasteBlocked(el) {
    return !!(el && ((el.hasAttribute && el.hasAttribute('onpaste')) || typeof el.onpaste === 'function'));
  }
  function deepActiveElement() {
    var el = document.activeElement;
    while (el && el.shadowRoot && el.shadowRoot.activeElement) {
      el = el.shadowRoot.activeElement;
    }
    return el;
  }
  function isEditableElement(el) {
    if (!el || el.disabled || el.readOnly) return false;
    if (el instanceof HTMLInputElement) {
      var t = (el.type || 'text').toLowerCase();
      return ['text', 'password', 'email', 'tel', 'number', 'search', 'url', ''].indexOf(t) >= 0;
    }
    var tag = (el.tagName || '').toUpperCase();
    if (tag === 'TEXTAREA') return true;
    return !!el.isContentEditable;
  }
  // Each name once (a click fills by name), preferred/typed/page-mentioned account first.
  function inOrder(users, preferUser) {
    var p = field ? password(field.form || document) : null;
    var u = p ? userFor(p) : null;
    var typed = u && u.value.trim().toLowerCase();
    var pref = (preferUser || '').trim().toLowerCase();
    var page = (document.body && document.body.innerText || '').toLowerCase();
    function rank(n) {
      n = (n || '').toLowerCase();
      if (pref && n === pref) return 0;
      if (typed && n === typed) return 1;
      if (n.indexOf('@') > 0 && page.indexOf(n) >= 0) return 2;
      return 3;
    }
    return users.filter(function (n, i) { return users.indexOf(n) === i; })
      .sort(function (a, b) { return rank(a) - rank(b); });
  }
  // users: the site's sign-ins by name; locked: the password manager's name when it needs unlocking.
  // mode: 'pass' (default), 'new_pass', or 'totp'; preferUser: optional username just used on step 1.
  // The menu's words in the reader's language, as the browser gives them; English where it gives none.
  var words = {};
  function word(en, name) {
    return (words[en] || en).replace('{name}', function () { return name; });
  }
  window.__searchAccounts = function (users, locked, mode, preferUser, said) {
    close();
    words = said || words;
    if (vkButton) vkButton.title = word('Type with the virtual keyboard');
    menuMode = mode === 'totp' ? 'totp' : (mode === 'new_pass' ? 'new_pass' : 'pass');
    if (menuMode === 'totp') {
      var tf = (field && isTotpField(field)) ? field : totpField(document);
      if (!tf) return;
      field = tf;
    }
    if (!field || (menuMode !== 'new_pass' && !isPasteBlocked(field) && !users.length && !locked)) return;
    var r = field.getBoundingClientRect();
    if (r.width === 0 && r.height === 0) return;
    menu = document.createElement('div');
    var root = menu.attachShadow({ mode: 'closed' });
    var box = document.createElement('div');
    box.className = 'm';
    menuBox = box;
    var style = document.createElement('style');
    style.textContent = CSS;
    root.appendChild(style);
    root.appendChild(box);
    function note(text) {
      var n = document.createElement('div');
      n.className = 'n';
      n.textContent = text;
      box.appendChild(n);
    }
    var rowCount = 0;
    function row(text, message, vtypeMessage, leadSvg) {
      var d = document.createElement('div');
      d.className = 'r';
      var lbl = document.createElement('span');
      lbl.className = 'lbl';
      if (leadSvg) {
        var ic = document.createElement('span');
        ic.style.cssText = 'display:inline-flex;vertical-align:-2px;margin-right:6px;opacity:.85';
        ic.innerHTML = leadSvg;
        lbl.appendChild(ic);
        lbl.appendChild(document.createTextNode(text));
      } else {
        lbl.textContent = text;
      }
      d.appendChild(lbl);
      if (vtypeMessage) {
        var vk = document.createElement('span');
        vk.className = 'vk';
        vk.innerHTML = VK_SM + '<span></span>';
        vk.lastChild.textContent = word('Type');
        vk.title = word('Type with the virtual keyboard');
        vk.addEventListener('mousedown', function (e) {
          e.preventDefault(); e.stopPropagation();
          if (e.isTrusted) { post(vtypeMessage); }
        });
        d.appendChild(vk);
      }
      d.addEventListener('mousedown', function (e) {
        e.preventDefault(); e.stopPropagation();
        if (e.isTrusted) { post(message); if (message.kind === 'unlock') close(); }
      });
      box.appendChild(d);
      rowCount++;
    }
    if (locked) {
      // The browser's own vault, or a password manager by its name.
      var own = locked === 'Vault';
      note(own ? word('Vault is locked') : word('{name} is locked', locked));
      row(own ? word('Unlock vault') : word('Unlock {name}…', locked), { kind: 'unlock', mode: menuMode });
    } else if (menuMode === 'totp') {
      note(word('Authenticator code'));
    }
    if (menuMode === 'new_pass') {
      row(word('Generate strong password…'), { kind: 'generate' });
    }
    inOrder(users, preferUser).forEach(function (u) {
      if (menuMode === 'totp') {
        row((u || word('(no name)')) + ' · 2FA', { kind: 'fill_totp', user: u }, { kind: 'vtype_totp', user: u });
      } else {
        row(u || word('(no name)'), { kind: 'fill', user: u }, { kind: 'vtype', user: u });
      }
    });
    if (rowCount > 0) {
      var sep = document.createElement('div');
      sep.className = 'sep';
      box.appendChild(sep);
    }
    row(word('Type from clipboard…'), { kind: 'vtype_clip' }, null, VK_SM);
    document.documentElement.appendChild(menu);
    placeMenu();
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
  window.__searchFillGenerated = function (pass) {
    if (!pass) return;
    var p = (field && field.type === 'password') ? field : newPassword((field && field.form) || document);
    if (!p) return;
    var scope = p.form || document;
    var list = visiblePasswords(scope);
    var idx = list.indexOf(p);
    var u = userFor(list[0] || p);
    set(p, pass);
    // Also fill sibling confirm-password input when changing/creating a password.
    if (idx >= 0) {
      for (var i = idx + 1; i < list.length; i++) {
        var ac = (list[i].getAttribute('autocomplete') || '').toLowerCase();
        var nm = ((list[i].name || '') + ' ' + (list[i].id || '') + ' ' + (list[i].placeholder || '')).toLowerCase();
        if (ac.indexOf('new-password') >= 0 || /(confirm|repeat|retype|again|verify)/.test(nm) || !list[i].value) {
          set(list[i], pass);
        }
      }
    }
    post({ kind: 'typed', user: u ? u.value : '', pass: pass });
    close();
  };
  window.__searchFillTotp = function (code) {
    var clean = String(code || '').replace(/\s+/g, '');
    if (!clean) return;
    var target = (field && isTotpField(field)) ? field : totpField(document);
    if (!target) return;
    var grp = totpGroup(target);
    if (grp.length >= 4) {
      var n = Math.min(grp.length, clean.length);
      for (var i = 0; i < n; i++) set(grp[i], clean[i]);
      if (n > 0) grp[n - 1].focus();
    } else {
      set(target, clean);
      target.focus();
    }
    close();
  };
  window.__searchPrepareVType = function (token, user, mode) {
    close();
    if (mode === 'pass') {
      var p = field && field.type === 'password' ? field : password((field && field.form) || document);
      if (!p || p.disabled || p.readOnly) {
        post({ kind: 'vtype_ready', token: token, ok: false });
        return;
      }
      var u = userFor(p);
      if (user && u && !u.value) set(u, user);
      if (p.focus) p.focus();
      if (p.value && p.select) p.select();
      last = (u ? u.value : '') + '\n';
      post({ kind: 'vtype_ready', token: token, ok: true });
      return;
    }
    if (mode === 'totp') {
      var tf = (field && isTotpField(field)) ? field : totpField(document);
      if (!tf || tf.disabled || tf.readOnly) {
        post({ kind: 'vtype_ready', token: token, ok: false });
        return;
      }
      if (tf.focus) tf.focus();
      if (tf.value && tf.select) tf.select();
      post({ kind: 'vtype_ready', token: token, ok: true });
      return;
    }
    var el = deepActiveElement();
    if (!isEditableElement(el) && !(el && el.tagName === 'IFRAME')) {
      if (isEditableElement(field)) el = field;
    }
    var ok = !!(isEditableElement(el) || (el && el.tagName === 'IFRAME'));
    if (ok && isEditableElement(el) && el.focus) el.focus();
    post({ kind: 'vtype_ready', token: token, ok: ok });
  };
  window.__searchVTypeChar = function (ch) {
    if (!ch || ch.length === 0) return false;
    var code = ch.charCodeAt(0);
    if (code < 32 || code === 127) return false;
    var el = deepActiveElement();
    if (!isEditableElement(el)) return false;
    var before = (el.value !== undefined) ? String(el.value) : '';
    var used = false;
    try {
      if (document.execCommand) used = !!document.execCommand('insertText', false, ch);
    } catch (e) {}
    if (el instanceof HTMLInputElement || (el.tagName || '').toUpperCase() === 'TEXTAREA') {
      // An email field's value leaves out a space at its end, though the space is there: typed again, it would send the caret to the start.
      var unseen = used && ch === ' ' && el.type === 'email';
      if (!unseen && (!used || String(el.value) === before)) {
        var proto = (el.tagName || '').toUpperCase() === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
        var setter = proto && Object.getOwnPropertyDescriptor(proto, 'value');
        var start = (typeof el.selectionStart === 'number') ? el.selectionStart : before.length;
        var end = (typeof el.selectionEnd === 'number') ? el.selectionEnd : start;
        var next = before.slice(0, start) + ch + before.slice(end);
        if (setter && setter.set) setter.set.call(el, next);
        else el.value = next;
        try { if (el.setSelectionRange) el.setSelectionRange(start + ch.length, start + ch.length); } catch (e) {}
        try {
          el.dispatchEvent(new InputEvent('input', { bubbles: true, inputType: 'insertText', data: ch }));
        } catch (e) {
          el.dispatchEvent(new Event('input', { bubbles: true }));
        }
      }
    }
    return true;
  };
})();
