from pathlib import Path
import zipfile,hashlib
files={str(p):p.read_bytes() for root in ['data','logs'] for p in Path(root).rglob('*') if p.is_file()}
for p in Path('.').iterdir():
 if p.suffix in ['.sh','.py','.lua','.md','.patch','.ld']:files[str(p)]=p.read_bytes()
files['layout-cc']=Path('layout-cc').read_bytes()
files['anchor-cc']=Path('anchor-cc').read_bytes()
files['LICENSE']=Path('/lab/rs-lua/LICENSE').read_bytes()
files['SHA256SUMS']=''.join(hashlib.sha256(v).hexdigest()+'  '+k+'\n' for k,v in files.items()).encode()
with zipfile.ZipFile('evidence.zip','w',zipfile.ZIP_DEFLATED) as z:
 for k,v in files.items():z.writestr(k,v)
with zipfile.ZipFile('evidence.zip') as z:assert z.testzip() is None
