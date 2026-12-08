#!/usr/bin/env python3
"""Prepare a new patch revision from Cargo's extracted official release crates."""
import argparse
import json
import hashlib
import tarfile
from pathlib import Path
import shutil
import subprocess
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parent.parent
PACKAGES = ('bevy_render', 'bevy_core_pipeline', 'bevy_solari', 'bevy_gltf')


def prepare(source, version, output):
    if output.exists():
        raise ValueError(f'Refusing to overwrite {output}')
    # Work outside the destination: a failed patch never leaves a usable-looking port.
    with tempfile.TemporaryDirectory(prefix='bevy-repatch-') as temporary:
        stage = Path(temporary)
        provenance = {}
        for package in PACKAGES:
            archive = source.parent.parent / 'cache' / source.name / f'{package}-{version}.crate'
            provenance[package] = hashlib.sha256(archive.read_bytes()).hexdigest()
            with tarfile.open(archive) as crate:
                crate.extractall(stage / 'upstream', filter='data')
            original = stage / 'upstream' / f'{package}-{version}'
            manifest = tomllib.loads((original / 'Cargo.toml').read_text())
            if manifest['package']['version'] != version:
                raise ValueError(f'Wrong upstream version: {original}')
            shutil.copytree(original, stage / package, ignore=shutil.ignore_patterns(
                '.cargo*', 'Cargo.lock', 'Cargo.toml.orig'))
        shutil.rmtree(stage / 'upstream')
        patch = ROOT / 'tools/rendering.patch'
        subprocess.run(['git', 'apply', '--check', str(patch)], cwd=stage, check=True)
        subprocess.run(['git', 'apply', str(patch)], cwd=stage, check=True)
        with (stage / 'bevy_render/Cargo.toml').open('a') as manifest:
            manifest.write('\n[workspace]\n\n[profile.fast]\ninherits = "release"\n'
                           'incremental = true\ndebug = "line-tables-only"\n')
        (stage / 'bevy_render/rustfmt.toml').write_text('style_edition = "2021"\n')
        (stage / 'UPSTREAM.json').write_text(json.dumps(
            {'version': version, 'registry_checksums': provenance}, indent=2) + '\n')
        shutil.copytree(ROOT / 'tools', stage / 'tools')
        shutil.copy2(ROOT / 'README.md', stage / 'README.md')
        shutil.copy2(ROOT / 'justfile', stage / 'justfile')
        shutil.copytree(stage, output)
    print(f'Prepared {output}; review source delta, then run just lock and just check there.')
    print('A clean application is not semantic or GPU acceptance. Do not publish automatically.')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('version')
    parser.add_argument('output', type=Path)
    parser.add_argument('--source', type=Path, required=True,
                        help='Cargo registry source directory containing the official release crates')
    args = parser.parse_args()
    prepare(args.source, args.version, args.output)
