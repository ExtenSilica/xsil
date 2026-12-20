#!/usr/bin/env python3
"""Mailbox image for the skeleton. Magic, byte count, then the payload.

The payload is tests/inputs.bin: eight bytes, two little-endian words.
xs_ref and xs_acc each add one to those words.
"""
import struct
import sys

MAGIC = 0x5853494E
PAYLOAD = bytes([0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88])


def main():
    if len(sys.argv) != 2:
        raise SystemExit("usage: gen_input.py xs_input.bin")
    blob = struct.pack("<II", MAGIC, len(PAYLOAD)) + PAYLOAD
    with open(sys.argv[1], "wb") as handle:
        handle.write(blob)
    print(f"xs_input {len(blob)} bytes n_in {len(PAYLOAD)}")


if __name__ == "__main__":
    main()
