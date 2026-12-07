"""Fetch the official Electron runtime with a bounded-memory download."""
import hashlib
import json
from pathlib import Path
import urllib.request
import zipfile

root = Path(__file__).resolve().parent.parent
package = root / 'node_modules/electron'
version = json.loads((package / 'package.json').read_text(encoding='utf-8'))['version']
filename = f'electron-v{version}-win32-x64.zip'
archive = root / 'release' / filename
archive.parent.mkdir(exist_ok=True)
expected = json.loads((package / 'checksums.json').read_text(encoding='utf-8'))[filename]
def digest(file):
    result = hashlib.sha256()
    with file.open('rb') as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b''):
            result.update(chunk)
    return result.hexdigest()
if not archive.exists() or digest(archive) != expected:
    url = f'https://github.com/electron/electron/releases/download/v{version}/{filename}'
    print('Downloading official Electron runtime', flush=True)
    with urllib.request.urlopen(url, timeout=120) as response, archive.open('wb') as output:
        while chunk := response.read(256 * 1024):
            output.write(chunk)
    if digest(archive) != expected:
        raise ValueError('Runtime checksum mismatch')
target = (package / 'dist').resolve()
target.mkdir(exist_ok=True)
with zipfile.ZipFile(archive) as bundle:
    for member in bundle.infolist():
        destination = (target / member.filename).resolve()
        if not destination.is_relative_to(target):
            raise ValueError('Archive member escapes destination')
        bundle.extract(member, target)
(package / 'path.txt').write_text('electron.exe', encoding='utf-8')
print('Electron runtime checksum verified and extracted.', flush=True)
