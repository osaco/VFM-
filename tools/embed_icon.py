import argparse
import struct
from pathlib import Path


def align(value: int, alignment: int) -> int:
    return (value + alignment - 1) // alignment * alignment


def embed_icon(executable: Path, icon: Path, output: Path) -> None:
    image = bytearray(executable.read_bytes())
    icon_data = icon.read_bytes()
    if len(icon_data) < 22 or struct.unpack_from("<HHH", icon_data)[0] != 0:
        raise ValueError("not an ICO file")
    if struct.unpack_from("<H", icon_data, 4)[0] != 1:
        raise ValueError("expected exactly one icon image")

    width, height, colors, reserved, planes, bits, size, offset = struct.unpack_from(
        "<BBBBHHII", icon_data, 6
    )
    width = width or 256
    height = height or 256
    icon_image = icon_data[offset : offset + size]
    if len(icon_image) != size or not icon_image.startswith(b"\x89PNG\r\n\x1a\n"):
        raise ValueError("expected a complete PNG-compressed icon image")

    pe_offset = struct.unpack_from("<I", image, 0x3C)[0]
    if image[pe_offset : pe_offset + 4] != b"PE\0\0":
        raise ValueError("not a PE executable")
    optional_offset = pe_offset + 24
    if struct.unpack_from("<H", image, optional_offset)[0] != 0x20B:
        raise ValueError("expected a 64-bit PE executable")
    sections_offset = optional_offset + struct.unpack_from("<H", image, pe_offset + 20)[0]
    section_count = struct.unpack_from("<H", image, pe_offset + 6)[0]
    section_alignment = struct.unpack_from("<I", image, optional_offset + 32)[0]
    file_alignment = struct.unpack_from("<I", image, optional_offset + 36)[0]
    if struct.unpack_from("<II", image, optional_offset + 128) != (0, 0):
        raise ValueError("executable already has a resource directory")
    if struct.unpack_from("<II", image, optional_offset + 144) != (0, 0):
        raise ValueError("refusing to modify a signed executable")
    if section_count >= 96:
        raise ValueError("not enough PE header space for another section")

    sections = []
    for index in range(section_count):
        entry = sections_offset + index * 40
        virtual_size, rva, raw_size = (
            struct.unpack_from("<I", image, entry + field)[0] for field in (8, 12, 16)
        )
        sections.append((virtual_size, rva, raw_size))
    resource_rva = align(
        max(rva + max(virtual_size, raw_size) for virtual_size, rva, raw_size in sections),
        section_alignment,
    )
    resource_raw = align(len(image), file_alignment)
    icon_group = bytearray(struct.pack("<HHH", 0, 1, 1))
    icon_group.extend(
        struct.pack(
            "<BBBBHHIH",
            width if width < 256 else 0,
            height if height < 256 else 0,
            colors,
            reserved,
            planes or 1,
            bits or 32,
            size,
            1,
        )
    )
    payloads = (bytearray(icon_image), icon_group)
    directory_size = 32 + 2 * 128
    directory = bytearray(directory_size)

    def write_directory_header(offset: int, entry_count: int) -> None:
        struct.pack_into("<IIHHHH", directory, offset, 0, 0, 0, 0, 0, entry_count)

    def write_entry(offset: int, name: int, target: int) -> None:
        struct.pack_into("<II", directory, offset, name, target)

    write_directory_header(0, 2)
    write_entry(16, 3, 0x80000020)
    write_entry(24, 14, 0x800000A0)
    data_offset = directory_size
    for index, payload in enumerate(payloads):
        type_offset = 32 + index * 128
        name_offset = type_offset + 32
        data_entry_offset = name_offset + 24
        preceding = sum(align(len(item), 4) for item in payloads[:index])
        write_directory_header(type_offset, 1)
        write_entry(type_offset + 16, 1, 0x80000020 + index * 128 + 32)
        write_directory_header(name_offset, 1)
        write_entry(name_offset + 16, 0, data_entry_offset)
        struct.pack_into(
            "<IIII",
            directory,
            data_entry_offset,
            resource_rva + data_offset + preceding,
            len(payload),
            0,
            0,
        )

    resource = bytearray(directory)
    for payload in payloads:
        resource.extend(payload)
        resource.extend(b"\0" * (align(len(payload), 4) - len(payload)))
    resource_size = align(len(resource), section_alignment)
    resource.extend(b"\0" * (resource_size - len(resource)))
    image.extend(b"\0" * (resource_raw - len(image)))
    image.extend(resource)

    new_section = sections_offset + section_count * 40
    struct.pack_into("<H", image, pe_offset + 6, section_count + 1)
    image[new_section : new_section + 8] = b".rsrc\0\0\0"
    struct.pack_into(
        "<IIII", image, new_section + 8, resource_size, resource_rva, resource_size, resource_raw
    )
    struct.pack_into("<I", image, new_section + 36, 0x40000040)
    struct.pack_into("<I", image, optional_offset + 56, resource_rva + resource_size)
    struct.pack_into(
        "<II",
        image,
        optional_offset + 128,
        resource_rva,
        align(len(directory) + sum(align(len(item), 4) for item in payloads), 4),
    )
    output.write_bytes(image)


def main() -> None:
    parser = argparse.ArgumentParser(description="Embed a PNG-compressed ICO in a PE executable.")
    parser.add_argument("executable", type=Path)
    parser.add_argument("icon", type=Path)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    embed_icon(args.executable, args.icon, args.output)


if __name__ == "__main__":
    main()
