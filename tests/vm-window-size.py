#!/usr/bin/env python3
"""Resizes the "window" of the test virtual machine, as a person resizes the
GNOME Boxes or virt-manager window: asks QEMU, through its VNC server, for a
new display size (RFB SetDesktopSize). QEMU passes the size to the virtual
graphics card (virtio-gpu), which offers it to the guest as its preferred
mode and signals a display change, exactly as it does with the window size
that SPICE clients send through spice-vdagent.

Prints QEMU's answer. Exit status 0 when QEMU forwarded the size to the
graphics card, 1 otherwise.

Usage: tests/vm-window-size.py <QEMU VNC unix socket> <width> <height>
"""
import socket
import struct
import sys

EXTENDED_DESKTOP_SIZE = -308
SET_DESKTOP_SIZE = 251
# Status codes of the ExtendedDesktopSize answer
STATUS = {
    0: "done",
    1: "resize prohibited",
    2: "out of resources",
    3: "invalid screen layout (the graphics card cannot change size)",
    4: "forwarded to the graphics card",
}


def read(sock, size):
    data = b""
    while len(data) < size:
        chunk = sock.recv(size - len(data))
        if not chunk:
            raise ConnectionError("QEMU closed the VNC connection")
        data += chunk
    return data


def main():
    path, width, height = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
    sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    sock.settimeout(10)
    sock.connect(path)

    # Handshake: protocol 3.8, no authentication, shared session
    read(sock, 12)
    sock.sendall(b"RFB 003.008\n")
    count = read(sock, 1)[0]
    if 1 not in read(sock, count):
        sys.exit("QEMU's VNC server asks for a password")
    sock.sendall(b"\x01")
    if struct.unpack(">I", read(sock, 4))[0] != 0:
        sys.exit("QEMU refused the VNC connection")
    sock.sendall(b"\x01")
    _, _, _, name_length = struct.unpack(">HH16sI", read(sock, 24))
    read(sock, name_length)

    # The client handles desktop size changes, then asks for one
    sock.sendall(struct.pack(">BxHi", 2, 1, EXTENDED_DESKTOP_SIZE))
    sock.sendall(struct.pack(">BxHHBx", SET_DESKTOP_SIZE, width, height, 1)
                 + struct.pack(">IHHHHI", 0, 0, 0, width, height, 0))

    # QEMU answers with an ExtendedDesktopSize update whose x is 1 (answer to
    # this client's request) and y the status
    while True:
        kind = read(sock, 1)[0]
        if kind == 0:  # FramebufferUpdate
            rectangles = struct.unpack(">xH", read(sock, 3))[0]
            for _ in range(rectangles):
                x, y, _, _, encoding = struct.unpack(">HHHHi", read(sock, 12))
                if encoding != EXTENDED_DESKTOP_SIZE:
                    sys.exit(f"Unexpected VNC update (encoding {encoding})")
                screens = read(sock, 4)[0]
                read(sock, 16 * screens)
                if x == 1:
                    print(f"{width}x{height}: {STATUS.get(y, f'status {y}')}")
                    sys.exit(0 if y in (0, 4) else 1)
        elif kind == 2:  # Bell
            continue
        elif kind == 3:  # ServerCutText
            length = struct.unpack(">3xI", read(sock, 7))[0]
            read(sock, length)
        else:
            sys.exit(f"Unexpected VNC message {kind}")


if __name__ == "__main__":
    main()
