"""Made-up sign-in pages on 127.0.0.1:8795 for signin*.test, and logins for them in a throwaway Vaultwarden.
   docker run -d --rm --name vw-signin -p 127.0.0.1:8233:80 -e I_REALLY_WANT_VOLATILE_STORAGE=true vaultwarden/server
   python3 signin.py http://localhost:8233     seeds sign@example.local, then serves until stopped
Uses ../../../jnanadvara/tools/selftest/bitwarden.py. Never point this at your own server."""
import base64, http.server, json, os, sys
sys.path.insert(0, os.environ.get("BITWARDEN_PY", os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../../jnanadvara/tools/selftest")))
from bitwarden import ask, lock, person

CSS = "<style nonce=n>input,button{position:absolute;left:40px;width:300px;height:34px;box-sizing:border-box}#u{top:40px}#p,.p{top:100px!important}button{top:300px}</style>"
HEAD = "<!doctype html><meta charset=utf-8><title>x</title>" + CSS
PASSKEY = """<script>
const bytes = () => crypto.getRandomValues(new Uint8Array(16)); r = '';
const say = p => p.then(c => r = c.type + ' ' + c.id.length, e => r = e.name);
const make = () => say(navigator.credentials.create({publicKey: {challenge: bytes(), rp: {name: 'x'}, user: {id: bytes(), name: 'ann', displayName: 'ann'},
  pubKeyCredParams: [{type: 'public-key', alg: -7}], authenticatorSelection: {residentKey: 'required', userVerification: 'discouraged'}}}));
PublicKeyCredential.isConditionalMediationAvailable().then(ok => ok && say(navigator.credentials.get({mediation: 'conditional', publicKey: {challenge: bytes(), userVerification: 'discouraged'}})));
</script>"""
PAGES = {
    "/plain": "<form><input id=u autocomplete=username><input id=p type=password></form>",
    "/auto": "<form><input id=u><input id=p type=password autofocus></form>",
    "/first": "<form action=/second><input id=u class=p type=email name=identifier autocomplete=username><button>Next</button></form>",
    "/second": "<form action=/done><input id=p type=password><button>Sign in</button></form>",
    "/parts": """<x-l></x-l><x-l t=password></x-l><script nonce=n>customElements.define('x-l', class extends HTMLElement { connectedCallback() {
        const t = this.getAttribute('t'), i = document.createElement('input'); i.type = t || 'text';
        i.style.cssText = 'position:absolute;left:40px;width:300px;height:34px;box-sizing:border-box;top:' + (t ? 100 : 40) + 'px';
        this.attachShadow({mode: 'open'}).append(i); } })</script>""",
    "/search": "<form><input class=p type=search name=q></form>",
    "/news": "<form><input class=p type=email name=email placeholder='Join our newsletter'><button>Subscribe</button></form>",
    "/phone": "<h1>2-Step Verification</h1><form><input class=p type=tel name=phoneNumber autocomplete=tel></form>",
    "/passkey": "<form><input id=u class=p autocomplete='username webauthn'></form>" + PASSKEY,
}

class Pages(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        path = self.path.split("?")[0]
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        # As strict as Google's own pages: no text turned into page parts, no style but the page's.
        if path in ("/plain", "/first", "/second"):
            self.send_header("Content-Security-Policy", "require-trusted-types-for 'script'; trusted-types none; style-src 'nonce-n'")
        self.end_headers()
        self.wfile.write((HEAD + PAGES.get(path, "done")).encode())
    def log_message(self, *_): pass

if __name__ == "__main__":
    key, _, token = person("sign@example.local")
    who = json.loads(base64.urlsafe_b64decode(token.split(".")[1] + "=="))["sub"]
    logins = [("same@example.local", "same"), ("wide@example.local", "wide"), ("two@example.local", "two"), ("two@example.local", "in.two"),
        ("ann@example.local", "many"), ("ben@example.local", "many"), ("cat@example.local", "in.many")]
    for user, at in logins:
        password = "pw-in-two" if at == "in.two" else "pw-" + user
        ask("/api/ciphers", {"type": 1, "name": lock(key, b"Sign-in"), "notes": None, "favorite": False, "reprompt": 0, "folderId": None, "organizationId": None, "encryptedFor": who,
            "login": {"username": lock(key, user.encode()), "password": lock(key, password.encode()), "totp": None, "uris": [{"match": None, "uri": lock(key, f"http://{at}.localhost:8795/".encode())}]}}, token)
    print("seeded, serving", flush=True)
    http.server.ThreadingHTTPServer(("127.0.0.1", 8795), Pages).serve_forever()
