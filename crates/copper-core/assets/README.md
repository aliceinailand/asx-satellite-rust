# Bundled Public Suffix List

`public_suffix_list.dat` is Mozilla’s Public Suffix List
(https://publicsuffix.org/list/public_suffix_list.dat), MPL-2.0.

Satellite uses it **offline** for Auto-Group by Domain (eTLD+1). It is
`include_str!` into `copper-core` at compile time. **Do not fetch it at
runtime.**

**Update monthly** (or when eTLD rules change):

```bash
bash scripts/update-psl.sh
```

Recorded size at first bundle (2026-12-23): **355,527 bytes**.
