#!/usr/bin/python3
"""The size of a file each time it grows, with the time: when each write of a
disk was made (the log has no times).

  ticks.py <file> <where>
"""
import os
import sys
import time

seen = -1
with open(sys.argv[2], "w", buffering=1) as out:
    while True:
        size = os.stat(sys.argv[1]).st_size
        if size != seen:
            out.write(f"{time.time():.4f} {size}\n")
            seen = size
        time.sleep(0.001)
