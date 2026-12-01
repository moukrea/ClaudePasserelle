"""Serve the ranking dashboard as a standalone web page, independent of claude.ai (Python 3 standard
library only). The page and its data are rebuilt from the repo's data/state.json on every request,
so a new run of the skill shows on the next reload, without restarting the server (tools/page.py is reloaded too;
only a change to this file needs a restart).

  python3 -I tools/serve.py [--host 127.0.0.1] [--port 8730] [--preview]
  python3 -I tools/serve.py --export DIR [--preview]

--preview  use the freshly compiled work/out/*.json instead of the saved state (before `state.py save`).
--export   write a static copy (DIR/index.html + DIR/data/*.json) to host anywhere, then exit.
--host     127.0.0.1 by default (this machine only); 0.0.0.0 to open it to the local network.
Routes: / (page), /data/ranking.json, /data/plans.json, /data/mesures.json, /fonts/<bundled font>; anything else is 404."""
import importlib, json, os, sys
from http.server import ThreadingHTTPServer, BaseHTTPRequestHandler
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import page

arg = lambda n, d=None: sys.argv[sys.argv.index(n) + 1] if n in sys.argv else d
PREVIEW = '--preview' in sys.argv
FONTS = os.path.join(page.SKILL, 'template', 'standalone', 'fonts')
CSP = ("default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'; font-src 'self'; "
       "img-src 'self' data:; base-uri 'none'; form-action 'none'; frame-ancestors 'self'")


def build():
    importlib.reload(page)   # a change to tools/page.py (datasets, frame) applies without restarting the server
    data, iso, title, params = page.load(PREVIEW)
    missing = [n for n, d in data.items() if not d]
    if missing: raise SystemExit('no data for %s: run the skill (or use --preview after a compile)' % ', '.join(missing))
    files = {'index.html': page.standalone(iso, title, params).encode('utf-8')}
    for n, d in data.items(): files['data/%s.json' % n] = json.dumps(d, ensure_ascii=False).encode('utf-8')
    for f in sorted(os.listdir(FONTS)): files['fonts/' + f] = open(os.path.join(FONTS, f), 'rb').read()
    return files

TYPES = {'.html': 'text/html; charset=utf-8', '.json': 'application/json; charset=utf-8', '.woff2': 'font/woff2', '.txt': 'text/plain; charset=utf-8'}


class Handler(BaseHTTPRequestHandler):
    server_version = 'model-ranking'
    sys_version = ''

    def do_GET(self, head=False):
        path = self.path.split('?', 1)[0].split('#', 1)[0]
        name = 'index.html' if path in ('/', '/index.html') else path.lstrip('/')
        try:
            files = build()
        except SystemExit as e:
            return self.send_error(503, str(e))
        if name not in files: return self.send_error(404)   # only the files built above, nothing from disk by path
        body = files[name]
        self.send_response(200)
        self.send_header('Content-Type', TYPES[os.path.splitext(name)[1]])
        self.send_header('Content-Length', str(len(body)))
        self.send_header('Cache-Control', 'no-cache')
        self.send_header('X-Content-Type-Options', 'nosniff')
        self.send_header('Referrer-Policy', 'no-referrer')
        if name.endswith('.html'): self.send_header('Content-Security-Policy', CSP)
        self.end_headers()
        if not head: self.wfile.write(body)

    def do_HEAD(self):
        self.do_GET(head=True)

    def log_message(self, fmt, *a):
        if '--quiet' not in sys.argv: sys.stderr.write('%s %s\n' % (self.log_date_time_string(), fmt % a))


if __name__ == '__main__':
    out = arg('--export')
    if out:
        files = build()
        os.makedirs(os.path.join(out, 'data'), exist_ok=True); os.makedirs(os.path.join(out, 'fonts'), exist_ok=True)
        for name, body in files.items():
            open(os.path.join(out, name), 'wb').write(body)
        print('exported to', os.path.abspath(out), sorted(files))
        raise SystemExit(0)
    host, port = arg('--host', '127.0.0.1'), int(arg('--port', '8730'))
    build()   # fail early when there is no data
    srv = ThreadingHTTPServer((host, port), Handler)
    print('serving http://%s:%d/ (%s, Ctrl+C to stop)' % ('localhost' if host == '127.0.0.1' else host, port,
                                                         'preview of work/out' if PREVIEW else 'data/state.json'))
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        pass
