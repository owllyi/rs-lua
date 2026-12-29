"""Standalone Lua 5.5 CPU benchmark. Run trusted interpreters and fixtures only."""
import argparse, csv, hashlib, json, os, platform, random, subprocess, tempfile
from pathlib import Path

GROUPS = dict(game="combat spatial", ai="path behavior", network="packet routing",
              data="orders join", numeric="matrix motion", serialization="records csv",
              text="logs template", config="config parseini", objects="objects closure",
              async_jobs="scheduler events", memory="churn pool", language="ast compile")
LIBS = dict(dkjson="dkjson/*/dkjson.lua", base64="base64/*/base64.lua",
            fifo="fifo/*/fifo.lua", toml="lua-toml/*/toml.lua")
EXTRA = dict(classic="classic/*/classic.lua",queue="queue/*/queue.lua",
             semver="semver/*/semver.lua",middleclass="middleclass/*/middleclass.lua")
SOURCE = Path(__file__).with_name("cases.lua").read_text(encoding="utf8")

def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def invoke(exe, case, reps, lib=None):
    init = f"local case,reps='{case}',{reps}\n"
    if lib:
        path = lib.as_posix().encode()
        literal = ''.join('\\%03d' % b for b in path)
        init += f'local m=assert(loadfile("{literal}","t"))("{lib.stem}")\n'
    with tempfile.TemporaryDirectory() as wd:
        p = subprocess.run([exe, "-E", "-"], input=init+SOURCE, text=True,
                           capture_output=True, cwd=wd, timeout=30, check=False,
                           env={**os.environ,"LC_ALL":"C"})
    if p.returncode or len(p.stdout.split())!=3:
        raise RuntimeError((exe,case,p.stderr[:400],p.stdout[:100]))
    warm,value,sec=p.stdout.split()
    return (warm,value),float(sec)*1000,p.stderr

def balanced_orders(hosts, rounds, rng):
    """Randomized Williams squares. Odd sizes need reversed rows as well."""
    n = len(hosts)
    block = n if n % 2 == 0 else 2*n
    if n < 2 or rounds % block:
        raise ValueError(f"balanced order requires a multiple of {block} rounds")
    offsets = [0] + [(i+1)//2 if i%2 else -(i//2) for i in range(1,n)]
    schedule = []
    for _ in range(rounds//block):
        labels = rng.sample(list(hosts), n)
        rows = [[labels[(start+i) % n] for i in offsets] for start in range(n)]
        if n % 2:
            rows += [row[::-1] for row in rows]
        rng.shuffle(rows)
        schedule.extend(rows)
    return schedule


def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument("out",type=Path)
    ap.add_argument("hosts",nargs="+",help="label=path, first host is reference")
    ap.add_argument("--pack",type=Path)
    ap.add_argument("--extra",action="store_true")
    ap.add_argument("--stress",action="store_true")
    ap.add_argument("--cpus",default="auto,auto")
    ap.add_argument("--rounds",type=int,default=10)
    ap.add_argument("--ms",type=float,default=12)
    ap.add_argument("--balanced", action="store_true",
                    help="balance host position and predecessor per case and CPU")
    ap.add_argument("--seed", type=int, default=6501)
    args=ap.parse_args()
    hosts={k:Path(v).resolve(strict=True) for k,v in (x.split("=",1) for x in args.hosts)}
    if len(hosts)!=len(args.hosts) or len(hosts)<2 or args.rounds<1 or not (0<args.ms<10000):
        ap.error("use distinct labels, at least two hosts and positive rounds/ms")
    groups=GROUPS.copy()
    libs={}
    if args.stress: groups["stress"]="small hot wide skew"
    if args.extra and not args.pack: ap.error("--extra requires --pack")
    if args.pack:
        for name,pattern in (LIBS | (EXTRA if args.extra else {})).items():
            lib,=args.pack.glob(pattern)
            libs[name]=lib.resolve()
        groups["libraries"]=" ".join(libs)
    cases={c:g for g,s in groups.items() for c in s.split()}
    if args.balanced:
        try:
            balanced_orders(hosts, args.rounds, random.Random(args.seed))
        except ValueError as error:
            ap.error(str(error))
    args.out.mkdir(parents=True,exist_ok=False)
    cpus=args.cpus.split(",")
    meta=dict(balanced=args.balanced,seed=args.seed,runner=digest(Path(__file__)),hosts={k:digest(v) for k,v in hosts.items()},cpus=cpus,rounds=args.rounds,
              platform=platform.platform(),source=hashlib.sha256(SOURCE.encode()).hexdigest(),
              fixtures={k:digest(v) for k,v in libs.items()},cases=cases,target_ms=args.ms)
    (args.out/"meta.json").write_text(json.dumps(meta,indent=2)+"\n")
    expected={}
    counts={}
    with (args.out/"time.csv").open("w",newline="") as f:
        w=csv.writer(f,lineterminator="\n")
        w.writerow("batch round case host reps warm checksum ms".split())
        for batch,cpu in enumerate(cpus):
            if cpu!="auto": os.sched_setaffinity(0,{int(cpu)})
            rng=random.Random(args.seed+batch)
            order_rng=random.Random(f"order/{args.seed}/{batch}")
            schedules = {c: balanced_orders(hosts, args.rounds, order_rng)
                         for c in cases} if args.balanced else {}
            for n in range(args.rounds):
                for case in rng.sample(list(cases),len(cases)):
                    lib=libs.get(case)
                    if case not in counts:
                        _,ms,err=invoke(next(iter(hosts.values())),case,8,lib)
                        if err: raise RuntimeError(err)
                        counts[case]=max(1,min(10000,round(args.ms*8/max(ms,0.01))))
                    reps=counts[case]
                    order = rng.sample(list(hosts),len(hosts))
                    if args.balanced:
                        order = schedules[case][n]
                    for h in order:
                        check,ms,err=invoke(hosts[h],case,reps,lib)
                        if err or ms<=0 or expected.setdefault(case,check)!=check:
                            raise RuntimeError((case,h,err,check,expected.get(case)))
                        w.writerow([batch,n,case,h,reps,*check,round(ms,6)])
                    f.flush()
if __name__=="__main__":
    main()
