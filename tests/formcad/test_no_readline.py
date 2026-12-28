import json

import pytest

TOOL = "formcad/tools/update_record.py"
PREFLIGHT = "formcad/tools/preflight.py"
LINUX = "x86_64-unknown-linux-gnu"
MAC = "aarch64-apple-darwin"
RELEASES = {"kernel": "8.0.1-99", "mesher": "6.2.2608-99", "bim": "0.9.0-99"}
RECORDS = {"kernel": "occt-licence.json", "mesher": "mesher-licence.json", "bim": "bim-licence.json"}
DYNLOAD = "_internal/python3.12/lib-dynload/"
FORBIDDEN = [
    "_internal/libreadline.so.8",
    "_internal/libhistory.so.8",
    "_internal/libgdbm.so.6",
    DYNLOAD + "readline.cpython-312-x86_64-linux-gnu.so",
    DYNLOAD + "_gdbm.cpython-312-x86_64-linux-gnu.so",
]


@pytest.fixture
def record_build(tmp_path, repo_root, run_tool):
    def run(kind, extra=(), triple=LINUX):
        stage = tmp_path / "stage"
        for rel in (f"formcad-{kind}", "_internal/jedi/third_party/typeshed/stdlib/readline.pyi", "_internal/fix_xreadlines.pyi", "_internal/libtinfo.so.6", *extra):
            path = stage / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(b"file of the test build\n")
        staged = run_tool(repo_root / "formcad/tools/stage_notices.py", "--kind", kind, "--stage", stage, "--release", RELEASES[kind], "--triple", triple)
        assert staged.returncode == 0, staged.stderr
        record = tmp_path / RECORDS[kind]
        record.write_bytes((repo_root / "formcad" / "records" / RECORDS[kind]).read_bytes())
        return run_tool(repo_root / TOOL, "--kind", kind, "--record", record, "--triple", triple, "--stage", stage, "--release", RELEASES[kind]), record, stage

    return run


@pytest.mark.parametrize("kind", RELEASES)
@pytest.mark.parametrize("path", FORBIDDEN)
def test_a_build_with_readline_or_gdbm_is_not_recorded(record_build, repo_root, kind, path):
    result, record, _stage = record_build(kind, [path])
    assert result.returncode != 0
    assert path in result.stderr
    assert record.read_bytes() == (repo_root / "formcad" / "records" / RECORDS[kind]).read_bytes()


@pytest.mark.parametrize("kind", RELEASES)
def test_a_clean_build_is_recorded_under_the_next_number(record_build, kind):
    result, record, stage = record_build(kind)
    assert result.returncode == 0, result.stderr
    data = json.loads(record.read_text(encoding="utf-8"))
    assert data["release"] == RELEASES[kind]
    assert list(data["targets"]) == [LINUX]
    assert "libreadline*" in data["licence_gates"]["forbidden_names"]
    assert "Readline" not in (stage / "THIRD-PARTY-NOTICES.txt").read_text(encoding="utf-8")


def test_the_readline_module_stays_out_of_the_macos_build_too(record_build):
    result, _record, _stage = record_build("mesher", [DYNLOAD + "readline.cpython-312-darwin.so"], triple=MAC)
    assert result.returncode != 0
    assert "readline.cpython-312-darwin.so" in result.stderr


@pytest.mark.parametrize("where", ["files", "system_libraries_needed"])
def test_preflight_refuses_a_record_that_breaks_its_own_gate(record_build, repo_root, run_tool, tmp_path, where):
    result, record, _stage = record_build("mesher")
    assert result.returncode == 0, result.stderr
    folder = tmp_path / "records"
    folder.mkdir()
    for name in ("occt-licence.json", "bim-licence.json", "dwg-licence.json"):
        (folder / name).write_bytes((repo_root / "formcad" / "records" / name).read_bytes())
    data = json.loads(record.read_text(encoding="utf-8"))
    target = data["targets"][LINUX]
    for clean in (True, False):
        if not clean:
            target[where].append("libreadline.so.8" if where != "files" else {"path": "_internal/libreadline.so.8", "sha256": "ab" * 32, "bytes": 1})
        (folder / "mesher-licence.json").write_text(json.dumps(data), encoding="utf-8")
        checked = run_tool(repo_root / PREFLIGHT, "--records", folder)
        assert (checked.returncode == 0) is clean, checked.stdout + checked.stderr
    assert "libreadline.so.8 must not be in this release" in checked.stdout
