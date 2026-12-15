"""The test pages, and one slow file to download: 3 MB at about 256 KB a second, sent from any byte asked for,
so a download can be paused, go on from where it stopped, and be checked whole. Run: serve.py <port> <folder>."""
import http.server, os, re, sys, time
from functools import partial

SIZE = 3 * 1024 * 1024
BODY = bytes(i % 251 for i in range(SIZE))


class Pages(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_GET(self):
        path = self.path.split("?")[0]
        # A link that serves once: asked again, or from part way, it has run out, as a signed link does.
        if path == "/expiring.bin" and (self.headers.get("Range") or "again" in self.path):
            self.send_response(410)
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        if path == "/refused.bin":
            self.send_response(403)
            self.send_header("Content-Type", "text/plain")
            self.send_header("Content-Disposition", 'attachment; filename="refused.bin"')
            self.send_header("Content-Length", "9")
            self.end_headers()
            self.wfile.write(b"forbidden")
            return
        if path not in ("/slow.bin", "/expiring.bin"):
            return super().do_GET()
        start, end = 0, SIZE - 1
        asked = re.match(r"bytes=(\d+)-(\d*)", self.headers.get("Range", ""))
        if asked:
            start, end = int(asked[1]), int(asked[2] or SIZE - 1)
            self.send_response(206)
            self.send_header("Content-Range", f"bytes {start}-{end}/{SIZE}")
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
                piece = BODY[at:min(at + 16384, end + 1)]
                self.wfile.write(piece)
                self.wfile.flush()
                at += len(piece)
                time.sleep(0.0625)
        except (BrokenPipeError, ConnectionResetError):
            pass


if __name__ == "__main__":
    port, folder = int(sys.argv[1]), sys.argv[2]
    http.server.ThreadingHTTPServer(("127.0.0.1", port), partial(Pages, directory=folder)).serve_forever()
