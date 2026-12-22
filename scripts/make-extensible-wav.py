"""Write a WAVE_FORMAT_EXTENSIBLE-style header (fmt chunk size 40) around PCM from a source WAV."""
import struct
import sys
from pathlib import Path

def main() -> None:
    src = Path(sys.argv[1])
    dst = Path(sys.argv[2])
    data = src.read_bytes()
    i = data.find(b"fmt ")
    if i < 0:
        raise SystemExit("no fmt chunk")
    pos = 12
    pcm = None
    while pos + 8 <= len(data):
        cid = data[pos : pos + 4]
        size = struct.unpack_from("<I", data, pos + 4)[0]
        if cid == b"data":
            pcm = data[pos + 8 : pos + 8 + size]
            break
        pos += 8 + size + (size % 2)
    if not pcm:
        raise SystemExit("no data chunk")
    fmt_ext = bytearray(40)
    struct.pack_into("<H", fmt_ext, 0, 0xFFFE)  # extensible
    struct.pack_into("<H", fmt_ext, 2, 1)  # channels
    struct.pack_into("<I", fmt_ext, 4, 24000)  # sample rate like mic plugin
    struct.pack_into("<I", fmt_ext, 8, 48000)  # byte rate
    struct.pack_into("<H", fmt_ext, 12, 2)  # block align
    struct.pack_into("<H", fmt_ext, 14, 16)  # bits
    struct.pack_into("<H", fmt_ext, 16, 22)  # cbSize
    out = bytearray()
    out += b"RIFF"
    body = b"WAVEfmt " + struct.pack("<I", 40) + fmt_ext + b"data" + struct.pack("<I", len(pcm)) + pcm
    out += struct.pack("<I", len(body))
    out += body
    dst.write_bytes(out)
    print("wrote", dst, "fmt", 40, "pcm", len(pcm))

if __name__ == "__main__":
    main()