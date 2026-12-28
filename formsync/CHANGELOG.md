# formsync changes

## v0.1.0 · 2026-12-26

- The first version. Clips are lined up by their sound one by one, over their whole length, to a fraction of a sample, against one or several reference clips.
- How fast a clip's clock ran against the reference is measured in parts per million, with a confidence of its own and the playback speed that takes it out.
- Clips with the same group move together. A clip that does not overlap the reference is matched through one that does.
- An unrelated, silent, too short or unreadable clip stays where it is, and every clip carries the reason for what happened to it.
- Long recordings are read 30 seconds at a time. There is progress and cancel.
- `install/formsync.py`, the setup script an app copies.
