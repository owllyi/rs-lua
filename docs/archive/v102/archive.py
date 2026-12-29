from pathlib import Path
import hashlib,zipfile
p=Path('.')
paths=[k for k in p.glob('*') if k.is_file() and k.suffix in ('.sh','.py','.md','.patch','.lua')]
for sub in ['data','logs']:
 paths.extend(k for k in Path(sub).rglob('*') if k.is_file() and not str(k).startswith('data/suite/') and not k.name.startswith('invalid-') and k.name!='test')
files={str(k):k.read_bytes() for k in paths}
files['LICENSE-rs-lua.txt']=Path('/lab/rs-lua/LICENSE').read_bytes()
files['SHA256SUMS']=''.join(hashlib.sha256(v).hexdigest()+'  '+k+'\n' for k,v in files.items()).encode()
with zipfile.ZipFile('evidence.zip','w',zipfile.ZIP_DEFLATED) as z:
 for k,v in files.items():z.writestr(k,v)
with zipfile.ZipFile('evidence.zip') as z:assert z.testzip() is None
print(len(files))
