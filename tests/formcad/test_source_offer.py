import io
import json
import re
import tarfile

import pytest

LINUX = "x86_64-unknown-linux-gnu"
WINDOWS = "x86_64-pc-windows-msvc"
NEXT = {"kernel": "8.0.1-99", "mesher": "6.2.2608-99", "bim": "0.9.0-99"}
RECORDS = {"kernel": "occt-licence.json", "mesher": "mesher-licence.json", "bim": "bim-licence.json"}
PACKED = {
    "kernel": {"OpenCascade-8.0.1.tar.gz", "LibRaw-0.19.5-6.el8_10.src.rpm", "LibRaw-0.22.2.tar.gz", "freeimage-3.17.0-5.el8.src.rpm",
               "FreeImage3180.zip", "gcc-8.5.0-28.el8_10.alma.1.src.rpm", "gcc-8.5.0-29.el8_10.alma.1.src.rpm"},
    "mesher": {"Netgen-6.2.2608.tar.gz", "OpenCascade-7.8.1.tar.gz", "gcc-8.5.0-28.el8_10.alma.1.src.rpm"},
}
ASKS_FOR_SOURCE = {
    "kernel": {"OpenCascade Technology": "OpenCascade", "LibRaw": "LibRaw", "FreeImage": "FreeImage", "libquadmath of GCC (inside the wheels)": "GCC", "GCC runtime libraries": "GCC"},
    "mesher": {"Netgen": "Netgen", "OpenCascade Technology (inside the netgen-occt wheel)": "OpenCascade", "libquadmath of GCC (inside the wheels)": "GCC", "GCC runtime libraries": "GCC"},
    "bim": {"IfcOpenShell": "IfcOpenShell", "IfcOpenShell plugins with CGAL compiled in (Linux and macOS only)": "CGAL", "OpenCascade Technology": "OpenCascade", "GMP": "GMP", "MPFR": "MPFR",
            "GEOS (inside the shapely wheel)": "GEOS", "GCC runtime libraries": "GCC", "libquadmath of GCC (inside the numpy wheel)": "GCC"},
}


@pytest.fixture
def next_record(tmp_path, repo_root, run_tool):
    def make(kind, triple=LINUX):
        stage = tmp_path / f"stage-{triple}"
        (stage / "_internal").mkdir(parents=True)
        (stage / (f"formcad-{kind}" + (".exe" if triple == WINDOWS else ""))).write_bytes(b"program")
        record = tmp_path / RECORDS[kind]
        if not record.exists():
            record.write_bytes((repo_root / "formcad" / "records" / RECORDS[kind]).read_bytes())
        where = ("--kind", kind, "--stage", stage, "--release", NEXT[kind], "--triple", triple)
        for tool, extra in (("stage_notices.py", ()), ("update_record.py", ("--record", record))):
            done = run_tool(repo_root / "formcad" / "tools" / tool, *where, *extra)
            assert done.returncode == 0, done.stderr
        return record, stage

    return make


@pytest.mark.parametrize("kind", NEXT)
def test_the_next_release_names_every_source_and_keeps_the_pins_it_had(repo_root, load_module, next_record, kind):
    before = json.loads((repo_root / "formcad" / "records" / RECORDS[kind]).read_text(encoding="utf-8"))["source"]["upstream"]
    record, _stage = next_record(kind)
    next_record(kind, WINDOWS)
    data = json.loads(record.read_text(encoding="utf-8"))
    assert set(data["targets"]) == {LINUX, WINDOWS}
    after = {item["url"]: item for item in data["source"]["upstream"]}
    assert all(after[item["url"]]["sha256"] == item["sha256"] for item in before)
    assert set(after) == {item["url"] for item in load_module("formcad/tools/update_record.py").UPSTREAM[kind]}
    fcbin = load_module("formcad/tools/fcbin.py")
    assert all(re.fullmatch(r"[0-9a-f]{64}", item["sha256"] or "") for item in after.values() if item["url"].endswith(fcbin.SOURCE_FILES))


@pytest.mark.parametrize("kind", ASKS_FOR_SOURCE)
def test_every_work_whose_licence_asks_for_source_has_it_packed(repo_root, load_module, kind):
    upstream = load_module("formcad/tools/update_record.py").UPSTREAM[kind]
    parts = json.loads((repo_root / "formcad" / "templates" / f"libraries-{kind}.json").read_text(encoding="utf-8"))["parts"]
    permissive = re.compile(r"\b(BSD-3-Clause|FTL) OR GPL-2.0-only")
    asks = {p["name"] for p in parts if re.search(r"GPL|CDDL|MPL|FreeImage-Public-License", permissive.sub("", p["licence"]))}
    assert asks == set(ASKS_FOR_SOURCE[kind])
    fcbin = load_module("formcad/tools/fcbin.py")
    packed = " ".join(item["name"] for item in upstream if item["url"].endswith(fcbin.SOURCE_FILES))
    assert all(name in packed for name in ASKS_FOR_SOURCE[kind].values())


@pytest.mark.parametrize("kind", PACKED)
def test_the_source_asset_holds_them_under_their_own_names(load_module, monkeypatch, next_record, tmp_path, kind):
    record, _stage = next_record(kind)
    data = json.loads(record.read_text(encoding="utf-8"))
    for item in data["source"]["upstream"]:
        item["sha256"] = None
    record.write_text(json.dumps(data), encoding="utf-8")
    module = load_module("formcad/tools/pack_release.py")
    monkeypatch.setattr(module.urllib.request, "urlopen", lambda url, timeout=None: io.BytesIO(url.encode()))
    args = type("Args", (), {"kind": kind, "record": str(record), "records_dir": None, "lock": None, "worker_src": []})
    with tarfile.open(module.build_source_asset(args, data, tmp_path)) as bundle:
        held = {name.split("/", 1)[1] for name in bundle.getnames() if name.count("/") == 1}
    assert PACKED[kind] <= held


@pytest.mark.parametrize("kind", PACKED)
def test_the_notice_names_the_packed_versions_and_the_files_that_do_not_say(repo_root, load_module, next_record, kind):
    _record, stage = next_record(kind)
    text = (stage / "THIRD-PARTY-NOTICES.txt").read_text(encoding="utf-8")
    offer = " ".join(text[text.index("Written offer of source code"):].split())
    for item in load_module("formcad/tools/update_record.py").UPSTREAM[kind]:
        if "pypi.org" not in item["url"]:
            assert item["version"] in offer, item["name"]
    assert "complete corresponding source" not in offer
    assert "libgcc_s.so.1 and libstdc++.so.6 of the build system" in offer and "do not say which GCC build they come from" in offer
    if kind == "kernel":
        listed = json.loads((repo_root / "formcad" / "records" / "occt-licence.json").read_text(encoding="utf-8"))["targets"][LINUX]["files"]
        names = {e["path"].rsplit("/", 1)[-1] for e in listed}
        assert all(n in offer and n in names for n in ("libquadmath-96973f99-934c22de.so.0.0.0", "libgfortran-040039e1-0352e75f.so.5.0.0"))


def test_the_kernel_archive_says_what_the_freeimage_public_license_asks_for(next_record):
    record, stage = next_record("kernel")
    notice = " ".join((stage / "THIRD-PARTY-NOTICES.txt").read_text(encoding="utf-8").split())
    assert "under the FreeImage Public License, version 1.0, which is in KERNEL-LIBRARIES-LICENCES.txt" in notice
    assert "The source code of FreeImage is available under the terms of that licence" in notice
    assert "occt-source-8.0.1-99.tar.gz on the release page" in notice
    texts = (stage / "KERNEL-LIBRARIES-LICENCES.txt").read_text(encoding="utf-8")
    assert "3.6. Distribution of Executable Versions." in texts and "EXHIBIT A." in texts
    shipped = [i for i in json.loads(record.read_text(encoding="utf-8"))["source"]["upstream"] if i["name"].startswith("FreeImage")]
    assert {i["version"] for i in shipped} == {"3.17.0-5.el8", "3.18.0"}
    assert {i["licence"] for i in shipped} == {"LicenseRef-FreeImage-Public-License-1.0"}
