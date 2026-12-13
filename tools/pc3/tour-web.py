#!/usr/bin/env python3
"""BL5589: a tiny local web server for the tour's browse step.

  tour-web.py PORT LOGFILE   serve one page ("Example Domain") on 127.0.0.1:PORT and append one line per request to LOGFILE:
                             "GET <path> UA=<user agent>"

The step types the address into Firefox with real key events; the server's log is the proof that the keys reached the browser and that the
page was fetched and loaded (Firefox's own window is not in the compositor's inspect report). Nothing leaves the machine."""
import http.server
import sys

PAGE = b"<!doctype html><html><head><title>Example Domain</title></head><body style='font-family:sans-serif;margin:12vh 20vw'><h1>Example Domain</h1><p>This domain is for use in illustrative examples in documents. It is served by the Sankasi tour on this machine.</p></body></html>"


class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        with open(LOG, "a") as f:
            f.write("GET %s UA=%s\n" % (self.path, self.headers.get("User-Agent", "")))
        if self.path.startswith("/favicon"):
            self.send_response(404)
            self.end_headers()
            return
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(PAGE)))
        self.end_headers()
        self.wfile.write(PAGE)

    def log_message(self, *a):
        pass


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.stderr.write(__doc__)
        sys.exit(2)
    LOG = sys.argv[2]
    open(LOG, "a").close()
    http.server.HTTPServer(("127.0.0.1", int(sys.argv[1])), Handler).serve_forever()
