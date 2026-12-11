#!/usr/bin/env python3
"""天演本地开发服务器：no-store 头 + 正确的 .wasm MIME。
用法：python3 scripts/serve.py [端口]"""
import http.server, socketserver, sys, os

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "web")
PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 8765

class Handler(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *a, **kw):
        super().__init__(*a, directory=os.path.abspath(ROOT), **kw)
    def end_headers(self):
        self.send_header("Cache-Control", "no-store")
        self.send_header("Cross-Origin-Opener-Policy", "same-origin")
        super().end_headers()
    def guess_type(self, path):
        t = super().guess_type(path)
        if path.endswith(".wasm"):
            return "application/wasm"
        return t

with socketserver.TCPServer(("", PORT), Handler) as httpd:
    print(f"天演开发服务器 http://localhost:{PORT}/ （web/ 目录，无缓存）")
    httpd.serve_forever()
