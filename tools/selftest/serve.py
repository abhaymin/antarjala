"""The test pages, and slow files to download: 3 MB at about 256 KB a second, sent from any byte asked for,
so a download can be paused, go on from where it stopped, and be checked whole. Run: serve.py <port> <folder>."""
import base64, hashlib, hmac, http.server, json, os, re, subprocess, sys, time, urllib.parse, uuid
from functools import partial

SIZE = 3 * 1024 * 1024
BODY = bytes(i % 251 for i in range(SIZE))
# For the desktop, which asks for several parts at once: 16 MB, each connection at about 128 KB a second.
BIG = 16 * 1024 * 1024
BIG_BODY = bytes(i % 241 for i in range(BIG))


class Vault:
    """A Bitwarden server as far as a browser needs one, for phone-keys.test: one made-up account, one login. It is
    new at each sign-in, and like the real one it holds only what the browser has locked."""
    MAIL, PASSWORD, TURNS = "keys@example.local", "Correct-Horse-7", 5000

    @staticmethod
    def lock(key, text):
        iv = os.urandom(16)
        out = subprocess.run(["openssl", "enc", "-aes-256-cbc", "-K", key[:32].hex(), "-iv", iv.hex()], input=text, capture_output=True, check=True).stdout
        seal = hmac.new(key[32:], iv + out, hashlib.sha256).digest()
        return "2." + "|".join(base64.b64encode(x).decode() for x in (iv, out, seal))

    def __init__(self):
        self.key = os.urandom(64)
        master = hashlib.pbkdf2_hmac("sha256", self.PASSWORD.encode(), self.MAIL.encode(), self.TURNS)
        self.proof = base64.b64encode(hashlib.pbkdf2_hmac("sha256", master, self.PASSWORD.encode(), 1)).decode()
        wide = b"".join(hmac.new(master, use + b"\x01", hashlib.sha256).digest() for use in (b"enc", b"mac"))
        self.locked, self.private, self.token = self.lock(wide, self.key), self.lock(self.key, b"no private key"), uuid.uuid4().hex
        self.items, login = {}, {"username": b"cat", "password": b"cat-secret"}
        login = {k: self.lock(self.key, v) for k, v in login.items()}
        login["uris"] = [{"uri": self.lock(self.key, b"http://localhost:8765/"), "match": None}]
        self.put({"type": 1, "name": self.lock(self.key, b"Cat"), "notes": self.lock(self.key, b"keep me"), "login": login})

    def put(self, item, id=None):
        item = {**item, "id": id or str(uuid.uuid4()), "revisionDate": "2026-12-24T00:00:00.000Z", "deletedDate": None}
        self.items[item["id"]] = item
        return item

    def answer(self, how, path, body, bearer):
        if path == "/identity/accounts/prelogin":
            return 200, {"kdf": 0, "kdfIterations": self.TURNS}
        if path == "/identity/connect/token":
            said = dict(urllib.parse.parse_qsl(body.decode()))
            if said.get("grant_type") == "password":
                if said.get("username") != self.MAIL or said.get("password") != self.proof:
                    return 400, {"error_description": "invalid_username_or_password"}
            elif said.get("refresh_token") != self.token:
                return 400, {"error": "invalid_grant"}
            return 200, {"access_token": self.token, "refresh_token": self.token, "expires_in": 3600, "Key": self.locked, "PrivateKey": self.private}
        # What the test may see: how many passkeys each login has, and whether its notes are still there.
        if path == "/api/seen":
            return 200, [f"{len(i['login'].get('fido2Credentials') or [])}{'n' if i.get('notes') else ''}" for i in self.items.values()]
        if bearer != "Bearer " + self.token:
            return 401, {}
        if path == "/api/sync":
            return 200, {"profile": {"id": "keys", "key": self.locked, "privateKey": self.private, "organizations": []}, "ciphers": list(self.items.values())}
        id = path.rpartition("/")[2]
        if how == "POST":
            return 200, self.put(json.loads(body))
        if id not in self.items:
            return 404, {}
        return 200, self.put(json.loads(body), id) if how == "PUT" else self.items[id]


vault = Vault()


class Pages(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def warden(self):
        global vault
        path = self.path.split("?")[0]
        if not path.startswith(("/identity/", "/api/")):
            return False
        if path.endswith("/prelogin"):
            vault = Vault()
        body = self.rfile.read(int(self.headers.get("Content-Length") or 0))
        status, said = vault.answer(self.command, path, body, self.headers.get("Authorization"))
        out = json.dumps(said).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(out)))
        self.end_headers()
        self.wfile.write(out)
        return True

    def do_PUT(self):
        if not self.warden():
            self.send_error(404)

    # A form's answer as a download: only a POST with its fields gets the file, as many sites do.
    def do_POST(self):
        if self.warden():
            return
        if self.path.split("?")[0] != "/form.bin":
            self.send_response(404)
            self.end_headers()
            return
        got = self.rfile.read(int(self.headers.get("Content-Length") or 0))
        body = b"posted:" + got
        self.send_response(200)
        self.send_header("Content-Type", "application/octet-stream")
        self.send_header("Content-Disposition", 'attachment; filename="form.bin"')
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        if self.warden():
            return
        path = self.path.split("?")[0]
        if path == "/form.bin":
            self.send_response(405)
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        # A link that serves once: asked again, or from part way, it has run out, as a signed link does.
        if path == "/expiring.bin" and (self.headers.get("Range") or "again" in self.path):
            self.send_response(410)
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        # A site that never answers, while the page before it is still in view.
        if path == "/never":
            time.sleep(60)
            return
        if path == "/refused.bin":
            self.send_response(403)
            self.send_header("Content-Type", "text/plain")
            self.send_header("Content-Disposition", 'attachment; filename="refused.bin"')
            self.send_header("Content-Length", "9")
            self.end_headers()
            self.wfile.write(b"forbidden")
            return
        # One that comes at once.
        if path == "/small.txt":
            self.send_response(200)
            self.send_header("Content-Type", "text/plain")
            self.send_header("Content-Disposition", 'attachment; filename="small.txt"')
            self.send_header("Content-Length", "6")
            self.end_headers()
            self.wfile.write(b"small\n")
            return
        if path not in ("/slow.bin", "/expiring.bin", "/big.bin"):
            return super().do_GET()
        size, body = (BIG, BIG_BODY) if path == "/big.bin" else (SIZE, BODY)
        start, end = 0, size - 1
        asked = re.match(r"bytes=(\d+)-(\d*)", self.headers.get("Range", ""))
        if asked:
            start, end = int(asked[1]), min(int(asked[2] or size - 1), size - 1)
            self.send_response(206)
            self.send_header("Content-Range", f"bytes {start}-{end}/{size}")
        else:
            self.send_response(200)
        self.send_header("Content-Type", "application/octet-stream")
        self.send_header("Content-Disposition", f'attachment; filename="{path[1:]}"')
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("ETag", '"slow-1"')
        self.send_header("Content-Length", str(end - start + 1))
        self.end_headers()
        at = start
        try:
            while at <= end:
                piece = body[at:min(at + 16384, end + 1)]
                self.wfile.write(piece)
                self.wfile.flush()
                at += len(piece)
                time.sleep(0.125 if path == "/big.bin" else 0.0625)
        except (BrokenPipeError, ConnectionResetError):
            pass


if __name__ == "__main__":
    port, folder = int(sys.argv[1]), sys.argv[2]
    http.server.ThreadingHTTPServer(("127.0.0.1", port), partial(Pages, directory=folder)).serve_forever()
