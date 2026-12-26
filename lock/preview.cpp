// Draws the lock screen of vitral-lock.wh.cpp in a window out of sight and saves what it shows, since the real one cannot be captured.
// preview.exe <folder of make.py> <out folder> <cover.jpg> <cover.jpg>
#define VITRAL_PREVIEW
#include <cstdio>
#include <ctime>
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
        if (GetTickCount64() >= next) { next = GetTickCount64() + 250; if (ui.all && !Try(L"frame", Refresh)) puts("frame failed"); if (ui.all) std::thread([] { init_apartment(); if (!Try(L"glass", MakePanes)) puts("glass failed"); }).join(); }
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
        g_news.apps = ReadApps(); wprintf(L"apps from Vitral Shell: %zu\n", g_news.apps.size());
        std::vector<Line> words; for (int i = 0; i < 15; i++) words.push_back({60 + i * 3.2, std::vector{L"Aquí va la letra", L"de la canción que suena", L"avanzando línea por línea, y esta es larga, para ver cómo se parte en dos", L"la que toca ahora se enciende", L"y las demás esperan su turno"}[i % 5]});
        auto bad = [](const wchar_t* what, bool ok) { wprintf(L"%ls %ls\n", ok ? L"ok   " : L"WRONG", what); };
        Build(root); Refresh();
        auto card = [&](int i) { return VisualOf(ui.card[i]).Opacity(); };
        Pump(400); Shot(L"1-rest"); Pump(1700); Shot(L"2-quiet");
        bad(L"no music, no card of it", ui.tab[0].Visibility() == Visibility::Collapsed);
        Play(L"Clarity", L"Zedd", a[3], true, 70); g_news.lines = words; g_news.linesTurn++;
        Pump(1500); Shot(L"3-song"); bad(L"the line being sung", ui.now.Text() == words[ui.sung].words);
        // what a click finds
        auto hit = [&](float x, float y) {
            std::wstring names = L" "; for (auto e : VisualTreeHelper::FindElementsInHostCoordinates(Windows::Foundation::Point{x, y}, root)) if (auto f = e.try_as<FrameworkElement>(); f && !f.Name().empty()) names += f.Name() + L" ";
            return names;
        };
        auto at = [&](const wchar_t* name) { auto e = ui.all.FindName(name).as<FrameworkElement>(); auto p = e.TransformToVisual(root).TransformPoint({(float)e.ActualWidth() / 2, (float)e.ActualHeight() / 2}); return hit(p.X, p.Y); };
        for (auto k : {L"clock", L"date", L"now", L"face", L"play", L"shutdown"}) bad((std::wstring(k) + L", with everything shut, leaves the click to Windows").c_str(), at(k) == L" ");
        bad(L"the wallpaper leaves it to Windows", hit(50, 50) == L" " && hit(1300, 700) == L" ");
        bad(L"the four at the bottom take it", at(L"t0").find(L" t0 ") != std::wstring::npos && at(L"t3").find(L" t3 ") != std::wstring::npos);
        g_wake = CreateEventW(nullptr, FALSE, FALSE, nullptr);
        auto press = [&](std::wstring const& name, int ms = 60) { Automation::Peers::ButtonAutomationPeer(ui.all.FindName(name).as<Button>()).as<Automation::Provider::IInvokeProvider>().Invoke(); Pump(ms); };
        // a glance: opens, stays while the mouse is there, goes after it
        Later(1, 160); Pump(60); bad(L"not at once", ui.open == -1); Pump(700); bad(L"a glance opens it", ui.open == 1); Shot(L"4-sky");
        Later(-1, 320); Pump(700); bad(L"and it goes", ui.open == -1);
        press(L"t0", 900); bad(L"a click keeps it", ui.pinned && ui.open == 0); Shot(L"5-music"); bad(L"play can be clicked", at(L"play").find(L" play ") != std::wstring::npos);
        for (auto [k, n] : {std::pair{L"previous", kPrevious}, {L"play", kToggle}, {L"next", kNext}}) { g_key = 0; press(k); bad((std::wstring(k) + L" reaches the player").c_str(), g_key == n && WaitForSingleObject(g_wake, 0) == 0); }
        auto icon = [&] { return ui.pauseIcon.Opacity() == 1 && ui.playIcon.Opacity() == 0 ? 1 : ui.pauseIcon.Opacity() == 0 && ui.playIcon.Opacity() == 1 ? 2 : 0; };
        g_song.playing = true; Refresh(); int i0 = icon(); press(L"play"); int i1 = icon(); double stop = g_song.Second(); Sleep(50); bool still = g_song.Second() == stop; press(L"play");
        bad(L"the button changes at the click and the song stands still", i0 == 1 && i1 == 2 && still && icon() == 1);
        g_news.apps = {{L"Discord", L"3", L"", 0}, {L"WhatsApp", L"2", L"", 0}, {L"Orca", L"1", L"", 0}}; for (auto& x : g_news.apps) x.at = time(nullptr) - 60 * (&x - &g_news.apps[0]) * 95 - 240; g_news.appsTurn++; Pump(300);
        press(L"t2", 900); bad(L"another click changes it", ui.open == 2); Shot(L"6-news");
        press(L"t2", 500); bad(L"the same one closes it", ui.open == -1 && !ui.pinned);
        { // a new wallpaper on the disk is taken up without starting again
            auto img = [] { return ui.all.FindName(L"wall").as<Image>().Source(); };
            auto was = img(); Refresh(); bool same = img() == was;
            HANDLE f = CreateFileW((g_dir + L"vitral-wall.jpg").c_str(), FILE_WRITE_ATTRIBUTES, 7, nullptr, OPEN_EXISTING, 0, nullptr);
            FILETIME t; GetSystemTimeAsFileTime(&t); SetFileTime(f, nullptr, nullptr, &t); CloseHandle(f);
            Refresh(); bad(L"a new wallpaper is taken up", same && img() != was);
        }
        // the orders: written once, in a folder of its own that nobody obeys, and the two that lose work only at the second click
        auto wrote = [&] { auto t = ReadText(L"ask\\do"); DeleteFileW((g_dir + L"ask\\do").c_str()); return t; };
        wrote(); press(L"t3", 700); Shot(L"7-power");
        for (auto k : {L"restart", L"shutdown"}) {
            press(k, 250); bad((std::wstring(k) + L" asks first").c_str(), wrote().empty() && ui.asked >= 0); if (k == std::wstring(L"shutdown")) Shot(L"8-ask");
            Calm(); bad(L"and forgets when the mouse goes", ui.asked == -1); press(k); wrote(); press(k); bad(L"the second click does it", wrote() == k); press(k); press(L"suspend"); bad(L"once", wrote().empty());
            Calm();
        }
        press(L"restart"); press(L"shutdown"); bad(L"one asked, the other clicked: nothing", wrote().empty()); press(L"suspend"); bad(L"suspend needs no question", wrote() == L"suspend"); Calm();
        press(L"restart"); press(L"t1", 300); press(L"t3", 300); press(L"restart"); bad(L"asked again after another card", wrote().empty()); Calm(); press(L"t3", 400);
        // what the shell says
        FILETIME lf; SYSTEMTIME lt; GetLocalTime(&lt); SystemTimeToFileTime(&lt, &lf); long long now = ((long long)lf.dwHighDateTime << 32 | lf.dwLowDateTime) / 10000000 - 11644473600ll, noon = now / 86400 * 86400;
        Wish(L"show music power\nopen power\nnext " + std::to_wstring(noon + 13 * 3600) + L" Uno dos\nnext " + std::to_wstring(noon + 86400 + 16 * 3600 + 300) + L" Tres\n");
        bad(L"the plan is read", ui.wish.on[0] && !ui.wish.on[1] && !ui.wish.on[2] && ui.wish.on[3] && ui.wish.open == 3 && ui.wish.next.size() == 2);
        bad(L"the next event", Event(noon + 9 * 3600) == L"Uno dos, hoy a las 13:00" && Event(noon + 14 * 3600) == L"Tres, mañana a las 16:05" && Event(noon + 3 * 86400).empty());
        bad(L"how long ago", Ago(100, 130) == L"Recién" && Ago(0, 240) == L"Hace 4 min" && Ago(0, 7300) == L"Hace 2 h" && Ago(0, 90000) == L"Hace 1 día");
        g_news.plan = L"show music sky power\nopen sky\nnext " + std::to_wstring(now + 3600) + L" Reunión de tesis\n";
        g_news.apps.clear(); g_news.appsTurn++; Play(L"", L"", nullptr, false, 0); Pump(1200); Shot(L"9-always-open"); bad(L"one that never closes", ui.open == 1 && card(1) > 0);
        g_news.plan = L"show music sky news power\nnext " + std::to_wstring(now + 3600) + L" Reunión de tesis\n"; Pump(1200); Shot(L"a-event"); bad(L"it closes when that is off", ui.open == -1);
        Play(L"Un título muy largo que no cabe de ninguna manera en la tarjeta de la música", L"Lil Tecca", a[4], true, 150); g_news.lines.clear(); g_news.linesTurn++; g_news.look = L"#b0307a"; Pump(1000); press(L"t0", 900); Shot(L"b-wordless");
        Play(L"", L"", nullptr, false, 0); g_news.look = L"#1e8b44 #ffe9a8"; g_news.apps = {{L"Un programa con un nombre larguísimo de verdad", L"12", L""}, {L"B", L"1", L""}, {L"C", L"1", L""}, {L"D", L"3", L""}, {L"E", L"1", L""}, {L"F", L"1", L""}, {L"G", L"1", L""}}; g_news.appsTurn++;
        g_news.sky = {.failed = true}; g_news.skyTurn++; Pump(900); bad(L"its card goes with the song", ui.open == -1); press(L"t2", 900); Shot(L"c-many"); press(L"t1", 700); Shot(L"d-no-sky");
        g_news.helper = false; press(L"t3", 700); Shot(L"e-no-shell"); bad(L"no orders without the shell", ui.orders.Visibility() == Visibility::Collapsed);
        Open(); Pump(900); Shot(L"f-opening"); Pump(1200); bad(L"open again from the start", ui.open == -1 && !ui.pinned);
        Remove(); Pump(200); bad(L"nothing left behind", !root.Children().Size());
        source.Close(); 
    } catch (hresult_error const& e) { wprintf(L"FAILED %08X %ls\n", (unsigned)e.code(), e.message().c_str()); return 1; }
    fflush(stdout); ExitProcess(0);
}
