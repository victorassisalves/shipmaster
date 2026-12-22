# Item 107: Two edits of the queue file never overwrite each other

Lane: behavior

Status: ended as an item on 2026-12-21 (ADR-013, open question h). Its lock went into item 152, with the write of the queue file and before item 106, the first command that writes the file, so no release has the write without the lock. Its `--rev` and `stale_card` go to item 113. Nothing is left to build here.
