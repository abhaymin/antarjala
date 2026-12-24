"""The test pages, and slow files to download: 3 MB at about 256 KB a second, sent from any byte asked for,
so a download can be paused, go on from where it stopped, and be checked whole. Run: serve.py <port> <folder>."""
import http.server, os, re, sys, time
from functools import partial

SIZE = 3 * 1024 * 1024
BODY = bytes(i % 251 for i in range(SIZE))
# For the desktop, which asks for several parts at once: 16 MB, each connection at about 128 KB a second.
BIG = 16 * 1024 * 1024
BIG_BODY = bytes(i % 241 for i in range(BIG))


class Pages(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *_):
        pass

    # A form's answer as a download: only a POST with its fields gets the file, as many sites do.
    def do_POST(self):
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
