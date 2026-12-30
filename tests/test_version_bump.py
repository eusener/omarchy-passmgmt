#!/usr/bin/env python3
"""Testes do bin/version-bump num repositório git temporário. Roda com
`python3 tests/test_version_bump.py` (e pelo `just check`)."""
import os
import shutil
import subprocess
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

FILES = {
    "VERSION": "0.1.0\n",
    "Cargo.toml": '[workspace]\nmembers = ["crates/core"]\n\n[workspace.package]\nversion = "0.1.0"\nedition = "2024"\n',
    "crates/core/Cargo.toml": '[package]\nname = "omapasswd-core"\nversion.workspace = true\n\n[dependencies]\n'
                              'omapasswd-proto = { version = "0.1.0", path = "../proto" }\nshake = "0.1.0"\n',
    "Cargo.lock": '[[package]]\nname = "omapasswd-core"\nversion = "0.1.0"\n\n[[package]]\nname = "shake"\nversion = "0.1.0"\n',
    "desktop-next/Cargo.toml": '[workspace]\nmembers = ["crates/ui"]\n\n[workspace.package]\nversion = "0.1.0"\n\n'
                               '[workspace.dependencies]\ngpui-kit = "=0.1.0"\n',
    "desktop-next/Cargo.lock": '[[package]]\nname = "gpui-kit"\nversion = "0.1.0"\n\n[[package]]\nname = "omapasswd-next-ui"\nversion = "0.1.0"\n\n'
                               '[[package]]\nname = "omapasswd-proto"\nversion = "0.1.0"\n',
    "extension/package.json": '{\n  "name": "omapasswd-extension",\n  "version": "0.1.0",\n  "dependencies": {}\n}\n',
    "extension/package-lock.json": '{\n  "name": "x",\n  "version": "0.1.0",\n  "packages": {\n    "": {\n      "version": "0.1.0"\n'
                                   '    },\n    "node_modules/a": {\n      "version": "0.1.0"\n    }\n  }\n}\n',
    "deploy/compose.dokploy.yaml": "services:\n  server:\n    image: ghcr.io/eusener/omapasswd-server:${OMAPASSWD_VERSION:-0.1.0}\n",
    "pkgbuild/PKGBUILD": "pkgname=omapasswd\npkgver=0.1.0\npkgrel=3\n",
    "pkgbuild/desktop-next/PKGBUILD": "pkgname=omapasswd-desktop-next\npkgver=0.1.0\npkgrel=2\ndepends=('omapasswd>=0.1.0')\n",
}


class VersionBump(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp()
        for path, text in FILES.items():
            full = os.path.join(self.dir, path)
            os.makedirs(os.path.dirname(full), exist_ok=True)
            with open(full, "w", encoding="utf-8") as f:
                f.write(text)
        os.makedirs(os.path.join(self.dir, "bin"))
        shutil.copy(os.path.join(ROOT, "bin", "version-bump"), os.path.join(self.dir, "bin", "version-bump"))
        self.git("init", "-q")
        self.git("config", "user.email", "teste@exemplo.com")
        self.git("config", "user.name", "Teste")
        self.git("add", ".")
        self.git("commit", "-qm", "início")
        self.git("tag", "v0.1.0")

    def tearDown(self):
        shutil.rmtree(self.dir)

    def git(self, *args):
        return subprocess.run(["git", *args], cwd=self.dir, check=True, capture_output=True, text=True).stdout

    def commit(self, message):
        self.git("commit", "-q", "--allow-empty", "-m", message)

    def bump(self, *args):
        env = dict(os.environ)
        env.pop("OMAPASSWD_NO_BUMP", None)
        return subprocess.run([os.path.join(self.dir, "bin", "version-bump"), *args], cwd=self.dir, env=env,
                              check=True, capture_output=True, text=True).stdout

    def read(self, path):
        with open(os.path.join(self.dir, path), encoding="utf-8") as f:
            return f.read()

    def test_fix_bumps_patch_everywhere(self):
        self.commit("fix: corrige a busca")
        self.bump()
        self.assertEqual(self.read("VERSION"), "0.1.1\n")
        self.assertIn('version = "0.1.1"', self.read("Cargo.toml"))
        self.assertIn('omapasswd-proto = { version = "0.1.1"', self.read("crates/core/Cargo.toml"))
        self.assertIn('shake = "0.1.0"', self.read("crates/core/Cargo.toml"))
        lock = self.read("Cargo.lock")
        self.assertIn('name = "omapasswd-core"\nversion = "0.1.1"', lock)
        self.assertIn('name = "shake"\nversion = "0.1.0"', lock)
        self.assertIn('"version": "0.1.1"', self.read("extension/package.json"))
        pkglock = self.read("extension/package-lock.json")
        self.assertEqual(pkglock.count('"version": "0.1.1"'), 2)
        self.assertIn('"version": "0.1.0"', pkglock)
        self.assertIn("pkgver=0.1.1\npkgrel=1", self.read("pkgbuild/PKGBUILD"))
        self.assertEqual(self.git("log", "-1", "--format=%s").strip(), "chore(release): 0.1.1")
        self.assertEqual(self.git("describe", "--tags").strip(), "v0.1.1")
        self.assertEqual(self.git("status", "--porcelain"), "")

    def test_the_portable_app_follows_the_version(self):
        self.commit("feat: algo no app")
        self.bump()
        manifest = self.read("desktop-next/Cargo.toml")
        self.assertIn('[workspace.package]\nversion = "0.2.0"', manifest)
        self.assertIn('gpui-kit = "=0.1.0"', manifest)
        lock = self.read("desktop-next/Cargo.lock")
        self.assertIn('name = "omapasswd-next-ui"\nversion = "0.2.0"', lock)
        self.assertIn('name = "omapasswd-proto"\nversion = "0.2.0"', lock)
        self.assertIn('name = "gpui-kit"\nversion = "0.1.0"', lock)
        # A versão mínima do omapasswd não acompanha a do pacote.
        self.assertIn("pkgver=0.2.0\npkgrel=1\ndepends=('omapasswd>=0.1.0')", self.read("pkgbuild/desktop-next/PKGBUILD"))
        self.assertEqual(self.git("status", "--porcelain"), "")

    def test_dokploy_image_follows_the_version_in_the_release_commit(self):
        self.commit("feat: algo no servidor")
        self.bump()
        self.assertIn("omapasswd-server:${OMAPASSWD_VERSION:-0.2.0}\n", self.read("deploy/compose.dokploy.yaml"))
        self.assertIn("deploy/compose.dokploy.yaml", self.git("show", "--name-only", "--format=", "v0.2.0").split())

    def test_feat_bumps_minor(self):
        self.commit("fix: um ajuste")
        self.commit("feat(desktop): filtros na barra lateral")
        self.bump()
        self.assertEqual(self.read("VERSION"), "0.2.0\n")

    def test_breaking_bumps_major(self):
        self.commit("feat!: novo formato do cofre")
        self.bump()
        self.assertEqual(self.read("VERSION"), "1.0.0\n")
        self.commit("fix: algo\n\nBREAKING CHANGE: o daemon antigo não abre mais o cofre")
        self.bump()
        self.assertEqual(self.read("VERSION"), "2.0.0\n")

    def test_no_new_commits_keeps_the_version(self):
        out = self.bump()
        self.assertIn("nenhum commit novo", out)
        self.assertEqual(self.read("VERSION"), "0.1.0\n")
        # Logo depois de uma versão, o commit dela não conta.
        self.commit("fix: x")
        self.bump()
        self.bump()
        self.assertEqual(self.read("VERSION"), "0.1.1\n")

    def test_without_identity_uses_the_last_commit_author(self):
        self.git("config", "--unset", "user.email")
        self.git("config", "--unset", "user.name")
        self.commit_as("fix: z")
        env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        env.update(HOME=self.dir, XDG_CONFIG_HOME=self.dir, GIT_CONFIG_NOSYSTEM="1")
        subprocess.run([os.path.join(self.dir, "bin", "version-bump")], cwd=self.dir, env=env, check=True,
                       capture_output=True, text=True)
        self.assertEqual(self.read("VERSION"), "0.1.1\n")
        self.assertEqual(self.git("log", "-1", "--format=%an <%ae>").strip(), "Teste <teste@exemplo.com>")

    def commit_as(self, message):
        self.git("-c", "user.name=Teste", "-c", "user.email=teste@exemplo.com", "commit", "-q", "--allow-empty", "-m", message)

    def test_dry_run_writes_nothing(self):
        self.commit("feat: algo")
        out = self.bump("--dry-run")
        self.assertIn("0.1.0 -> 0.2.0", out)
        self.assertEqual(self.read("VERSION"), "0.1.0\n")
        self.assertEqual(self.git("describe", "--tags").strip().split("-")[0], "v0.1.0")

    def test_unrelated_changes_stay_out_of_the_release_commit(self):
        with open(os.path.join(self.dir, "notas.txt"), "w") as f:
            f.write("rascunho\n")
        self.git("add", "notas.txt")
        self.commit("fix: y")
        with open(os.path.join(self.dir, "pkgbuild/PKGBUILD"), "a") as f:
            pass
        with open(os.path.join(self.dir, "outro.txt"), "w") as f:
            f.write("em andamento\n")
        self.git("add", "outro.txt")
        self.bump()
        files = self.git("show", "--name-only", "--format=", "HEAD").split()
        self.assertNotIn("outro.txt", files)
        self.assertIn("VERSION", files)
        self.assertIn("A  outro.txt", self.git("status", "--porcelain"))


if __name__ == "__main__":
    unittest.main()
