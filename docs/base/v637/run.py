from pathlib import Path
src=Path('../v636/driver.py').read_text()
src=src.replace('B=b','trial=b').replace("for h in ['C','V6']:","for h in ['C','V6','trial']:").replace('checked_entry resolve_other','checked_entry call_at resolve_other').replace("'probe.c'","'../v636/probe.c'")
exec(compile(src,'../v636/driver.py','exec'))
