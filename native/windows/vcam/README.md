# yfph Windows 11 Virtual Camera (`yfph_vcam.dll`)

MIT-licensed Windows 11 Media Foundation virtual camera COM source registered under
`HKLM\SOFTWARE\Classes\CLSID\{8E42B91F-6B2C-4E7A-9F14-7D8E12C4A501}` and started by
`yfph-engine` through `MFCreateVirtualCamera`.

- **Pipe:** `\\.\pipe\yfph-cam` (SDDL grants `SYSTEM`, `LOCAL SERVICE`, and `Authenticated Users`).
- **Frame packet:** `[u32 magic 'YFPH'][u32 width][u32 height][u32 format (0=NV12, 1=I420)][u32 bytes][payload]`.
- **When pipe is closed:** serves a dark still frame at 30 fps so host apps never freeze.
- **Build:** `cmake -B build -A x64 && cmake --build build --config Release`
- **Register (Admin):** `regsvr32 /s yfph_vcam.dll`
- **Unregister (Admin):** `regsvr32 /u /s yfph_vcam.dll`
