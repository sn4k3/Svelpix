# ADR 0007: Separate output folder and verified no-clobber writes

Status: Accepted (Gate A); partly superseded. The writer rules below still
apply to every write. Copies now default to the source's own folder (with a
suffix for the Queue, see [FILE_SAFETY](../FILE_SAFETY.md)), and in-place
replacement exists as an opt-in ([ADR 0012](0012-in-place-replacement.md)).

## Context

Losing or corrupting an original photo is the worst failure this product can
have. In-place replacement needs a journal, backups and crash-recovery tests
(Gate B) before it can be offered.

## Decision

Gate A writes only to a separate output folder, through one function
(`svelpix_runtime::writer::write_output`):

1. The relative layout of the input is mirrored under the output root. The
   relative path is validated: no absolute paths, `..`, or prefix components.
2. Bytes go to a temporary file (`.svelpix-tmp-*`) in the destination folder and
   are flushed with `sync_all`.
3. The temporary file is read back and compared (BLAKE3) with the intended
   bytes.
4. Just before commit, the source is checked to be unchanged: length,
   modification time and BLAKE3 hash, compared with what was read
   (`SOURCE_CHANGED` otherwise).
5. The commit is a no-clobber persist. An existing file is never replaced; the
   output is renamed `name (1).jpg`, `name (2).jpg` and so on, or the file
   fails with `OUTPUT_COLLISION` if the caller asked for that. A name that
   already holds exactly the same bytes (a regular file, not a link) is
   reused instead: the temporary file is discarded and the result is skipped
   with `IDENTICAL_OUTPUT_EXISTS`, so a repeated run makes no duplicates.
6. The canonical destination must stay inside the canonical output root.

Discovery never follows symbolic links or junctions. The output folder is
excluded when it lies inside an input folder.

## Consequences

- Originals are never opened for writing by Svelpix.
- A crash leaves at most a `.svelpix-tmp-*` file in the output folder, never a
  partial file under the final name.
- In-place replacement stays unavailable until it is built and tested.
