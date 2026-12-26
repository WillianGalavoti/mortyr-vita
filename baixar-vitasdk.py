"""Baixa o VitaSDK para Windows e as bibliotecas usadas pelo port, confere o SHA-256 e
monta tudo em vitasdk/. O SDL2 com vitaGL e compilado a parte (docs/12-vita.md).
Uso: python baixar-vitasdk.py [PASTA]   (padrao: vitasdk/ ao lado deste arquivo)"""
import hashlib
import os
import sys
import tarfile
import urllib.request

BASE = "https://github.com/vitasdk/"
SDK = "autobuilds/releases/download/sdk-snapshot-20261220.1024.1/vitasdk-bootstrap-x86_64-w64-mingw32.tar.bz2"
PACKAGES = "packages/releases/download/master/"
# A pasta "master" e refeita de tempos em tempos: se o SHA-256 mudar, confira a versao nova.
FILES = {
    SDK: "d56c5faa3eb19104d6d9a2d0c04df2e20eab00f289963272ba807a116892b8a2",
    PACKAGES + "vitaGL.tar.xz": "752bd2974afbcaf471600acd5ca27e480522e3d9bd4f5628c76254ff2a8d8caa",
    PACKAGES + "vitaShaRK.tar.xz": "704af0538cf0bd8b55af33b69e807e903589244460a6797fb85c7ac8553dfd30",
    PACKAGES + "SceShaccCgExt.tar.xz": "ded53f55e59a39b32cc1167d8a00f46b239e9844eb8a65870d3dba2f30fa88ba",
    PACKAGES + "libmathneon.tar.xz": "a27601332424dd1e1ba595102a1be9095176b592213d30fec37af3c3510248c0",
    PACKAGES + "taihen.tar.xz": "afced213d9d308a665ef91809fd728614a92ec31b2fcf61cf1f6a3e98bec4014",
}


def fetch(path, sha, folder):
    name = os.path.join(folder, path.rsplit("/", 1)[1])
    if not os.path.exists(name):
        print("baixando", BASE + path)
        req = urllib.request.Request(BASE + path, headers={"User-Agent": "python-urllib"})
        with urllib.request.urlopen(req, timeout=60) as r, open(name + ".parte", "wb") as o:
            while block := r.read(1 << 20):
                o.write(block)
        os.replace(name + ".parte", name)
    with open(name, "rb") as f:
        if hashlib.file_digest(f, "sha256").hexdigest() != sha:
            raise SystemExit(f"SHA-256 diferente: {name}")
    return name


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    out = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else os.path.join(here, "vitasdk"))
    cache = out + "-baixados"
    os.makedirs(cache, exist_ok=True)
    for path, sha in FILES.items():
        name = fetch(path, sha, cache)
        with tarfile.open(name) as t:
            if path == SDK:
                # O pacote traz uma pasta vitasdk/ na raiz.
                for m in t.getmembers():
                    m.name = m.name.removeprefix("./").partition("/")[2]
                    if m.islnk():
                        m.linkname = m.linkname.removeprefix("./").partition("/")[2]
                    if m.name:
                        t.extract(m, out, filter="tar")
            else:
                t.extractall(os.path.join(out, "arm-vita-eabi"), filter="data")
        print("pronto:", os.path.basename(name))
    print("VITASDK =", out)


main()
