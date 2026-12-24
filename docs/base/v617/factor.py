import sys,pathlib,subprocess,tempfile
src=pathlib.Path(sys.argv[1]).read_text()
with tempfile.TemporaryDirectory() as d:
    p=pathlib.Path(d)/'cg'
    for variant in ('base','iter','max','iter_max'):
        code=src
        if 'iter' in variant:
            code=code.replace('for i,u in ipairs(units) do','for i=1,128 do local u=units[i]')
        if 'max' in variant:
            code=code.replace('t.hp=math.max(0,t.hp-20+t.armor)','local hp=t.hp-20+t.armor if hp<0 then hp=0 end t.hp=hp')
        for label,host in zip(['C','V6'],sys.argv[2:],strict=True):
            a=[]
            for n,expected in [(1,'2149965'),(8,'17162088')]:
                out=subprocess.check_output(['valgrind','--tool=callgrind','-q','--callgrind-out-file='+str(p),host,'-E','-'],input=f"local case,reps='combat',{n}\n"+code,text=True)
                assert out.split()[:2]==['2151751',expected]
                a.append(int(p.read_text().split('summary: ')[1].split()[0]))
            print(variant,label,*a,round((a[1]-a[0])/7))
