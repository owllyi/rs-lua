import pathlib,subprocess,sys,tempfile
with tempfile.TemporaryDirectory() as d:
    p=pathlib.Path(d)/'cg'
    for label,h in zip(['V6','typed','int'],sys.argv[1:],strict=True):
        for n in [100,5100]:
            cmd=['valgrind','-q','--tool=callgrind','--compress-strings=no','--callgrind-out-file='+str(p),h,'-E','-']
            subprocess.run(cmd,input=f'local t=table.create(0,8192) for i=1,{n} do t[-i]=i end assert(t[-{n}]=={n})',text=True,check=True)
            counts={}
            fn=''
            for line in p.read_text().splitlines():
                if line.startswith('cfn='): fn=line[4:].split("'")[0].split('::')[-1]
                if line.startswith('calls=') and fn in ('write_slot','findint','main','assign'):
                    counts[fn]=counts.get(fn,0)+int(line[6:].split()[0])
            print(label,n,p.read_text().split('summary: ')[1].split()[0],counts)
