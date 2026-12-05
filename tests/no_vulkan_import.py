"""Check that the Windows release can start without the Vulkan runtime."""

import struct
from pathlib import Path


RELEASE = Path(__file__).resolve().parents[1] / "src-tauri/target/release/prompt-saver.exe"
IMPORT_DESCRIPTOR = struct.Struct("<5I")


def imported_dlls(image):
    if image[:2] != b"MZ":
        raise ValueError("missing DOS header")
    (pe,) = struct.unpack_from("<I", image, 0x3C)
    if image[pe:pe + 4] != b"PE\0\0":
        raise ValueError("missing PE signature")
    (section_count,) = struct.unpack_from("<H", image, pe + 6)
    (optional_size,) = struct.unpack_from("<H", image, pe + 20)
    optional = pe + 24
    (magic,) = struct.unpack_from("<H", image, optional)
    count_offset = {0x10B: 92, 0x20B: 108}.get(magic)
    if count_offset is None or optional_size < count_offset + 4 or optional + optional_size > len(image):
        raise ValueError("invalid optional header")
    (directory_count,) = struct.unpack_from("<I", image, optional + count_offset)
    if directory_count < 2:
        return []
    import_offset = count_offset + 4 + 8
    if optional_size < import_offset + 8:
        raise ValueError("missing import directory entry")
    import_rva, import_size = struct.unpack_from("<II", image, optional + import_offset)
    if import_rva == import_size == 0:
        return []
    if import_rva == 0 or import_size < IMPORT_DESCRIPTOR.size:
        raise ValueError("invalid import directory entry")

    (header_size,) = struct.unpack_from("<I", image, optional + 60)
    section_start = optional + optional_size
    if section_start + section_count * 40 > len(image):
        raise ValueError("truncated section table")
    sections = [
        struct.unpack_from("<4I", image, section_start + i * 40 + 8)
        for i in range(section_count)
    ]

    def file_range(rva):
        if rva < header_size:
            if header_size <= len(image):
                return rva, header_size
        else:
            for virtual_size, address, raw_size, raw_start in sections:
                delta = rva - address
                if 0 <= delta < max(virtual_size, raw_size):
                    if delta < raw_size and raw_start + raw_size <= len(image):
                        return raw_start + delta, raw_start + raw_size
                    break
        raise ValueError(f"unmapped file data for RVA 0x{rva:x}")

    table, end = file_range(import_rva)
    if table + import_size > end:
        raise ValueError("truncated import directory")
    names = []
    for offset in range(table, table + import_size - IMPORT_DESCRIPTOR.size + 1, IMPORT_DESCRIPTOR.size):
        entry = IMPORT_DESCRIPTOR.unpack_from(image, offset)
        if not any(entry):
            return names
        name_rva = entry[3]
        if not name_rva:
            raise ValueError("missing import name address")
        name, end = file_range(name_rva)
        terminator = image.find(b"\0", name, end)
        if terminator <= name:
            raise ValueError("invalid import name")
        names.append(image[name:terminator].lower())
    raise ValueError("unterminated import directory")


def check(executable):
    try:
        image = executable.read_bytes()
    except FileNotFoundError:
        print(f"SKIP: release executable is missing ({executable.name})")
        return 0
    except OSError as error:
        print(f"FAIL: cannot read release executable ({error})")
        return 1
    try:
        imports = imported_dlls(image)
    except (ValueError, struct.error) as error:
        print(f"FAIL: cannot read PE imports ({error})")
        return 1
    if b"vulkan-1.dll" in imports:
        print("FAIL: the release executable imports vulkan-1.dll")
        return 1
    print("PASS: the release executable has no vulkan-1.dll import")
    return 0


if __name__ == "__main__":
    raise SystemExit(check(RELEASE))
