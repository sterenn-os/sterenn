"""A program run in a terminal of its own (a pty), for the tests of what it
prints there"""
import fcntl
import os
import pty
import re
import struct
import sys
import termios

ESCAPES = re.compile(r"\x1b\]8;;[^\x1b]*\x1b\\|\x1b\[[0-9;]*m")
# After what the program printed
END = b"\0"


def run(command, variables, width=80):
    """What a program prints in a terminal of that width, and its status"""
    child, terminal = pty.fork()
    if child == 0:
        # Waits for the width
        sys.stdin.readline()
        status = os.spawnve(os.P_WAIT, command[0], command, {
            "PATH": os.environ["PATH"], "TERM": "xterm-256color", "LC_ALL": "C.UTF-8", **variables})
        # The terminal stays until all is read: what is left when it closes
        # can be lost
        os.write(1, END)
        sys.stdin.readline()
        os._exit(status)
    settings = termios.tcgetattr(terminal)
    settings[3] &= ~termios.ECHO
    termios.tcsetattr(terminal, termios.TCSANOW, settings)
    fcntl.ioctl(terminal, termios.TIOCSWINSZ, struct.pack("HHHH", 24, width, 0, 0))
    os.write(terminal, b"\n")
    said = b""
    while not said.endswith(END):
        try:
            part = os.read(terminal, 65536)
        except OSError:
            break
        if not part:
            break
        said += part
    os.write(terminal, b"\n")
    status = os.waitstatus_to_exitcode(os.waitpid(child, 0)[1])
    os.close(terminal)
    return said.removesuffix(END).decode().replace("\r\n", "\n"), status
