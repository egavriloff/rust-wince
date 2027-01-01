#!/usr/bin/env python3
"""Deterministic HTTP/1.1 fixture routes with optional verified TLS."""
import argparse
import gzip
import html
import ssl
import time
import urllib.parse
import zlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

FIXTURES = Path(__file__).resolve().parent


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def respond(self, status, data=b"", media="text/html; charset=utf-8", headers=()):
        self.send_response(status)
        self.send_header("Content-Type", media)
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Connection", "close")
        for key, value in headers:
            self.send_header(key, value)
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(data)
        self.close_connection = True

    def do_GET(self):
        target = urllib.parse.urlsplit(self.path)
        match target.path:
            case "/":
                self.respond(302, headers=(("Location", "/page"), ("Set-Cookie", "fixture=hello; Path=/")))
            case "/page":
                body = gzip.compress((FIXTURES / "page.html").read_bytes(), mtime=0)
                self.respond(200, body, headers=(("Content-Encoding", "gzip"),))
            case "/screen.css":
                self.respond(200, (FIXTURES / "screen.css").read_bytes(), "text/css")
            case "/bands.png" | "/bands.jpg":
                name = target.path[1:]
                self.respond(200, (FIXTURES / name).read_bytes(), "image/png" if name.endswith(".png") else "image/jpeg")
            case "/next":
                cookie = "Cookie present" if "fixture=hello" in self.headers.get("Cookie", "") else "Cookie absent"
                self.respond(200, f"<title>Next page</title><h1>Navigation worked</h1><p>{cookie}</p><p><a href='/page'>Return to VGA page</a></p>".encode())
            case "/deflate":
                self.respond(200, zlib.compress(b"<title>Deflate</title><h1>Deflate decoded</h1>"),
                             headers=(("Content-Encoding", "deflate"),))
            case "/chunked":
                self.send_response(200)
                self.send_header("Content-Type", "text/html")
                self.send_header("Transfer-Encoding", "chunked")
                self.send_header("Connection", "close")
                self.end_headers()
                if self.command != "HEAD":
                    for part in (b"<title>Chunked</title>", b"<h1>Chunked decoded</h1>"):
                        self.wfile.write(f"{len(part):x}\r\n".encode() + part + b"\r\n")
                    self.wfile.write(b"0\r\nX-End: yes\r\n\r\n")
                self.close_connection = True
            case "/oversize":
                self.respond(200, b"x" * (550 * 1024))
            case "/bomb":
                self.respond(200, gzip.compress(b"x" * (700 * 1024), mtime=0),
                             headers=(("Content-Encoding", "gzip"),))
            case "/slow":
                time.sleep(8)
                self.respond(200, b"<h1>Slow response</h1>")
            case _:
                self.respond(404, b"<title>Missing</title><h1>Fixture not found</h1>")

    do_HEAD = do_GET

    def do_POST(self):
        if self.path != "/form":
            self.respond(404, b"<h1>Missing form</h1>")
            return
        try:
            size = int(self.headers.get("Content-Length", "0"))
        except ValueError:
            size = -1
        if not 0 <= size <= 16384:
            self.respond(413)
            return
        value = self.rfile.read(size).decode("utf-8", "replace")
        fields = urllib.parse.parse_qs(value)
        result = html.escape(repr(fields))
        self.respond(200, f"<title>Form received</title><h1>Form received</h1><p>{result}</p><a href='/page'>Back to fixture</a>".encode())


class Server(ThreadingHTTPServer):
    def get_request(self):
        conn, peer = super().get_request()
        conn.settimeout(15)
        if self.context is not None:
            try:
                conn = self.context.wrap_socket(conn, server_side=True)
            except OSError:
                conn.close()
                raise
        return conn, peer

    context = None


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bind", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=8080)
    parser.add_argument("--cert", type=Path)
    parser.add_argument("--key", type=Path)
    args = parser.parse_args()
    if bool(args.cert) != bool(args.key):
        parser.error("--cert and --key must be supplied together")
    with Server((args.bind, args.port), Handler) as server:
        if args.cert:
            server.context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
            server.context.minimum_version = ssl.TLSVersion.TLSv1_2
            server.context.load_cert_chain(args.cert, args.key)
        print(f"ready {server.server_address}", flush=True)
        server.serve_forever()


if __name__ == "__main__":
    main()
