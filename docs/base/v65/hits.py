"""Diagnostic binary only. Insert eprintln!("FOLD"); after let mut sum in fold.rs."""
import subprocess,sys,tempfile
from pathlib import Path
sys.path.insert(0,"tools")
from v5_matrix import pipelines,WORKLOADS,restrict
scripts=pipelines(Path(sys.argv[1]))
exe=Path(sys.argv[2]).resolve()
with tempfile.TemporaryDirectory() as temp:
    for case in list(WORKLOADS)+["orders","callback"]:
        args=["tests/runtime_matrix.lua",case]
        if case in scripts:
            args=["-e",scripts[case]]
        elif case in ("orders","callback"):
            args=[Path(__file__).parent/"orders.lua",case]
        p=subprocess.run([exe,"-E",*args],cwd=temp if case in scripts else None,
                         preexec_fn=restrict if case in scripts else None,
                         capture_output=True,check=True,timeout=30,text=True)
        lines=p.stderr.splitlines()
        assert all(line=="FOLD" for line in lines)
        print(case,len(lines))
