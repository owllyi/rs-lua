import subprocess,sys,pathlib,tempfile
src=pathlib.Path(sys.argv[1]).read_text()
with tempfile.TemporaryDirectory() as d:
    p=pathlib.Path(d)/'out'
    for label,host in zip(['C','V6','common','combined'],sys.argv[2:],strict=True):
        data=[]
        for n in (1,8):
            out=subprocess.check_output(['valgrind','--tool=callgrind','-q','--callgrind-out-file='+str(p),host,'-E','-'],input=f"local case,reps='combat',{n}\n"+src,text=True)
            data.append(int(p.read_text().split('summary: ')[1].split()[0]))
            print(label,n,*out.split()[:2],data[-1])
        print(label,'Ir/repetition',round((data[1]-data[0])/7))
