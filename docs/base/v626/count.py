import pathlib,subprocess,sys,tempfile,csv
src=pathlib.Path(sys.argv[1]).read_text()
w=csv.writer(sys.stdout,lineterminator='\n')
w.writerow(['case','host','reps','Ir','finish_integer_miss'])
with tempfile.TemporaryDirectory() as d:
    p=pathlib.Path(d)/'cg'
    for case in ('wide','orders','hot','combat','pool'):
        for n in (1,8):
            ref=None
            for label,h in zip(['V6','split'],sys.argv[2:],strict=True):
                cmd=['valgrind','-q','--tool=callgrind','--compress-strings=no','--callgrind-out-file='+str(p),h,'-E','-']
                out=subprocess.check_output(cmd,input=f"local case,reps='{case}',{n}\n"+src,text=True).split()[:2]
                if ref is None: ref=out
                assert out==ref
                count=0
                fn=''
                data=p.read_text()
                for line in data.splitlines():
                    if line.startswith('cfn='): fn=line[4:].split("'")[0].split('::')[-1]
                    if line.startswith('calls=') and fn=='finish_integer_miss': count+=int(line[6:].split()[0])
                w.writerow([case,label,n,data.split('summary: ')[1].split()[0],count])
                sys.stdout.flush()
