"""Collect notices for the actual Windows release dependency graph."""
import os
import re
import subprocess
import zipfile
from pathlib import Path

root = Path(__file__).resolve().parent.parent
os.chdir(root)
cache = Path('target/packaging')
registry = Path(os.environ.get('CARGO_HOME', Path.home()/'.cargo')) / 'registry/src'
folders = sorted(registry.glob('index.crates.io-*'))
graph = subprocess.check_output([
    'cargo','tree','--locked','--offline','--edges','normal','--prefix','none',
    '--format','{p} {l}'
], text=True)
inventory, texts = {}, {}
for line in graph.splitlines():
    name, version, *terms = line.split()
    package = name + '-' + version[1:]
    if name == 'keyflow' or package in inventory:
        continue
    inventory[package] = ' '.join(terms).replace(' (proc-macro)', '').replace('(*)','').strip()
    source = next(base/package for base in folders if (base/package).is_dir())
    files = [p for p in source.iterdir() if re.match('license|copying|notice',p.name,re.I) and p.is_file()]
    if not files and name.startswith('webview2-com'):
        files = [cache/'webview2-rs-LICENSE.txt']
    if not files:
        raise ValueError('No license for '+package)
    for path in sorted(files):
        text = path.read_text(encoding='utf-8-sig').strip()
        texts.setdefault(text, []).append(package)

lines = ['KeyFlow 3.0.0','Third-party components and notices','']
lines.extend(f'{p}   {inventory[p]}' for p in sorted(inventory))
for license_text, packages in texts.items():
    lines.extend(['', '='*72, ', '.join(sorted(packages)), '', license_text])
lines.extend(['', '='*72,'@noble/ciphers 2.5.0',Path('web/cipher-LICENSE.txt').read_text(encoding='utf-8')])
with zipfile.ZipFile(cache/'webview2.zip') as sdk:
    if sdk.read('build/native/x64/WebView2Loader.dll') != Path('dist/WebView2Loader.dll').read_bytes():
        raise ValueError('The loader does not match the SDK')
    lines.extend(['', '='*72,'Microsoft WebView2 SDK 1.0.3650.58'])
    for name in ['LICENSE.txt','NOTICE.txt']:
        lines.extend(['', sdk.read(name).decode('utf-8-sig').replace('\r\n','\n')])
Path('installer/Third-party notices.txt').write_text('\n'.join(lines),encoding='utf-8-sig')
print('Collected notices for',len(inventory),'Rust dependencies and WebView2.')
