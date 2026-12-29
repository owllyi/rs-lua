import json,hashlib
from pathlib import Path
m=json.load(open('data/suite/meta.json'))
for ver,names in [('v111','base key meta mem'),('v112','split field'),('v113','call frame resume combo')]:
 old=json.load(open('../'+ver+'/data/one/meta.json'))
 for h in names.split():
  digest=hashlib.sha256(Path('bin/'+h).read_bytes()).hexdigest()
  assert m['hosts'][h]==old['hosts'][h]==digest
  print(ver,h,digest)
assert m['hosts']['C']==json.load(open('../v110/data/one/meta.json'))['hosts']['C']
