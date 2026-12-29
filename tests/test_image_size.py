#!/usr/bin/env python3
"""The system image must fit its flash partition."""
import sys
from pathlib import Path

LIMIT = 0xc00000  # 12 MB, the "System" partition

image = Path("/output/images/rootfs.squashfs")
size = image.stat().st_size if image.exists() else None
ok = size is not None and size <= LIMIT
print(f"{'PASS' if ok else 'FAIL'}: {image.name}: {size} of {LIMIT} bytes")
sys.exit(0 if ok else 1)
