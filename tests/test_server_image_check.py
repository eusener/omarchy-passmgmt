#!/usr/bin/env python3
"""Testes do bin/server-image-check contra um registro falso em HTTP local.
Roda com `python3 tests/test_server_image_check.py` (e pelo `just check`)."""
import http.server
import os
import shutil
import subprocess
import tempfile
import threading
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


class Registry(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.paths.append(self.path)
        if self.path.startswith("/token?"):
            self.server.auth = self.headers.get("Authorization")
            self.reply(self.server.login, self.server.token_body)
        else:
            self.reply(self.server.manifest, b"{}")

    def reply(self, status, body):
        self.send_response(status)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


class ServerImageCheck(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp()
        os.makedirs(os.path.join(self.dir, "bin"))
        shutil.copy(os.path.join(ROOT, "bin", "server-image-check"), os.path.join(self.dir, "bin"))
        with open(os.path.join(self.dir, "VERSION"), "w", encoding="utf-8") as f:
            f.write("1.2.3\n")
        self.server = http.server.HTTPServer(("127.0.0.1", 0), Registry)
        self.server.login, self.server.manifest, self.server.paths = 200, 404, []
        self.server.token_body = b'{"token": "abc"}'
        self.registry = f"http://127.0.0.1:{self.server.server_port}"
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def tearDown(self):
        self.server.shutdown()
        self.server.server_close()
        shutil.rmtree(self.dir)

    def check(self, arg="v1.2.3", registry=None):
        env = {**os.environ, "SERVER_IMAGE_REGISTRY": registry or self.registry,
               "GITHUB_TOKEN": "segredo", "GITHUB_ACTOR": "eu", "no_proxy": "127.0.0.1"}
        return subprocess.run([os.path.join(self.dir, "bin", "server-image-check"), arg], env=env,
                              capture_output=True, text=True)

    def refused(self, result, text):
        self.assertEqual(result.returncode, 1, result.stdout)
        self.assertIn(text, result.stderr)
        self.assertNotIn("Traceback", result.stderr)
        self.assertNotIn("segredo", result.stderr + result.stdout)

    def test_missing_image_is_allowed(self):
        r = self.check()
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("pode publicar", r.stdout)
        self.assertEqual(self.server.paths[-1], "/v2/eusener/omapasswd-server/manifests/1.2.3")
        self.assertTrue(self.server.auth.startswith("Basic "))

    def test_published_version_is_refused(self):
        self.server.manifest = 200
        self.refused(self.check(), "já foi publicada")

    def test_bad_tags_are_refused_before_the_registry(self):
        for tag in ["1.2.3", "v1.2", "main", "v1.2.3-rc1", "v1.2.3\n", ""]:
            self.refused(self.check(tag), "não é vX.Y.Z")
        self.refused(self.check("v1.2.4"), "não bate com VERSION (1.2.3)")
        self.assertEqual(self.server.paths, [])

    def test_doubt_is_refused(self):
        for status in [401, 403, 429, 500]:
            self.server.manifest = status
            self.refused(self.check(), f"respondeu {status} (manifesto)")
        # Um 404 no login não diz nada sobre a imagem.
        for status in [401, 403, 404, 500]:
            self.server.login = status
            self.refused(self.check(), f"respondeu {status} (login)")

    def test_broken_or_absent_registry_is_refused(self):
        self.server.token_body = b"<html>"
        self.refused(self.check(), "não respondeu direito")
        self.server.token_body = b"{}"
        self.refused(self.check(), "não respondeu direito")
        self.refused(self.check(registry="http://127.0.0.1:1"), "não respondeu direito")

    def test_probe_only_reports(self):
        self.server.login = 403
        r = self.check("--probe")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("login respondeu 403", r.stdout)
        self.assertEqual(self.check("--probe", registry="http://127.0.0.1:1").returncode, 0)


if __name__ == "__main__":
    unittest.main()
