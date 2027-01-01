// Safe semantic page snapshot, Markdown extraction, grep, wait check, and ref-based batch interaction
// for MCP agents & AI. Works cleanly inside both foreground and hidden background WebViews.
// Hard secret firewall: password fields and sensitive autocomplete inputs are strictly excluded.
(function () {
  if (window.__searchAgentInstalled) return;
  window.__searchAgentInstalled = true;

  function isSecret(el) {
    if (!el || el.tagName !== 'INPUT') return false;
    var t = (el.type || '').toLowerCase();
    if (t === 'password') return true;
    var ac = (el.getAttribute('autocomplete') || '').toLowerCase();
    if (ac.indexOf('password') >= 0 || ac.indexOf('cc-') >= 0 || ac === 'one-time-code') return true;
    var nm = (el.getAttribute('name') || '').toLowerCase();
    if (t === 'hidden' && (nm.indexOf('password') >= 0 || nm.indexOf('card') >= 0 || nm.indexOf('cvv') >= 0)) return true;
    return false;
  }

  // Computed-style visibility works on hidden background WebViews where layout rects may be 0x0.
  function isVisible(el) {
    if (!el || el.nodeType !== 1) return false;
    if (el.hidden || el.getAttribute('aria-hidden') === 'true') return false;
    var tag = el.tagName.toUpperCase();
    if (tag === 'SCRIPT' || tag === 'STYLE' || tag === 'NOSCRIPT' || tag === 'TEMPLATE') return false;
    try {
      var st = window.getComputedStyle(el);
      if (st && (st.display === 'none' || st.visibility === 'hidden')) return false;
    } catch (e) {}
    return true;
  }

  function inferRole(el) {
    var explicit = el.getAttribute('role');
    if (explicit) return explicit;
    var tag = el.tagName.toLowerCase();
    if (tag === 'h1' || tag === 'h2' || tag === 'h3' || tag === 'h4' || tag === 'h5' || tag === 'h6') return 'heading';
    if (tag === 'a') return el.hasAttribute('href') ? 'link' : 'text';
    if (tag === 'button') return 'button';
    if (tag === 'select') return 'combobox';
    if (tag === 'textarea') return 'textbox';
    if (tag === 'input') {
      var t = (el.type || 'text').toLowerCase();
      if (t === 'checkbox') return 'checkbox';
      if (t === 'radio') return 'radio';
      if (t === 'submit' || t === 'button' || t === 'reset') return 'button';
      return 'textbox';
    }
    return tag;
  }

  function elemLabel(el) {
    var txt = el.getAttribute('aria-label') || '';
    if (!txt && el.id) {
      try {
        var lbl = document.querySelector('label[for="' + el.id.replace(/"/g, '') + '"]');
        if (lbl) txt = lbl.innerText || lbl.textContent || '';
      } catch (e) {}
    }
    if (!txt) txt = el.innerText || el.textContent || '';
    if (!txt && !isSecret(el)) txt = el.value || '';
    if (!txt) txt = el.placeholder || el.title || '';
    return String(txt).replace(/\s+/g, ' ').trim().slice(0, 140);
  }

  function collectLines(root) {
    var raw = (root && (root.innerText || root.textContent)) || '';
    return raw.replace(/\r/g, '').split('\n').map(function (l) { return l.trim(); }).filter(Boolean);
  }

  function quickText() {
    var root = document.querySelector('article, main, [role="main"]') || document.body;
    var text = (root && (root.innerText || root.textContent)) || '';
    return text.replace(/\n{3,}/g, '\n\n').trim();
  }

  window.__searchAgentText = function () {
    var text = quickText();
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
      if (isSecret(el) || !isVisible(el)) continue;
      var ref = 'r' + idx++;
      el.setAttribute('data-aj-ref', ref);
      var tag = el.tagName.toLowerCase();
      var item = { ref: ref, tag: tag, label: elemLabel(el) };
      if (tag === 'a') item.href = el.href;
      if (tag === 'input') item.type = (el.type || 'text').toLowerCase();
      out.push(item);
    }
    return JSON.stringify({ title: document.title || '', url: location.href, elements: out });
  };

  window.__searchAgentSnapshot = function () {
    var sel = 'h1,h2,h3,h4,h5,h6,a[href],button,input,textarea,select,[role="button"],[role="link"],[role="checkbox"],[role="tab"],[role="combobox"]';
    var nodes = document.querySelectorAll(sel);
    var tree = [];
    var idx = 1;
    for (var i = 0; i < nodes.length && tree.length < 200; i++) {
      var el = nodes[i];
      if (isSecret(el) || !isVisible(el)) continue;
      var ref = 'r' + idx++;
      el.setAttribute('data-aj-ref', ref);
      var tag = el.tagName.toLowerCase();
      var node = {
        ref: ref,
        role: inferRole(el),
        tag: tag,
        label: elemLabel(el)
      };
      if (tag === 'a') node.href = el.href;
      if (tag === 'input') {
        var t = (el.type || 'text').toLowerCase();
        node.type = t;
        if (t === 'checkbox' || t === 'radio') {
          node.checked = !!el.checked;
        } else if (el.value) {
          node.value = String(el.value).slice(0, 120);
        }
      }
      if (tag === 'textarea' && el.value) node.value = String(el.value).slice(0, 120);
      if (tag === 'select') node.value = String(el.value || '');
      if (el.disabled || el.getAttribute('aria-disabled') === 'true') node.disabled = true;
      var selAttr = el.getAttribute('aria-selected');
      if (selAttr === 'true') node.selected = true;
      var expAttr = el.getAttribute('aria-expanded');
      if (expAttr === 'true' || expAttr === 'false') node.expanded = expAttr === 'true';
      tree.push(node);
    }
    return JSON.stringify({
      title: document.title || '',
      url: location.href,
      readyState: document.readyState,
      tree: tree
    });
  };

  window.__searchAgentRead = function (maxChars) {
    var limit = Number(maxChars) || 24000;
    var root = document.querySelector('article, main, [role="main"]') || document.body;
    if (!root) return JSON.stringify({ title: document.title || '', url: location.href, markdown: '' });
    var chunks = [];
    function walk(node) {
      if (!node || chunks.join('').length > limit + 512) return;
      if (node.nodeType === 3) {
        var txt = (node.nodeValue || '').replace(/\s+/g, ' ');
        if (txt.trim()) chunks.push(txt);
        return;
      }
      if (node.nodeType !== 1 || isSecret(node) || !isVisible(node)) return;
      var tag = node.tagName.toUpperCase();
      if (tag === 'NAV' || tag === 'FOOTER' || tag === 'SVG' || tag === 'INPUT' || tag === 'SELECT' || tag === 'TEXTAREA') return;
      if (/^H[1-6]$/.test(tag)) {
        var level = Number(tag[1]);
        chunks.push('\n\n' + '#'.repeat(level) + ' ' + ((node.innerText || node.textContent || '').replace(/\s+/g, ' ').trim()) + '\n\n');
        return;
      }
      if (tag === 'PRE') {
        chunks.push('\n\n```\n' + (node.innerText || node.textContent || '').trim() + '\n```\n\n');
        return;
      }
      if (tag === 'CODE') {
        chunks.push('`' + (node.textContent || '').trim() + '`');
        return;
      }
      if (tag === 'A' && node.href) {
        var label = (node.innerText || node.textContent || '').replace(/\s+/g, ' ').trim();
        if (label) chunks.push('[' + label + '](' + node.href + ')');
        return;
      }
      if (tag === 'LI') {
        chunks.push('\n- ');
        for (var i = 0; i < node.childNodes.length; i++) walk(node.childNodes[i]);
        return;
      }
      if (tag === 'TR') {
        var cells = node.querySelectorAll('th,td');
        var row = [];
        for (var c = 0; c < cells.length; c++) {
          row.push((cells[c].innerText || cells[c].textContent || '').replace(/\s+/g, ' ').trim());
        }
        if (row.length) chunks.push('\n| ' + row.join(' | ') + ' |');
        return;
      }
      if (tag === 'BR') { chunks.push('\n'); return; }
      var block = (tag === 'P' || tag === 'DIV' || tag === 'SECTION' || tag === 'ARTICLE' || tag === 'BLOCKQUOTE' || tag === 'UL' || tag === 'OL' || tag === 'TABLE');
      if (block) chunks.push('\n\n');
      for (var k = 0; k < node.childNodes.length; k++) walk(node.childNodes[k]);
      if (block) chunks.push('\n\n');
    }
    walk(root);
    var md = chunks.join('').replace(/[ \t]+\n/g, '\n').replace(/\n{3,}/g, '\n\n').trim();
    if (md.length > limit) md = md.slice(0, limit) + '\n…';
    return JSON.stringify({ title: document.title || '', url: location.href, markdown: md });
  };

  window.__searchAgentGrep = function (pattern, ignoreCase, maxMatches) {
    var limit = Number(maxMatches) || 40;
    var root = document.querySelector('article, main, [role="main"]') || document.body;
    var lines = collectLines(root);
    var re = null;
    var pat = String(pattern == null ? '' : pattern);
    try {
      re = new RegExp(pat, ignoreCase === false ? '' : 'i');
    } catch (e) {
      re = null;
    }
    var lowPat = pat.toLowerCase();
    var matches = [];
    var total = 0;
    for (var i = 0; i < lines.length; i++) {
      var line = lines[i];
      var hit = re ? re.test(line) : (ignoreCase === false ? line.indexOf(pat) >= 0 : line.toLowerCase().indexOf(lowPat) >= 0);
      if (hit) {
        total++;
        if (matches.length < limit) {
          matches.push({ line: i + 1, text: line.slice(0, 220) });
        }
      }
    }
    return JSON.stringify({ title: document.title || '', url: location.href, matches: matches, total: total });
  };

  window.__searchAgentCheck = function (text, selector) {
    var matched = true;
    if (selector) {
      try {
        var found = document.querySelector(String(selector));
        matched = matched && !!found && isVisible(found);
      } catch (e) {
        matched = false;
      }
    }
    if (text) {
      var body = (document.body && (document.body.innerText || document.body.textContent)) || '';
      matched = matched && body.toLowerCase().indexOf(String(text).toLowerCase()) >= 0;
    }
    return JSON.stringify({
      ready: document.readyState !== 'loading',
      readyState: document.readyState,
      matched: matched,
      url: location.href,
      title: document.title || ''
    });
  };

  function runOne(op, ref, value) {
    if (op === 'scroll') {
      var dy = Number(value) || 600;
      window.scrollBy(0, dy);
      return { ok: true, action: 'scroll', scrollY: window.scrollY };
    }
    var el = ref ? document.querySelector('[data-aj-ref="' + String(ref).replace(/"/g, '') + '"]') : null;
    if (!el) return { ok: false, error: 'Element not found: ' + ref };
    if (isSecret(el)) return { ok: false, error: 'Refused: password or payment field' };
    if (op === 'click') {
      el.click();
      return { ok: true, action: 'click', ref: ref };
    }
    if (op === 'type') {
      el.focus();
      // Through the field's own setter: a framework (React) that watches `value` takes a plain set as its own and hears nothing.
      var own = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(el), 'value');
      if (own && own.set) own.set.call(el, String(value == null ? '' : value));
      else el.value = String(value == null ? '' : value);
      el.dispatchEvent(new Event('input', { bubbles: true }));
      el.dispatchEvent(new Event('change', { bubbles: true }));
      return { ok: true, action: 'type', ref: ref };
    }
    if (op === 'select') {
      var target = String(value == null ? '' : value);
      var set = false;
      if (el.tagName === 'SELECT') {
        for (var i = 0; i < el.options.length; i++) {
          var opt = el.options[i];
          if (opt.value === target || (opt.text || '').trim() === target) {
            el.selectedIndex = i;
            set = true;
            break;
          }
        }
        if (!set) el.value = target;
        el.dispatchEvent(new Event('input', { bubbles: true }));
        el.dispatchEvent(new Event('change', { bubbles: true }));
        return { ok: true, action: 'select', ref: ref, value: el.value };
      }
      return { ok: false, error: 'Element is not a <select>: ' + ref };
    }
    if (op === 'press') {
      var key = String(value || 'Enter');
      el.focus();
      var evInit = { key: key, bubbles: true, cancelable: true };
      el.dispatchEvent(new KeyboardEvent('keydown', evInit));
      el.dispatchEvent(new KeyboardEvent('keypress', evInit));
      el.dispatchEvent(new KeyboardEvent('keyup', evInit));
      if (key === 'Enter' && el.form) {
        try { el.form.requestSubmit ? el.form.requestSubmit() : el.form.submit(); } catch (e) {}
      }
      return { ok: true, action: 'press', ref: ref, key: key };
    }
    return { ok: false, error: 'Unsupported action: ' + op };
  }

  window.__searchAgentAct = function (op, ref, value, extraJson) {
    var extra = {};
    if (extraJson) {
      try { extra = typeof extraJson === 'string' ? JSON.parse(extraJson) : extraJson; } catch (e) {}
    }
    var diffMode = extra.diff || 'summary';
    var beforeUrl = location.href;
    var beforeTitle = document.title || '';
    var beforeLines = collectLines(document.body);
    var beforeSet = {};
    for (var i = 0; i < beforeLines.length; i++) beforeSet[beforeLines[i]] = true;

    var outcome;
    if (op === 'batch' && Array.isArray(extra.fields)) {
      var steps = [];
      for (var s = 0; s < extra.fields.length; s++) {
        var f = extra.fields[s] || {};
        var stepOp = f.op || 'type';
        var sr = runOne(stepOp, f.ref, f.value);
        steps.push(sr);
        if (!sr.ok) {
          outcome = { ok: false, error: sr.error, steps: steps };
          break;
        }
      }
      if (!outcome) outcome = { ok: true, action: 'batch', count: steps.length, steps: steps };
    } else {
      outcome = runOne(op, ref, value);
    }

    var afterUrl = location.href;
    var afterTitle = document.title || '';
    var afterLines = collectLines(document.body);
    var added = [];
    for (var j = 0; j < afterLines.length; j++) {
      if (!beforeSet[afterLines[j]]) added.push(afterLines[j].slice(0, 160));
    }
    var changed = (afterUrl !== beforeUrl) || (afterTitle !== beforeTitle) || (added.length > 0) || (afterLines.length !== beforeLines.length);
    outcome.changed = changed;
    outcome.url = afterUrl;
    outcome.title = afterTitle;
    if (diffMode !== 'none') {
      outcome.before_lines = beforeLines.length;
      outcome.after_lines = afterLines.length;
      outcome.diff_summary = changed
        ? ('url:' + (afterUrl !== beforeUrl ? 'changed' : 'same') + ', added:' + added.length + ' lines')
        : 'no visible text change';
      if (diffMode === 'full' || added.length <= 12) {
        outcome.added_lines = added.slice(0, diffMode === 'full' ? 40 : 12);
      }
    }
    return JSON.stringify(outcome);
  };
})();
