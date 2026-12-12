#!/usr/bin/env python3
"""天演 Cloudflare Pages 直传部署（Direct Upload API）。
用法: python3 deploy_cf.py [web目录] [项目名]
环境: CF_TOKEN, CF_ACCOUNT_ID
"""
import json, os, sys, mimetypes, urllib.request, uuid

TOKEN = os.environ.get("CF_TOKEN", "")
ACCOUNT = os.environ.get("CF_ACCOUNT_ID", "")
ROOT = sys.argv[1] if len(sys.argv) > 1 else os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "web"))
PROJECT = sys.argv[2] if len(sys.argv) > 2 else "tianyan"
API = "https://api.cloudflare.com/client/v4"

def collect_files():
    out = []
    for dirpath, _, names in os.walk(ROOT):
        for n in names:
            full = os.path.join(dirpath, n)
            rel = os.path.relpath(full, ROOT).replace(os.sep, "/")
            out.append((rel, full))
    return out

def build_multipart(files):
    boundary = "----tianyan" + uuid.uuid4().hex
    manifest = {rel: rel for rel, _ in files}
    body = bytearray()
    def add_field(name, value, filename=None, ctype="application/octet-stream"):
        body.extend(f"--{boundary}\r\n".encode())
        if filename:
            body.extend(f'Content-Disposition: form-data; name="{name}"; filename="{filename}"\r\n'.encode())
        else:
            body.extend(f'Content-Disposition: form-data; name="{name}"\r\n'.encode())
        body.extend(f"Content-Type: {ctype}\r\n\r\n".encode())
        body.extend(value if isinstance(value, bytes) else value.encode())
        body.extend(b"\r\n")
    add_field("manifest", json.dumps(manifest), ctype="application/json")
    for rel, full in files:
        ctype = mimetypes.guess_type(rel)[0] or "application/octet-stream"
        if rel.endswith(".wasm"):
            ctype = "application/wasm"
        if rel.endswith(".js"):
            ctype = "text/javascript"
        if rel.endswith(".html"):
            ctype = "text/html"
        with open(full, "rb") as f:
            add_field(rel, f.read(), filename=rel, ctype=ctype)
    body.extend(f"--{boundary}--\r\n".encode())
    return bytes(body), boundary

def main():
    files = collect_files()
    print(f"deploying {len(files)} files from {ROOT} → project {PROJECT}")
    payload, boundary = build_multipart(files)
    url = f"{API}/accounts/{ACCOUNT}/pages/projects/{PROJECT}/deployments"
    req = urllib.request.Request(url, data=payload, method="POST")
    req.add_header("Authorization", f"Bearer {TOKEN}")
    req.add_header("Content-Type", f"multipart/form-data; boundary={boundary}")
    try:
        with urllib.request.urlopen(req, timeout=300) as r:
            d = json.loads(r.read())
            dep = (d.get("result") or {})
            alius = (dep.get("aliases") or ["-"])[0]
            print("success:", d.get("success"))
            print("url:", dep.get("url"))
            print("alias:", alius)
            print("id:", dep.get("id"))
    except urllib.error.HTTPError as e:
        print("HTTP", e.code)
        print(e.read().decode()[:500])

if __name__ == "__main__":
    main()
