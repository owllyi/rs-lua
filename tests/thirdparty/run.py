import sys, subprocess, tempfile, pathlib
from runner import setup, restrict
P = pathlib.Path
if len(sys.argv) != 3:
    raise SystemExit('run.py official candidate')
failed = False
for line in P(__file__).with_name('cases').read_text().splitlines():
    pkg, pat, test = line.split(' ', 2)
    script = setup(pkg, pat) + ';' + test + ';print("ok")'
    print(pkg, end=' ')
    for exe in sys.argv[1:]:
        with tempfile.TemporaryDirectory(dir='.') as d:
            r = subprocess.run([str(P(exe).resolve()), '-E', '-e', script], cwd=d, env={'LC_ALL': 'C'}, stdin=subprocess.DEVNULL, capture_output=True, timeout=4, preexec_fn=restrict)
            if (r.returncode, r.stdout, r.stderr) == (0, b'ok\n', b''):
                print('ok', end=' ')
            else:
                failed = True
                print((r.returncode, r.stdout, r.stderr), end=' ')
    print()
sys.exit(int(failed))
