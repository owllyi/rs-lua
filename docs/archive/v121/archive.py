from pathlib import Path
import zipfile
with zipfile.ZipFile('V12-followup.zip','w',8) as z:
 for p in Path('.').iterdir():
  if p.is_file() and p.name!='sample.lua' and (p.suffix in ('.lua','.lst','.csv','.txt','.json','.md','.py','.sh','.patch') or p.name in ['gate','cc']):z.write(p)
with zipfile.ZipFile('V12-followup.zip') as z:assert z.testzip()==None
