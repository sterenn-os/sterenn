#!/usr/bin/python3
"""A disk as a power cut leaves it: the writes that QEMU noted in order
(blklogwrites, the format of Linux's dm-log-writes), put back up to any one.

  writes.py list <log>                       one line an epoch (what is between
                                             two flushes): its end, writes, bytes
  writes.py marks <log> <byte>               the writes at this byte of the disk or after
  writes.py whole <log>                      whether nothing is missing in it
  writes.py until <log> <bytes>              the entries in the log when it had this size
  writes.py put <log> <disk> <from> <to> [<seed>]
      The writes from..to (numbers of entries) put on the disk, a file or a
      device. With a seed, those after the last flush are kept or lost at
      random, as in a drive's own memory
"""
import os
import random
import struct
import sys

MAGIC = 0x6A736677736872
FLUSH, FUA, DISCARD, MARK, METADATA = 1, 2, 4, 8, 16
SECTOR = 512


class Log:
    def __init__(self, path):
        self.file = open(path, "rb", buffering=0)
        magic, version, count, size = struct.unpack("<QQQI", self.file.read(28))
        if magic != MAGIC or version != 1:
            sys.exit(f"{path}: not a log of writes")
        self.size = size
        self.entries = []
        end = os.fstat(self.file.fileno()).st_size
        at = size
        # (as many as the file holds: the count is written now and then)
        while at + 32 <= end and (not count or len(self.entries) < count or count < 0):
            self.file.seek(at)
            head = self.file.read(32)
            if len(head) < 32:
                break
            sector, sectors, flags, length = struct.unpack("<QQQQ", head)
            if not (sector or sectors or flags) or flags > 31:
                break
            at += size
            self.entries.append((sector * size, sectors * size, flags, at))
            if not flags & DISCARD:
                at += sectors * size

    def epochs(self):
        """The number of entries on the disk for sure after each flush."""
        ends = []
        for number, (_, _, flags, _) in enumerate(self.entries):
            if flags & FLUSH:
                ends.append(number + 1)
        return ends

    def put(self, disk, first, last, seed=None):
        safe = last
        if seed is not None:
            safe = max([end for end in self.epochs() if end <= last] or [0])
        draw = random.Random(seed)
        descriptor = os.open(disk, os.O_RDWR)
        lost = 0
        for number in range(first, last):
            start, length, flags, at = self.entries[number]
            # (a write with FUA is on the disk once it is answered: it is lost
            # only when it is the last one)
            if number >= safe and length and not (flags & FUA and number < last - 1) and draw.random() < 0.5:
                lost += 1
                continue
            if flags & DISCARD:
                zeros = bytes(1 << 20)
                while length:
                    part = min(length, len(zeros))
                    os.pwrite(descriptor, zeros[:part], start)
                    start, length = start + part, length - part
                continue
            self.file.seek(at)
            while length:
                data = self.file.read(min(length, 1 << 22))
                os.pwrite(descriptor, data, start)
                start, length = start + len(data), length - len(data)
        os.fsync(descriptor)
        os.close(descriptor)
        return lost


def main():
    what, log = sys.argv[1], Log(sys.argv[2])
    if what == "list":
        print(f"{len(log.entries)} entries")
        before = 0
        for end in log.epochs():
            writes = [entry for entry in log.entries[before:end] if entry[1]]
            span = ",".join(sorted({str(start >> 30) for start, *_ in writes}))
            print(end, len(writes), sum(entry[1] for entry in writes), f"GiB {span}")
            before = end
    elif what == "marks":
        # (the writes past a place on the disk, where nothing else writes)
        print(*[n + 1 for n, (start, length, *_) in enumerate(log.entries) if length and start >= int(sys.argv[3])])
    elif what == "whole":
        start, length, flags, at = log.entries[-1]
        size, seen = os.path.getsize(sys.argv[2]), at + (0 if flags & DISCARD else length)
        print(f"{len(log.entries)} writes, {seen} bytes of {size}")
        sys.exit(size - seen > 1 << 20)
    elif what == "until":
        # (how many entries were written whole when the log had this size)
        size = int(sys.argv[3])
        print(sum(1 for start, length, flags, at in log.entries if at + (0 if flags & DISCARD else length) <= size))
    elif what == "put":
        seed = int(sys.argv[6]) if len(sys.argv) > 6 else None
        print(log.put(sys.argv[3], int(sys.argv[4]), int(sys.argv[5]), seed), "lost")
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
