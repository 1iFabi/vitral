#!/bin/sh
# build.sh <out folder>: compiles the mod as Windhawk does, and the preview
cd "$(dirname "$0")"; W="C:/Program Files/Windhawk"; O="$1"
F="-std=c++23 -O2 -DUNICODE -D_UNICODE -DWINVER=0x0A00 -D_WIN32_WINNT=0x0A00 -D_WIN32_IE=0x0A00 -DNTDDI_VERSION=0x0A000008 -D__USE_MINGW_ANSI_STDIO=0 -target x86_64-w64-mingw32"
L="-lole32 -loleaut32 -lruntimeobject -lshcore -lwinhttp"
"$W/Compiler/bin/clang++.exe" $F -shared -DWH_MOD '-DWH_MOD_ID=L"local@vitral-lock"' '-DWH_MOD_VERSION=L"0.8"' "$W/Engine/1.7.3/64/windhawk.lib" -x c++ vitral-lock.wh.cpp -include windhawk_api.h -Wl,--export-all-symbols -o "$O/vitral-lock.dll" $L & a=$!
"$W/Compiler/bin/clang++.exe" $F -municode preview.cpp -o "$O/preview.exe" $L -lgdi32 -luser32 & b=$!
wait $a; x=$?; wait $b && [ $x = 0 ]
