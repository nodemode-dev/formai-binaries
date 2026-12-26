#!/usr/bin/env python3
import argparse
import hashlib
import io
import sys
import tempfile
import urllib.request
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "client"))
import vectorimport

SETS = {
    "https://dev-www.libreoffice.org/corpus/cdrfuzzer_seed_corpus.zip": ("e65dff25aaa10e112e1be3b76bfdf60d0d7f4d72d22005b2c36ed2e6e18dcb01", 84),
    "https://dev-www.libreoffice.org/corpus/cmxfuzzer_seed_corpus.zip": ("e9c5ac809cf423d7c9d4640939d8e4f3ae664f85df65e380f032b42824bd52da", 1),
}


def main():
    ap = argparse.ArgumentParser(description="read libcdr's own fuzzing seed files with a built program; the files are fetched for the run and never kept")
    ap.add_argument("program")
    program = Path(ap.parse_args().program).resolve()
    failed = False
    for url, (pin, wanted) in SETS.items():
        name = url.rsplit("/", 1)[1]
        try:
            data = urllib.request.urlopen(url, timeout=60).read()
        except OSError as error:
            print(f"{name}: not run, it could not be fetched ({error})")
            continue
        if hashlib.sha256(data).hexdigest() != pin:
            print(f"{name}: not run, it is no longer the set that was pinned")
            continue
        read = 0
        with tempfile.TemporaryDirectory() as folder, zipfile.ZipFile(io.BytesIO(data)) as bundle:
            for number, entry in enumerate(e for e in bundle.infolist() if not e.is_dir()):
                path = Path(folder) / f"{number}.cdr"
                path.write_bytes(bundle.read(entry))
                try:
                    read += bool(vectorimport.read_drawing(path, program=program).pages)
                except vectorimport.VectorImportError as error:
                    print(f"{entry.filename}: {error} {error.detail}")
        print(f"{name}: {read} drawings read, {wanted} expected")
        failed = failed or read < wanted
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
