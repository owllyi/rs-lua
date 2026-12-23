"""Check rejection of invalid VM transitions without compiling them into the VM."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
PROBES = {
    "stale_window": ("E0382", "fn stale(w: Window) { w.retire(); w.retire(); }"),
    "unproved_index": ("E0133", "fn unproved(w: Window, n: usize) { let _ = w.register(n); }"),
    "forged_pc": ("E0603", "fn forged_pc() { let _ = super::code::SavedPc(std::ptr::null()); }"),
    "forged_program": ("E0603", "fn forged_program() { let _ = validate::Program(std::ptr::null()); }"),
    "unproved_transfer": ("E0133", "fn transfer(mut c: Code<'_>) { c.transfer(&[], 1); }"),
    "unproved_fetch": ("E0133", "fn unproved_fetch(mut c: Code<'_>) { let _ = c.fetch_present(&[]); }"),
    "unproved_dispatch": ("E0133", "fn dispatch(i: Instruction) { let _ = validate::dispatch_opcode(i); }"),
    "unproved_successor": ("E0133", "fn successor(pc: super::SavedPc, p: &validate::Publication) { let _ = Code::after_call(&[], pc, p); }"),
    "forged_return": ("E0603", "fn forged_return() { let _ = ldo::Returned(None); }"),
    "replayed_install": ("E0382", "fn replay(i: ldo::Installed) { i.into_frame(); i.into_frame(); }"),
    "forged_install": ("E0603", "fn forged_install() { let _ = ldo::Installed(std::ptr::null_mut(), std::ptr::null_mut()); }"),
}


def check(work):
    result = subprocess.run(
        ["cargo", "check", "--offline", "--locked", "--lib", "--message-format=json"],
        cwd=work, env=dict(os.environ, CARGO_TARGET_DIR=str(work / "target")),
        text=True, capture_output=True, timeout=120)
    errors = []
    for line in result.stdout.splitlines():
        msg = json.loads(line).get("message")
        if not msg or msg["level"] != "error":
            continue
        code = (msg["code"] or {}).get("code")
        for span in msg["spans"]:
            if span["is_primary"]:
                errors.append((code, span["file_name"], span["line_start"]))
    if bool(result.returncode) != bool(errors):
        raise RuntimeError(result.stderr)
    return errors


def main():
    with tempfile.TemporaryDirectory(prefix="v6-types-") as tmp:
        work = Path(tmp)
        for name in ("src", "rust-macros", "examples"):
            shutil.copytree(ROOT / name, work / name)
        for name in ("Cargo.toml", "Cargo.lock", "build.rs", "rust-toolchain.toml"):
            shutil.copyfile(ROOT / name, work / name)
        if errors := check(work):
            raise RuntimeError(f"Unmodified project failed to compile: {errors}")
        path = Path("src/core/lvm/runtime/execute.rs")
        source = (work / path).read_text().rstrip() + "\n"
        expected = []
        for code, example in PROBES.values():
            expected.append((code, str(path), source.count("\n") + 1))
            source += example + "\n"
        (work / path).write_text(source)
        found = check(work)
        if sorted(found) != sorted(expected):
            raise RuntimeError(f"Expected {expected}, got {found}")
        for name in PROBES:
            print("PASS", name)


if __name__ == "__main__":
    main()
