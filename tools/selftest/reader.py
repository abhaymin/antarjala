#!/usr/bin/env python3
# Reading mode keeps an article's video and chart frames, and only ones at a web address.
# Run in a WebKitGTK page with nothing else of the browser: tools/selftest/reader.py [reader.js]
import json, os, sys
import gi
gi.require_version("Gtk", "3.0"); gi.require_version("WebKit2", "4.1")
from gi.repository import GLib, Gtk, WebKit2

js = open(sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(__file__), "../../shared/reader.js")).read()
text = "".join("<p>%s</p>" % ("Words of the article, enough to read. " * 8) for _ in range(4))
frames = [  # what the page says, what reading mode should show (None: the frame goes)
    ('src="https://www.youtube.com/embed/a?x=1&y=2#t"', "https://www.youtube.com/embed/a?x=1&y=2#t"),
    ('data-src="//player.vimeo.com/video/1"', "http://player.vimeo.com/video/1"),
    ('data-src="https://datawrapper.dwcdn.net/abc/1/"', "https://datawrapper.dwcdn.net/abc/1/"),
    ("data-src=\"javascript:parent.ran=1//youtube\"", None),
    ("data-src=\" java&#10;script:parent.ran=1//datawrapper\"", None),
    ("data-src=\"data:text/html,<script>parent.ran=1</script>youtube\"", None),
    ('data-src="http://[bad/youtube"', None),
    ('data-src="https://ads.example/"', None),
    ('data-src="  "', None),  # on a page whose own address names a player
    ('data-src="https://vimeo.com/it\'s?a=%20b"', "https://vimeo.com/it%27s?a=%20b"),
    ("", None),
]
page = "<h1>Title</h1><article>" + text + "".join("<iframe %s></iframe>" % f for f, _ in frames) + "</article>"
want = [w for _, w in frames if w]
ask = "JSON.stringify([!!document.getElementById('office-reader'), !!window.ran, [...document.querySelectorAll('iframe')].map(f => f.getAttribute('src'))])"
view = WebKit2.WebView(); result = []

def answer(v, r):
    result.append(json.loads(v.evaluate_javascript_finish(r).to_string())); Gtk.main_quit()
def look():
    view.evaluate_javascript(ask, -1, None, None, None, answer)
def loaded(v, e):
    if e != WebKit2.LoadEvent.COMMITTED: return
    GLib.timeout_add(500, lambda: v.evaluate_javascript(js, -1, None, None, None, None))
    GLib.timeout_add(1500, look)
view.connect("load-changed", loaded)
win = Gtk.OffscreenWindow(); win.set_default_size(900, 700); win.add(view); win.show_all()
view.load_html(page, "http://127.0.0.1:9/youtube")  # nothing answers there: no address is really fetched from it
GLib.timeout_add_seconds(20, Gtk.main_quit); Gtk.main()
ok = result == [[True, False, want]]
print("ok" if ok else "FAIL", result, "" if ok else "want %s" % [True, False, want]); sys.exit(not ok)
