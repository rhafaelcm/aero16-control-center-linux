#!/usr/bin/env python3
"""Collect redistribution notices from the locked registry sources, including fonts."""
import json
from pathlib import Path
import subprocess

metadata = json.loads(subprocess.check_output([
    'cargo', 'metadata', '--locked', '--features', 'gui', '--format-version', '1',
    '--filter-platform', 'x86_64-unknown-linux-gnu'], text=True))
print('THIRD-PARTY DEPENDENCIES\n')
print('Versions and SPDX expressions below are taken from the locked Cargo metadata.')
print('License and notice files are reproduced from the dependency source archives.\n')
for package in sorted(metadata['packages'], key=lambda p: (p['name'], p['version'])):
    if not (package.get('source') or '').startswith('registry+'):
        continue
    root = Path(package['manifest_path']).parent
    print(f"\n{'=' * 72}\n{package['name']} {package['version']}\nLicense: {package.get('license') or 'see notices'}")
    if package.get('repository'):
        print(package['repository'])
    files = {p for p in root.rglob('*') if p.is_file() and
             (any(word in p.name.lower() for word in ('license', 'licence', 'copying', 'copyright', 'notice')) or
              (p.parent.name == 'fonts' and p.suffix == '.txt')) and p.stat().st_size < 300000}
    if package.get('license_file'):
        path = Path(package['license_file'])
        files.add(path if path.is_absolute() else root / path)
    for path in sorted(files):
        if path.is_file():
            label = path.relative_to(root) if path.is_relative_to(root) else path.name
            print(f'\n--- {label} ---\n')
            print(path.read_text(errors='replace'))
