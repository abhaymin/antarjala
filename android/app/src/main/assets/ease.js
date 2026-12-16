// The iPhone's Ease script (ios/Ease.swift), the same on Android: easier reading and fewer distractions in a page.
// Easier reading on every page, as Settings asks: __antarjalaEase(easy, calm).
// easy: a plain font, with room between letters, words and lines; left as it is in code and icons.
// calm: nothing on the page moves, and nothing plays until it is tapped.
(() => {
  if (window.__antarjalaEase) return;
  const EASY = `
    html.aj-easy body, html.aj-easy body *:not(pre):not(code):not(kbd):not(samp):not(i):not(svg *)
      :not([class*="icon"]):not([class*="fa-"]):not([class*="material"]):not([class*="glyph"]) {
      font-family: Verdana, "Helvetica Neue", Arial, sans-serif !important;
      font-style: normal !important;
      letter-spacing: 0.05em !important;
      word-spacing: 0.16em !important;
    }
    html.aj-easy p, html.aj-easy li, html.aj-easy dd, html.aj-easy blockquote, html.aj-easy td, html.aj-easy article {
      line-height: 1.6 !important;
      text-align: start !important;
    }`;
  const CALM = `
    html.aj-calm *, html.aj-calm *::before, html.aj-calm *::after {
      animation: none !important;
      transition: none !important;
      scroll-behavior: auto !important;
    }
    html.aj-calm marquee { display: none !important; }`;
  let calm = false;
  const keep = () => {
    if (document.getElementById("aj-ease")) return;
    const style = document.createElement("style");
    style.id = "aj-ease";
    style.textContent = EASY + CALM;
    (document.head || document.documentElement).appendChild(style);
  };
  // A video or sound that starts by itself is stopped; one the reader starts plays.
  document.addEventListener("play", (e) => {
    if (calm && !(navigator.userActivation && navigator.userActivation.isActive)) e.target.pause();
  }, true);
  window.__antarjalaEase = (easy, still, percent) => {
    calm = still;
    keep();
    // Larger text, wrapped again to fit the screen.
    document.documentElement.style.setProperty("-webkit-text-size-adjust", percent > 100 ? percent + "%" : "", percent > 100 ? "important" : "");
    document.documentElement.classList.toggle("aj-easy", easy);
    document.documentElement.classList.toggle("aj-calm", still);
    if (still) document.querySelectorAll("video, audio").forEach((m) => { if (m.autoplay) { m.autoplay = false; m.pause(); } });
  };
})();
