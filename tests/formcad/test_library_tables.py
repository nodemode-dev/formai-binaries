import json

import pytest

STAGE = "formcad/tools/stage_notices.py"
LINUX = "x86_64-unknown-linux-gnu"
RECORDS = {"kernel": "occt-licence.json", "mesher": "mesher-licence.json", "bim": "bim-licence.json"}
LEFT_OUT = {
    "kernel": {"libreadline.so.8", "libtk8.6.so", "libtcl8.6.so", "libXft.so.2", "libXss.so.1", "libXrender.so.1", "libXext.so.6"},
    "mesher": {"libreadline.so.8"},
    "bim": {"libreadline.so.8"},
}
WORKS = {
    "kernel": {
        "libTKernel-2f987288.so.8.0.1": "OpenCascade Technology",
        "FreeImage-eca0c6b310427996d0facb6b3811d370.dll": "FreeImage",
        "raw-4406ceb5271df80f8a6e4fdd4a48cf2c.dll": "LibRaw",
        "libjpegxr-d3532616.so.0.0.0": "jxrlib",
        "libjpeg-e87d2658.so.62.2.0": "libjpeg-turbo",
        "libz.1.3.1.zlib-ng.dylib": "zlib-ng",
        "libz.1.3.2.dylib": "zlib",
        "libbz2-a1e77c99.so.1.0.6": "bzip2",
        "libbz2.so.1.0": "bzip2",
        "libIex-2_2-8dec6053.so.12.0.0": "OpenEXR and IlmBase 2",
        "libIex.33.3.4.15.dylib": "OpenEXR 3",
        "libc++.1.0.dylib": "LLVM C++ library",
        "libomp.dylib": "LLVM OpenMP runtime",
        "VCOMP140.DLL": "Microsoft Visual C++",
    },
    "mesher": {
        "togl.dll": "Togl",
        "libtogl.a": "Togl",
        "ngcore.dll": "Netgen",
        "TKernel.dll": "OpenCascade Technology",
        "libGLU-ff1477cc.so.1.3.1": "GLU",
        "libXmu-2efeaddd.so.6.2.0": "X.Org",
        "libICE.so.6": "X.Org",
    },
}


def published(repo_root, kind):
    record = json.loads((repo_root / "formcad" / "records" / RECORDS[kind]).read_text(encoding="utf-8"))
    return {triple: [e["path"] for e in target["files"]] for triple, target in record["targets"].items()}


@pytest.fixture
def fcbin(load_module):
    return load_module("formcad/tools/fcbin.py")


@pytest.mark.parametrize("kind", RECORDS)
def test_every_library_of_the_published_archives_has_a_row(repo_root, fcbin, kind):
    parts = json.loads((repo_root / "formcad" / "templates" / f"libraries-{kind}.json").read_text(encoding="utf-8"))["parts"]
    files = published(repo_root, kind)
    assert len(files) == 4
    unknown = {p.rsplit("/", 1)[-1] for paths in files.values() for p in paths if fcbin.is_library(p) and fcbin.part_of(p, parts) is None}
    assert unknown <= LEFT_OUT[kind]


@pytest.mark.parametrize("kind", WORKS)
def test_library_files_are_named_after_the_right_work(repo_root, fcbin, kind):
    parts = json.loads((repo_root / "formcad" / "templates" / f"libraries-{kind}.json").read_text(encoding="utf-8"))["parts"]
    found = {name: (fcbin.part_of("_internal/" + name, parts) or {"name": ""})["name"] for name in WORKS[kind]}
    assert {n: w for n, w in found.items() if not (w == WORKS[kind][n] or w.startswith(WORKS[kind][n] + " "))} == {}


@pytest.mark.parametrize("kind", WORKS)
def test_the_archive_lists_each_library_and_reports_one_nobody_knows(repo_root, run_tool, tmp_path, kind):
    libraries = ["_internal/" + name for name in WORKS[kind]]
    for rel in [*libraries, "_internal/libtk8.6.so", "_internal/libnobody.so.1"]:
        path = tmp_path / rel
        path.parent.mkdir(exist_ok=True)
        path.write_bytes(b"library")
    args = ("--kind", kind, "--stage", tmp_path, "--release", "9.1.0", "--triple", LINUX)
    told = run_tool(STAGE, *args)
    assert told.returncode == 0 and "::warning::2 shared libraries have no row" in told.stdout
    known, _, unknown = (tmp_path / "SHARED-LIBRARIES.txt").read_text(encoding="utf-8").partition("Not matched to a work yet")
    assert all(f"\n  {rel}\n" in known for rel in libraries)
    assert "_internal/libtk8.6.so" in unknown and "_internal/libnobody.so.1" in unknown
    strict = run_tool(STAGE, *args, "--strict")
    assert strict.returncode != 0 and "libnobody.so.1" in strict.stderr
