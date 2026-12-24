"""Build or inventory a local OpenConverter Tauri Windows x64 Release. Python 3.11+."""
import argparse
import ctypes
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import stat
import struct
import sys
import tempfile
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

ROOT = Path(__file__).resolve().parents[1]
RELEASE = ROOT / 'src-tauri/target/x86_64-pc-windows-gnullvm/release'
APP = 'openconverter.exe'
FILES = (APP, 'WebView2Loader.dll', 'ffmpeg.exe', 'ffprobe.exe', 'yt-dlp.exe', 'yt-dlp.exe.sha256', 'yt-dlp.version.json', 'yt-dlp.NOTICE.txt')
PE_FILES = {APP, 'WebView2Loader.dll', 'ffmpeg.exe', 'ffprobe.exe', 'yt-dlp.exe'}


def local(path):
    """Reject network drives and redirected release paths before reading payloads."""
    path = Path(os.path.abspath(path))
    if not re.fullmatch(r'[A-Za-z]:', path.drive) or ctypes.windll.kernel32.GetDriveTypeW(path.anchor) not in (2, 3):
        raise ValueError(f'Expected a local drive: {path}')
    for part in (*reversed(path.parents), path):
        if part.lstat().st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT:
            raise ValueError(f'Reparse point not permitted: {part}')
    return path


def file_version(path):
    # Read VS_FIXEDFILEINFO as data, never start the app or load it as a DLL.
    api = ctypes.windll.version
    name = str(path)
    size = api.GetFileVersionInfoSizeW(name, None)
    data = ctypes.create_string_buffer(size)
    words = ctypes.POINTER(ctypes.c_uint32)()
    length = ctypes.c_uint()
    if not (size and api.GetFileVersionInfoW(name, 0, size, data)
            and api.VerQueryValueW(data, '\\', ctypes.byref(words), ctypes.byref(length))
            and length.value >= 52 and words[0] == 0xFEEF04BD):
        raise ValueError(f'Missing PE version: {path}')
    return words[2] >> 16, words[2] & 65535, words[3] >> 16, words[3] & 65535


def sha(stream):
    return hashlib.file_digest(stream, 'sha256').hexdigest()


def inventory(release, version):
    rows = []
    for name in FILES:
        path = local(release / name)
        if not path.is_file():
            raise ValueError(f'Not a regular file: {path}')
        with path.open('rb') as src:
            if name in PE_FILES:
                dos = src.read(64)
                if len(dos) != 64 or dos[:2] != b'MZ':
                    raise ValueError(f'Invalid DOS header: {path}')
                src.seek(struct.unpack_from('<I', dos, 60)[0])
                pe = src.read(26)
                if pe[:6] != b'PE\0\0\x64\x86' or pe[24:] != b'\x0b\x02':
                    raise ValueError(f'Not an AMD64 PE32+ file: {path}')
                if name == APP and file_version(path) != (*map(int, version.split('.')), 0):
                    raise ValueError(f'Application version does not match {version}')
            src.seek(0)
            rows.append(dict(FullName=str(path), Length=os.fstat(src.fileno()).st_size, SHA256=sha(src)))
    return dict(version=version, outputs=rows)


def check_manifest(actual, expected):
    if expected['version'] != actual['version']:
        raise ValueError('Manifest version mismatch')
    for row in actual['outputs']:
        path = Path(row['FullName'])
        matches = [item for item in expected['outputs'] if Path(item['FullName']).name.lower() == path.name.lower()]
        if len(matches) != 1:
            raise ValueError(f'Expected exactly one entry for {path.name}')
        item = matches[0]
        if (Path(item['FullName']) != path or item['Length'] != row['Length']
                or str(item['SHA256']).lower() != row['SHA256']):
            raise ValueError(f'Manifest path, size or SHA-256 mismatch: {path.name}')


def write_zip(temp, actual):
    with ZipFile(temp, 'w') as archive:
        for name, row in zip(FILES, actual['outputs'], strict=True):
            entry = ZipInfo(name, date_time=(1980, 1, 1, 0, 0, 0))
            entry.create_system = 0
            entry.external_attr = 0x20
            entry.compress_type = ZIP_DEFLATED
            with open(row['FullName'], 'rb') as src, archive.open(entry, 'w') as dst:
                shutil.copyfileobj(src, dst, 1024 * 1024)
    with ZipFile(temp) as archive:
        if archive.namelist() != list(FILES):
            raise ValueError('Unexpected archive entries')
        for entry, row in zip(archive.infolist(), actual['outputs'], strict=True):
            with archive.open(entry) as src:
                if entry.file_size != row['Length'] or sha(src) != row['SHA256']:
                    raise ValueError(f'Archived content mismatch: {entry.filename}')


def publish(target, writer):
    # On Windows rename in the same directory is atomic and never replaces a file.
    if os.name != 'nt':
        raise OSError('Windows required for no-replace rename')
    parent = local(target.parent)
    target = parent / target.name
    if os.path.lexists(target):
        raise FileExistsError(target)
    with tempfile.NamedTemporaryFile(dir=parent, suffix='.tmp', delete=False) as handle:
        temp = Path(handle.name)
    try:
        writer(temp)
        with temp.open('rb') as src:
            result = dict(path=str(target.absolute()), bytes=temp.stat().st_size, sha256=sha(src))
        temp.rename(target)
        return result
    finally:
        temp.unlink(missing_ok=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--version', required=True, help='Expected numeric version, e.g. 0.4.1')
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument('--write-manifest', type=Path, help='Inventory five PE payloads and three yt-dlp sidecars; no ZIP')
    group.add_argument('--manifest', type=Path, help='Verify this previously recorded build inventory')
    parser.add_argument('--output-dir', type=Path, help='Existing local ZIP destination')
    args = parser.parse_args()
    if os.name != 'nt' or sys.version_info < (3, 11):
        parser.error('Windows and Python 3.11+ required')
    if bool(args.manifest) != bool(args.output_dir):
        parser.error('--manifest and --output-dir must be specified together')
    version = args.version
    if not re.fullmatch(r'[0-9]+\.[0-9]+\.[0-9]+', version):
        parser.error('Expected a numeric major.minor.patch version')
    for config in ('package.json', 'src-tauri/tauri.conf.json'):
        if json.loads(local(ROOT / config).read_text(encoding='utf-8-sig'))['version'] != version:
            raise ValueError(f'{config} version does not match {version}')
    if args.write_manifest and args.write_manifest.suffix.lower() != '.json':
        parser.error('Use a .json filename for --write-manifest')
    actual = inventory(RELEASE, version)
    if args.write_manifest:
        return publish(args.write_manifest, lambda p: p.write_text(json.dumps(actual, indent=2), encoding='utf-8'))
    expected = json.loads(local(args.manifest).read_text(encoding='utf-8-sig'))
    check_manifest(actual, expected)
    output = local(args.output_dir) / f'openconverter-v{version}-qa-tauri-windows-x64-portable.zip'
    return publish(output, lambda p: write_zip(p, actual))


if __name__ == '__main__':
    try:
        print(json.dumps(main()))
    except (ValueError, KeyError, TypeError, OSError) as error:
        sys.exit(f'Packaging failed: {error}')
