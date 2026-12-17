# Test fixtures

There are **no binary image fixtures** in this repository yet. All test images
are generated at test time from code (see [docs/TESTING.md](../../docs/TESTING.md)).

Rules for adding a real fixture later:

1. You must own the image, or its license must allow redistribution under
   terms compatible with Apache-2.0. Record that here.
2. Strip personal metadata (GPS, names, serial numbers) unless the test needs
   that specific structure. If so, replace the values with synthetic ones.
3. Add a row to the table below: file, source/device, license, SHA-256, and
   the structure it covers.
4. Keep files small; reduce dimensions where the test allows.

| File | Source / device | License | SHA-256 | Covers |
| --- | --- | --- | --- | --- |
| — | — | — | — | — |

Private samples that cannot be shared go in `tests/private/`, which Git
ignores.
