"""Extract only pinned source files. Run inside a fresh scratch directory."""
import hashlib
import io
from pathlib import Path
import re
import tarfile
import zipfile


def emit(root, name, data):
    if '..' in name or name.startswith('/') or not name.endswith(('.lua', '.c', '.h')):
        return
    path = root / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)


for line in Path(__file__).with_name('SHA256SUMS').read_text().splitlines():
    digest, filename = line.split()
    rock = Path(filename).read_bytes()
    if hashlib.sha256(rock).hexdigest() != digest:
        raise ValueError(filename)
    root = Path(re.split(r'-(?=\d)', filename)[0])
    with zipfile.ZipFile(io.BytesIO(rock)) as archive:
        for name in archive.namelist():
            data = archive.read(name)
            if name.endswith(('.tgz', '.tar.gz', '.tar.bz2')):
                with tarfile.open(fileobj=io.BytesIO(data)) as tar:
                    for member in tar:
                        if member.isfile():
                            emit(root, member.name, tar.extractfile(member).read())
            elif name.endswith('.zip'):
                with zipfile.ZipFile(io.BytesIO(data)) as inner:
                    for member in inner.namelist():
                        emit(root, member, inner.read(member))
            else:
                emit(root, name, data)
