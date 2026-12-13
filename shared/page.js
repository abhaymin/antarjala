// What every page gets at document end: darkening a light page (Search's
// Dusk, as its inverting fallback does it), floating a video, and Shift-click
// on a link told to the browser as a peek (Peek.swift).
(function () {
  if (window.__searchDusk) return;
  document.addEventListener('click', function (e) {
    if (!e.shiftKey || e.ctrlKey || e.metaKey || e.altKey || e.button !== 0) return;
    var a = e.target && e.target.closest ? e.target.closest('a[href]') : null;
    if (!a || !/^https?:/i.test(a.href)) return;
    e.preventDefault();
    e.stopPropagation();
    var m = JSON.stringify({ url: a.href });
    if (window.__searchPost) window.__searchPost('searchPeek', m);
    else if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.searchPeek)
      window.webkit.messageHandlers.searchPeek.postMessage(m);
  }, true);
  function luminance(c) {
    var m = (c || '').match(/[\d.]+/g);
    if (!m || m.length < 3) return null;
    if (m.length > 3 && +m[3] === 0) return null;
    return (0.2126 * m[0] + 0.7152 * m[1] + 0.0722 * m[2]) / 255;
  }
  window.__searchDusk = function (on) {
    var s = document.getElementById('search-dusk');
    if (window.__searchGround) window.__searchGround();
    if (!on) { if (s) s.remove(); return 'off'; }
    var body = document.body && luminance(getComputedStyle(document.body).backgroundColor);
    var root = luminance(getComputedStyle(document.documentElement).backgroundColor);
    var light = body !== null && body !== undefined ? body : root !== null ? root : 1;
    if (light < 0.5) return 'dark already';
    if (!s) {
      s = document.createElement('style');
      s.id = 'search-dusk';
      (document.head || document.documentElement).appendChild(s);
    }
    s.textContent = 'html{filter:invert(1) hue-rotate(180deg)!important;background:#fff!important}' +
      'img,video,picture,canvas,iframe,embed,object,svg image,[style*="background-image"]' +
      '{filter:invert(1) hue-rotate(180deg)!important}';
    return 'darkened';
  };
  window.__searchFloat = function (on) {
    var s = document.getElementById('search-float');
    var was = document.querySelector('[data-search-float]');
    if (!on) {
      if (s) s.remove();
      if (was) was.removeAttribute('data-search-float');
      return 'off';
    }
    var videos = Array.prototype.slice.call(document.querySelectorAll('video'))
      .sort(function (a, b) { return b.clientWidth * b.clientHeight - a.clientWidth * a.clientHeight; });
    if (!videos.length) return 'none';
    videos[0].setAttribute('data-search-float', '');
    if (!s) {
      s = document.createElement('style');
      s.id = 'search-float';
      document.documentElement.appendChild(s);
    }
    s.textContent = '[data-search-float]{position:fixed!important;inset:0!important;width:100vw!important;' +
      'height:100vh!important;max-width:none!important;max-height:none!important;z-index:2147483647!important;' +
      'background:#000!important;object-fit:contain!important;margin:0!important;transform:none!important}' +
      'html,body{overflow:hidden!important}';
    if (videos[0].paused) videos[0].play();
    return 'ok';
  };
})();
