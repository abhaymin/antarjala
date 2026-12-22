// Safe semantic page outline, clean text extraction, and ref-based interaction for MCP agents & AI.
// Hard secret firewall: password fields and sensitive autocomplete inputs are strictly excluded.
(function () {
  if (window.__searchAgentInstalled) return;
  window.__searchAgentInstalled = true;

  function isSecret(el) {
    if (!el || el.tagName !== 'INPUT') return false;
    var t = (el.type || '').toLowerCase();
    if (t === 'password') return true;
    var ac = (el.getAttribute('autocomplete') || '').toLowerCase();
    return ac.indexOf('password') >= 0 || ac.indexOf('cc-') >= 0 || ac === 'one-time-code';
  }

  window.__searchAgentText = function () {
    var root = document.querySelector('article, main, [role="main"]') || document.body;
    var text = (root && (root.innerText || root.textContent)) || '';
    text = text.replace(/\n{3,}/g, '\n\n').trim();
    if (text.length > 24000) text = text.slice(0, 24000) + '\n…';
    return JSON.stringify({ title: document.title || '', url: location.href, text: text });
  };

  window.__searchAgentOutline = function () {
    var sel = 'h1,h2,h3,a[href],button,input,textarea,select,[role="button"],[role="link"]';
    var nodes = document.querySelectorAll(sel);
    var out = [];
    var idx = 1;
    for (var i = 0; i < nodes.length && out.length < 150; i++) {
      var el = nodes[i];
      if (isSecret(el)) continue;
      var rect = el.getBoundingClientRect();
      if (rect.width <= 0 || rect.height <= 0) continue;
      var ref = 'r' + idx++;
      el.setAttribute('data-aj-ref', ref);
      var tag = el.tagName.toLowerCase();
      var label = (el.getAttribute('aria-label') || el.innerText || el.value || el.placeholder || el.title || '')
        .replace(/\s+/g, ' ').trim().slice(0, 120);
      var item = { ref: ref, tag: tag, label: label };
      if (tag === 'a') item.href = el.href;
      if (tag === 'input') item.type = (el.type || 'text').toLowerCase();
      out.push(item);
    }
    return JSON.stringify({ title: document.title || '', url: location.href, elements: out });
  };

  window.__searchAgentAct = function (op, ref, value) {
    if (op === 'scroll') {
      var dy = Number(value) || 600;
      window.scrollBy(0, dy);
      return JSON.stringify({ ok: true, scrollY: window.scrollY });
    }
    var el = ref ? document.querySelector('[data-aj-ref="' + String(ref).replace(/"/g, '') + '"]') : null;
    if (!el) return JSON.stringify({ ok: false, error: 'Element not found: ' + ref });
    if (isSecret(el)) return JSON.stringify({ ok: false, error: 'Refused: password or payment field' });
    if (op === 'click') {
      el.click();
      return JSON.stringify({ ok: true });
    }
    if (op === 'type') {
      el.focus();
      el.value = String(value == null ? '' : value);
      el.dispatchEvent(new Event('input', { bubbles: true }));
      el.dispatchEvent(new Event('change', { bubbles: true }));
      return JSON.stringify({ ok: true });
    }
    return JSON.stringify({ ok: false, error: 'Unsupported action: ' + op });
  };
})();
