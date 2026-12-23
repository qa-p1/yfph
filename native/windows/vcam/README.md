# The camera on Windows

`yfph_vcam.dll` is "yfph Camera", the camera that other apps can choose. MIT licence.

| File | What it does |
|---|---|
| `source.cpp` | The camera of Windows 11: a media source that Windows' camera service loads. The engine puts it into the list with `MFCreateVirtualCamera`. |
| `dshow.cpp` | The camera of Windows 10: a DirectShow filter that each app loads itself, also 32-bit ones. |
| `frames.cpp` | Reads pictures from the engine over the pipe `\\.\pipe\yfph-cam` and fits them to the size that the app chose. |
| `dll.cpp` | Registers the camera: `regsvr32` picks the right one for the system. |
| `test.cpp` | Loads the library like an app and checks the pictures. |
| `old_headers.h` | What mingw lacks, for the test in Wine. |

A picture on the pipe is four numbers of 32 bits (`YFPH`, width, height, bytes) and then I420 without
gaps. While nobody sends, apps see the dot of yfph on a dark ground.

The camera service of Windows 11 may not read a person's folders, so the setup of yfph copies the
library to `Program Files\yfph Camera`.

`dart run tool/engine.dart build` builds it on Windows, and `test.yml` runs the test. With mingw and Wine
both also work on Linux.
