#!/usr/bin/env python3
"""Package the product for the BootBeWI profile: separate segments, never a merged image.

The loader is the precompiled `boot/bootbewi/bootbewi.bin`, checked against its pinned SHA-256. The application
image comes from espflash, the table from the same pinned generator as the A/B profile, and the application is
checked by the library validator (`scripts/build-bootloader.sh` with VALIDATOR_ONLY=1), whose ESP32-S3 memory
map is the one of BootBeWI at the pinned commit. Nothing here writes to a device.
"""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import tempfile

from package_image import FLASH, ROOT, VALIDATOR, generator, layout as ab_layout

LOADER = ROOT / 'boot/bootbewi/bootbewi.bin'
LOADER_BYTES = 30368
LOADER_SHA256 = 'ae24e17dba1d27ed7dd0ba9189d2e037d8645ec14a6a964b9ede4d6284df3728'
LOADER_COMMIT = '8705ceb28b4886aa45e06b74f5aa7b4b51548cb0'
TABLE_OFFSET = 0x8000
SECTOR = 0x1000


def sectors(offset, size):
    return offset & ~(SECTOR - 1), (offset + size + SECTOR - 1) & ~(SECTOR - 1)


def layout(gen):
    _, ota0, ota1, otadata, config = ab_layout(gen)
    table = gen.PartitionTable.from_csv((ROOT / 'targets/esp32/partitions-bootbewi.csv').read_text())
    table.verify()
    table.verify_size_fits(FLASH)
    by_name = {p.name: p for p in table}
    if sorted(by_name) != ['bootdata', 'config', 'ota_0'] or len(list(table)) != 3:
        raise ValueError(f'unexpected partitions: {sorted(by_name)}')
    app, bootdata, cfg = by_name['ota_0'], by_name['bootdata'], by_name['config']
    same = lambda a, b: (a.type, a.subtype, a.offset, a.size) == (b.type, b.subtype, b.offset, b.size)
    if not same(app, ota0):
        raise ValueError('the APP must keep the geometry of the historical ota_0')
    if not same(cfg, config):
        raise ValueError('config must be identical to the A/B profile')
    if [p.name for p in table if p.type == gen.APP_TYPE] != ['ota_0']:
        raise ValueError('exactly one APP')
    if bootdata.type != gen.DATA_TYPE or bootdata.size < SECTOR or bootdata.offset % SECTOR:
        raise ValueError('bootdata must be a DATA partition of at least one aligned sector')
    if bootdata.offset < TABLE_OFFSET + SECTOR:
        raise ValueError('bootdata overlaps the loader or the table')
    for keep in (otadata, ota1, config):
        if bootdata.offset < keep.offset + keep.size and keep.offset < bootdata.offset + bootdata.size:
            raise ValueError(f'bootdata overlaps {keep.name}')
    return table, app, bootdata, cfg, (otadata, ota1, cfg)


def package(elf, out):
    gen = generator()
    table, app, bootdata, config, kept = layout(gen)
    loader = LOADER.read_bytes()
    if len(loader) != LOADER_BYTES or hashlib.sha256(loader).hexdigest() != LOADER_SHA256:
        raise ValueError('boot/bootbewi/bootbewi.bin is not the pinned loader')
    if not VALIDATOR.exists():
        raise FileNotFoundError(f'{VALIDATOR}: run VALIDATOR_ONLY=1 scripts/build-bootloader.sh first')
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='streambewi-bootbewi-') as temp:
        image_path = Path(temp) / 'app.bin'
        subprocess.run(['espflash', 'save-image', '--chip', 'esp32s3', '--flash-size', '4mb',
                        '--flash-mode', 'dio', '--flash-freq', '40mhz', str(elf), str(image_path)], check=True)
        image = image_path.read_bytes()
        usable = app.size - SECTOR  # the last sector of the APP is kept for a boot proof
        if image[:1] != b'\xe9' or image[2] != 0x02:
            raise ValueError('the application is not a DIO ESP image')
        if len(image) > usable:
            raise ValueError(f'application ({len(image)} bytes) does not fit {usable}')
        subprocess.run([str(VALIDATOR), str(image_path), f'{app.offset:x}', f'{usable:x}'], check=True)
    segments = [
        ('bootbewi.bin', 0x0, loader),
        ('partitions.bin', TABLE_OFFSET, table.to_binary()),
        ('bootdata-blank.bin', bootdata.offset, b'\xff' * bootdata.size),
        ('streambewi-esp32s3-app.bin', app.offset, image),
    ]
    written = [sectors(offset, len(data)) for _, offset, data in segments]
    for index, (start, end) in enumerate(written):
        if any(start < e and s < end for s, e in written[index + 1:]):
            raise ValueError('two segments share an erase sector')
        for keep in kept:
            if start < keep.offset + keep.size and keep.offset < end:
                raise ValueError(f'a segment would write {keep.name}')
    entries = []
    for (name, offset, data), (start, end) in zip(segments, written):
        (out / name).write_bytes(data)
        entries.append({'file': name, 'offset': hex(offset), 'bytes': len(data),
                        'sha256': hashlib.sha256(data).hexdigest(), 'erased': [hex(start), hex(end)]})
    shutil.copyfile(elf, out / 'streambewi-esp32s3.elf')
    commit = subprocess.check_output(['git', '-C', str(ROOT), 'rev-parse', 'HEAD'], text=True).strip()
    dirty = bool(subprocess.check_output(['git', '-C', str(ROOT), 'status', '--porcelain', '--untracked-files=no',
                                          '--', '.', ':(exclude)dist'], text=True).strip())
    manifest = {
        'profile': 'bootbewi', 'chip': 'esp32s3', 'flash_mode': 'dio', 'flash_size': '4MB', 'verified_boot': False,
        'streambewi_commit': commit, 'streambewi_dirty': dirty, 'bootbewi_commit': LOADER_COMMIT,
        'app_partition': {'name': 'ota_0', 'offset': hex(app.offset), 'size': app.size, 'usable': app.size - SECTOR},
        'bootdata': {'offset': hex(bootdata.offset), 'size': bootdata.size, 'expected': 'all 0xFF'},
        'never_written': {p.name: [hex(p.offset), hex(p.offset + p.size)] for p in kept},
        'segments': entries,
        'elf': {'file': 'streambewi-esp32s3.elf', 'bytes': (out / 'streambewi-esp32s3.elf').stat().st_size,
                'sha256': hashlib.sha256((out / 'streambewi-esp32s3.elf').read_bytes()).hexdigest()},
    }
    (out / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
    print(json.dumps(manifest, indent=2))


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('elf', type=Path, nargs='?')
    parser.add_argument('out', type=Path, nargs='?')
    parser.add_argument('--check-layout', action='store_true', help='only check the table (no build, no device)')
    args = parser.parse_args()
    if args.check_layout:
        _, app, bootdata, config, _ = layout(generator())
        print(f'BootBeWI layout OK: bootdata {bootdata.offset:#x}+{bootdata.size:#x}, ota_0 {app.offset:#x}+'
              f'{app.size:#x}, config {config.offset:#x}+{config.size:#x}')
    else:
        if not (args.elf and args.out):
            parser.error('elf and out are required')
        package(args.elf.resolve(), args.out.resolve())
