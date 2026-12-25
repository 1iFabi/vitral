// Draws the lock screen of vitral-lock.wh.cpp in a window out of sight and saves what it shows, since the real one cannot be captured.
// preview.exe <folder of make.py> <out folder> <cover.jpg> <cover.jpg>
#define VITRAL_PREVIEW
#include <cstdio>
#define Wh_Log(...) (void)0
#include "vitral-lock.wh.cpp"
#include <windows.ui.xaml.hosting.desktopwindowxamlsource.h>
#include <winrt/Windows.UI.Xaml.Automation.Peers.h>
#include <winrt/Windows.UI.Xaml.Automation.Provider.h>
#include <thread>

std::wstring g_out;
HWND g_win;
void Pump(int ms) {
    for (ULONGLONG end = GetTickCount64() + ms, next = 0; GetTickCount64() < end; Sleep(1)) {
        MSG m; while (PeekMessageW(&m, nullptr, 0, 0, PM_REMOVE)) { TranslateMessage(&m); DispatchMessageW(&m); }
        if (GetTickCount64() >= next) { next = GetTickCount64() + 250; if (ui.all && !Try(L"frame", Refresh)) puts("frame failed"); }
    }
}
void Shot(const wchar_t* name) {
    RECT r; GetClientRect(g_win, &r);
    HDC s = GetDC(nullptr), d = CreateCompatibleDC(s);
    BITMAPINFO i{{sizeof(BITMAPINFOHEADER), r.right, -r.bottom, 1, 32}};
    void* bits; HBITMAP b = CreateDIBSection(d, &i, 0, &bits, nullptr, 0); SelectObject(d, b);
    PrintWindow(g_win, d, 2 /* PW_RENDERFULLCONTENT */);
    BITMAPFILEHEADER h{0x4D42, DWORD(54 + r.right * r.bottom * 4), 0, 0, 54};
    FILE* f = _wfopen((g_out + name + L".bmp").c_str(), L"wb");
    fwrite(&h, 14, 1, f); fwrite(&i.bmiHeader, 40, 1, f); fwrite(bits, 4, r.right * r.bottom, f); fclose(f);
    DeleteDC(d); DeleteObject(b); ReleaseDC(nullptr, s);
}
void Play(const wchar_t* title, const wchar_t* artist, const wchar_t* cover, bool playing, double at) {
    Song s; s.title = title; s.artist = artist; s.playing = playing; s.at = at; s.length = 200; s.when = GetTickCount64(); s.turn = g_song.turn + 1;
    if (cover) std::thread([&] { init_apartment(); FILE* f = _wfopen(cover, L"rb"); std::vector<uint8_t> b(16 << 20); b.resize(fread(b.data(), 1, b.size(), f)); fclose(f); s.Cover(b, g_wallSeed); }).join();
    std::lock_guard lock(g_songLock); g_song = s;
}
int wmain(int n, wchar_t** a) {
    g_dir = std::wstring(a[1]) + L"\\"; g_out = std::wstring(a[2]) + L"\\"; g_fonts = L"ms-appx:///data/vitral-"; // copied beside preview.exe: XAML takes no other path
    std::thread([] { init_apartment(); Try(L"wallpaper colour", [] { g_wallSeed = SeedOf(OpenFile(g_dir + L"vitral-wall.jpg"), true); }); }).join();
    init_apartment(apartment_type::single_threaded);
    try {
        auto xaml = Hosting::WindowsXamlManager::InitializeForCurrentThread();
        WNDCLASSW c{}; c.lpfnWndProc = DefWindowProcW; c.lpszClassName = L"VitralLockPreview"; RegisterClassW(&c);
        g_win = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, c.lpszClassName, L"", WS_POPUP, -9000, 0, 2560, 1440, nullptr, nullptr, nullptr, nullptr);
        Hosting::DesktopWindowXamlSource source;
        auto native = source.as<IDesktopWindowXamlSourceNative>();
        check_hresult(native->AttachToWindow(g_win));
        HWND in; native->get_WindowHandle(&in);
        SetWindowPos(in, nullptr, 0, 0, 2560, 1440, SWP_SHOWWINDOW | SWP_NOACTIVATE);
        Grid root; source.Content(root);
        ShowWindow(g_win, SW_SHOWNOACTIVATE);
        Pump(500);
        std::vector<Line> real; // over the real network, as on the lock screen
        std::thread([&] { init_apartment(); Try(L"weather", [] { g_news.sky = FetchWeather(ReadText(L"vitral-place.txt")); }); Try(L"lyrics", [&] { real = FetchLyrics(L"Zedd", L"Clarity", 271); }); }).join();
        wprintf(L"weather %d: %.1f, %.1f to %.1f, code %d, %zu hours. lyrics: %zu lines, first at %.1f s\n", g_news.sky.known, g_news.sky.temp, g_news.sky.min, g_news.sky.max, g_news.sky.code, g_news.sky.hours.size(), real.size(), real.empty() ? 0 : real[0].at);
        auto lrc = ParseLrc(L"[ar:x]\n[00:12.50] dos\r\n[00:01.00][00:20.00]uno [y] \nnada\n[00:15.00]\n");
        wprintf(L"lrc %s\n", lrc.size() == 4 && lrc[0].words == L"uno" && lrc[1].words == L"dos" && lrc[2].words.empty() && lrc[3].at == 20 ? L"ok" : L"WRONG");
        for (auto [y, m, n] : {std::tuple{2024, 2, 29}, {2026, 2, 28}, {2026, 12, 31}, {2026, 7, 31}, {2026, 8, 31}, {2026, 9, 30}, {2100, 2, 28}}) if (DaysIn(y, m) != n) wprintf(L"WRONG days in %d-%d\n", y, m);
        g_news.skyTurn = 1; g_news.helper = true;
        g_news.apps = ReadApps(); wprintf(L"apps from Vitral Glass: %zu\n", g_news.apps.size());
        std::vector<Line> words; for (int i = 0; i < 15; i++) words.push_back({60 + i * 3.2, std::vector{L"Aquí va la letra", L"de la canción que suena", L"avanzando línea por línea, y esta es larga", L"la que toca ahora se enciende", L"y las demás esperan su turno"}[i % 5]});
        Build(root); Refresh();
        Pump(500); Shot(L"1-rest");
        Play(L"Clarity", L"Zedd", a[3], true, 70); g_news.lines = words; g_news.linesTurn++; // the song arrives while it is still shut, as in the real one
        Pump(780); Shot(L"2-opening"); Pump(120); Shot(L"3-opening"); Pump(1500); Shot(L"4-song");
        // what a click finds
        auto hit = [&](const wchar_t* what, float x, float y) {
            std::wstring names; for (auto e : VisualTreeHelper::FindElementsInHostCoordinates(Windows::Foundation::Point{x, y}, root)) if (auto f = e.try_as<FrameworkElement>(); f && !f.Name().empty()) names += f.Name() + L" ";
            wprintf(L"click on %ls: %ls\n", what, names.empty() ? L"(goes to Windows)" : names.c_str());
        };
        auto at = [&](const wchar_t* name) { auto e = ui.all.FindName(name).as<FrameworkElement>(); return e.TransformToVisual(root).TransformPoint({(float)e.ActualWidth() / 2, (float)e.ActualHeight() / 2}); };
        for (auto k : {L"previous", L"play", L"next", L"music", L"clock", L"face", L"weather", L"week", L"lyrics", L"notes", L"suspend", L"restart", L"shutdown"}) { auto p = at(k); hit(k, p.X, p.Y); }
        hit(L"the wallpaper", 50, 50);
        g_wake = CreateEventW(nullptr, FALSE, FALSE, nullptr);
        auto press = [&](const wchar_t* name) { Automation::Peers::ButtonAutomationPeer(ui.all.FindName(name).as<Button>()).as<Automation::Provider::IInvokeProvider>().Invoke(); Pump(60); };
        for (auto k : {L"previous", L"play", L"next"}) { g_key = 0; press(k); wprintf(L"%ls sends %d, wakes %d\n", k, g_key.load(), WaitForSingleObject(g_wake, 0) == 0); }
        auto icon = [&] { return ui.pauseIcon.Opacity() == 1 && ui.playIcon.Opacity() == 0 ? L"pause" : ui.pauseIcon.Opacity() == 0 && ui.playIcon.Opacity() == 1 ? L"play" : L"WRONG"; };
        auto invoke = [&] { Automation::Peers::ButtonAutomationPeer(ui.all.FindName(L"play").as<Button>()).as<Automation::Provider::IInvokeProvider>().Invoke(); MSG m; for (int i = 0; i < 20; i++) { while (PeekMessageW(&m, nullptr, 0, 0, PM_REMOVE)) DispatchMessageW(&m); Sleep(1); } };
        g_song.playing = true; Refresh(); auto i0 = icon(); invoke(); auto i1 = icon(); double stop = g_song.Second(); Sleep(50); bool still = g_song.Second() == stop; invoke();
        wprintf(L"button: %ls, after a click %ls (song stands still %d), after another %ls\n", i0, i1, still, icon());
        { // a new wallpaper on the disk is taken up without starting again
            auto img = [] { return ui.all.FindName(L"wall").as<Image>().Source(); };
            auto was = img(); Refresh(); bool same = img() == was;
            HANDLE f = CreateFileW((g_dir + L"vitral-wall.jpg").c_str(), FILE_WRITE_ATTRIBUTES, 7, nullptr, OPEN_EXISTING, 0, nullptr);
            FILETIME t; GetSystemTimeAsFileTime(&t); SetFileTime(f, nullptr, nullptr, &t); CloseHandle(f);
            Refresh(); wprintf(L"wallpaper: %ls\n", same && img() != was ? L"taken up when it changes" : L"WRONG");
        }
        // the question: it writes nothing until "yes", in a folder of its own that nobody obeys
        auto wrote = [&] { auto t = ReadText(L"ask\\do"); DeleteFileW((g_dir + L"ask\\do").c_str()); return t; };
        for (auto k : {L"suspend", L"restart", L"shutdown"}) {
            press(k); auto before = wrote(); Pump(300); if (k == std::wstring(L"shutdown")) { Shot(L"5-ask"); hit(L"music under the question", at(L"play").X, at(L"play").Y); hit(L"the PIN under the question", 50, 50); }
            press(L"no"); auto no = wrote(); bool shut = !Asking(); press(k); press(L"yes"); auto yes = wrote(); press(L"yes"); auto twice = wrote();
            wprintf(L"%ls: asked '%ls', no '%ls' closes %d, yes '%ls', again '%ls'\n", k, before.c_str(), no.c_str(), shut, yes.c_str(), twice.c_str());
            if (k == std::wstring(L"shutdown")) Shot(L"6-doing");
            Close();
        }
        for (auto [box, in] : {std::pair{L"clock", L"panel"}, {L"weather", L"left"}, {L"week", L"left"}, {L"notes", L"right"}, {L"power", L"panel"}}) { auto e = ui.all.FindName(box).as<FrameworkElement>(); wprintf(L"%ls %.0fx%.0f  ", box, e.ActualWidth(), e.ActualHeight()); }
        puts("");
        Play(L"Un título muy largo que no cabe de ninguna manera en la tarjeta", L"Lil Tecca", a[4], false, 150); g_news.lines.clear(); g_news.linesTurn++; Pump(1200); Shot(L"7-wordless");
        g_news.apps.clear(); g_news.appsTurn++;
        Play(L"", L"", nullptr, false, 0); Pump(1500); Shot(L"8-quiet");
        g_news.apps = {{L"Discord", L"12", L""}, {L"Un programa con un nombre larguísimo de verdad", L"1", L""}, {L"C", L"1", L""}, {L"D", L"3", L""}, {L"E", L"1", L""}, {L"F", L"1", L""}, {L"G", L"1", L""}, {L"H", L"1", L""}}; g_news.appsTurn++;
        g_news.sky = {.failed = true}; g_news.skyTurn++; g_news.helper = false; Pump(600); Shot(L"9-many");
        Play(L"Clarity", L"Zedd", a[3], true, 70); g_news.lines = words; g_news.linesTurn++; g_news.look = L"#b0307a"; Pump(1500); Shot(L"a-own-colour"); // blue cover, the user's pink
        g_news.look = L"#1e8b44 #ffe9a8"; Pump(1000); Shot(L"b-own-text");
        Open(); Pump(1250); Pump(900);
        Remove(); Pump(200); wprintf(L"left behind: %u\n", root.Children().Size());
        source.Close(); 
    } catch (hresult_error const& e) { wprintf(L"FAILED %08X %ls\n", (unsigned)e.code(), e.message().c_str()); return 1; }
    fflush(stdout); ExitProcess(0);
}
