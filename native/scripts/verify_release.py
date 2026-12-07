"""核对本地发行包的 PE 结构、系统依赖、压缩完整性和二进制一致性。"""
import hashlib
import json
from pathlib import Path, PurePosixPath
import struct
import sys
import zipfile


def inspect_pe(data):
    """从已构建的 PE64 文件读取导入 DLL 与资源类型，不执行二进制。"""
    header = struct.unpack_from('<I', data, 0x3c)[0]
    assert data[:2] == b'MZ' and data[header:header + 4] == b'PE\0\0'
    machine, sections = struct.unpack_from('<HH', data, header + 4)
    optional_size = struct.unpack_from('<H', data, header + 20)[0]
    optional = header + 24
    assert machine == 0x8664 and struct.unpack_from('<H', data, optional)[0] == 0x20b
    mapping = []
    for index in range(sections):
        position = optional + optional_size + index * 40
        virtual_size, virtual_address, raw_size, raw_address = struct.unpack_from('<IIII', data, position + 8)
        mapping.append((virtual_address, max(virtual_size, raw_size), raw_address))

    def offset(rva):
        """将虚拟地址转换为当前 PE 文件中的字节位置。"""
        for start, length, raw in mapping:
            if start <= rva < start + length:
                return raw + rva - start
        raise ValueError(f'Unmapped RVA: {rva:x}')

    imports_rva = struct.unpack_from('<I', data, optional + 112 + 8)[0]
    imports = []
    position = offset(imports_rva)
    while any(data[position:position + 20]):
        name_rva = struct.unpack_from('<I', data, position + 12)[0]
        name = offset(name_rva)
        imports.append(data[name:data.index(0, name)].decode('ascii'))
        position += 20
    resource_rva = struct.unpack_from('<I', data, optional + 112 + 16)[0]
    resource = offset(resource_rva)
    named, ids = struct.unpack_from('<HH', data, resource + 12)
    types = [struct.unpack_from('<I', data, resource + 16 + i * 8)[0]
             for i in range(named + ids)]
    assert {3, 14, 16}.issubset(types), 'Icon or version resource missing'
    return {'architecture': 'x86_64', 'imported_dlls': imports, 'resource_types': types}


def main():
    """验证指定文件夹和 ZIP 的发行内容，输出机器可读的验收证据。"""
    folder, archive = map(Path, sys.argv[1:3])
    binary = (folder / 'InkstoneReader.exe').read_bytes()
    pe = inspect_pe(binary)
    with zipfile.ZipFile(archive) as bundle:
        assert bundle.testzip() is None, 'ZIP CRC failure'
        for name in bundle.namelist():
            assert not PurePosixPath(name).is_absolute() and '..' not in PurePosixPath(name).parts
            assert not name.endswith('reader-settings.json'), 'User settings must not be shipped'
        executable = f'{folder.name}/InkstoneReader.exe'
        assert bundle.read(executable) == binary, 'Packaged executable differs from verified build'
        for required in ['使用说明.txt', '更新说明.txt', '验收记录.txt', '添加到打开方式.reg', 'InkstoneReader.ico']:
            assert f'{folder.name}/{required}' in bundle.namelist(), required
        entries = len(bundle.namelist())
    result = dict(pe, exe_bytes=len(binary), exe_sha256=hashlib.sha256(binary).hexdigest(),
                  zip_bytes=archive.stat().st_size, zip_entries=entries, zip_crc='PASS',
                  build_matches_package='PASS')
    print(json.dumps(result, ensure_ascii=False, indent=2))


if __name__ == '__main__':
    main()
