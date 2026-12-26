// ==WindhawkMod==
// @id              vitral-lock
// @name            Vitral Lock
// @description     Pantalla de bloqueo de Vitral: la hora y la letra de tu música sobre tu fondo, y una cápsula de vidrio que abre la música, el clima, tus notificaciones y los botones de apagado
// @version         0.8
// @author          iFabi
// @include         LockApp.exe
// @architecture    x86-64
// @compilerOptions -lole32 -loleaut32 -lruntimeobject -lshcore -lwinhttp
// ==/WindhawkMod==

// Draws over the first page of the lock screen (LockApp.exe) and never enters the PIN screen (LogonUI.exe).
// Only the glass at the bottom left takes the mouse: a click anywhere else reaches Windows, which opens the PIN.
// It asks open-meteo.com for the weather of the place in vitral-place.txt and lrclib.net for the lyrics, with the artist, title and length.
// Its colour is the one the desktop has at that moment: the cover's, or the user's own when that switch of Vitral is off.
// That colour, the notifications, the next event, which cards there are and the power come through Vitral Shell (shell/crates/platform/src/lock.rs); without it there are neither notifications nor power buttons.
// Every card is a piece of liquid glass: the wallpaper bent at its edges as the desktop's glass does (shell/crates/compose/src/liquid.hlsl), worked out once.
// Its files (lock/make.py) and its log are in LockApp's own folder, LocalState. lock/preview.cpp draws the same in a window.

#include <windows.h>
#undef GetCurrentTime
#include <shcore.h>
#include <winhttp.h>
#include <algorithm>
#include <atomic>
#include <cmath>
#include <functional>
#include <map>
#include <mutex>
#include <string>
#include <vector>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.Foundation.Numerics.h>
#include <winrt/Windows.Data.Json.h>
#include <winrt/Windows.Devices.Input.h>
#include <winrt/Windows.Graphics.Imaging.h>
#include <winrt/Windows.Media.Control.h>
#include <winrt/Windows.Storage.Streams.h>
#include <winrt/Windows.UI.h>
#include <winrt/Windows.UI.Composition.h>
#include <winrt/Windows.UI.Input.h>
#include <winrt/Windows.UI.Xaml.h>
#include <winrt/Windows.UI.Xaml.Automation.h>
#include <winrt/Windows.UI.Xaml.Controls.h>
#include <winrt/Windows.UI.Xaml.Controls.Primitives.h>
#include <winrt/Windows.UI.Xaml.Documents.h>
#include <winrt/Windows.UI.Xaml.Hosting.h>
#include <winrt/Windows.UI.Xaml.Input.h>
#include <winrt/Windows.UI.Xaml.Interop.h>
#include <winrt/Windows.UI.Xaml.Markup.h>
#include <winrt/Windows.UI.Xaml.Media.h>
#include <winrt/Windows.UI.Xaml.Media.Animation.h>
#include <winrt/Windows.UI.Xaml.Media.Imaging.h>
#include <winrt/Windows.UI.Xaml.Shapes.h>

using namespace winrt;
using namespace winrt::Windows::UI::Xaml;
using namespace winrt::Windows::UI::Xaml::Controls;
using namespace winrt::Windows::UI::Xaml::Media;
namespace mc = winrt::Windows::Media::Control;
namespace st = winrt::Windows::Storage::Streams;
namespace wc = winrt::Windows::UI::Composition;
namespace im = winrt::Windows::Graphics::Imaging;
namespace js = winrt::Windows::Data::Json;
namespace in = winrt::Windows::UI::Xaml::Input;
using winrt::Windows::Foundation::TimeSpan;
using winrt::Windows::Foundation::Numerics::float2;
using winrt::Windows::Foundation::Numerics::float3;
using winrt::Windows::UI::Color;

std::wstring g_dir, g_fonts;
std::mutex g_logLock, g_songLock;
void Log(std::wstring const& text) {
    Wh_Log(L"%s", text.c_str());
    std::lock_guard lock(g_logLock);
    HANDLE f = CreateFileW((g_dir + L"vitral-lock.log").c_str(), FILE_APPEND_DATA, FILE_SHARE_READ | FILE_SHARE_WRITE, nullptr, OPEN_ALWAYS, 0, nullptr);
    if (f == INVALID_HANDLE_VALUE) return;
    LARGE_INTEGER size;
    if (GetFileSizeEx(f, &size) && size.QuadPart < 1 << 20) { // a fault that repeats must not fill the disk
        SYSTEMTIME t; GetLocalTime(&t);
        wchar_t at[32]; swprintf_s(at, L"%02d:%02d:%02d.%03d ", t.wHour, t.wMinute, t.wSecond, t.wMilliseconds);
        std::string line = to_string(at + text + L"\r\n");
        DWORD n; WriteFile(f, line.data(), (DWORD)line.size(), &n, nullptr);
    }
    CloseHandle(f);
}
template <class F> bool Try(const wchar_t* what, F f) {
    try { f(); return true; }
    catch (hresult_error const& e) { wchar_t code[16]; swprintf_s(code, L" %08X ", (unsigned)e.code()); Log(std::wstring(L"FAILED ") + what + code + e.message().c_str()); }
    catch (...) { Log(std::wstring(L"FAILED ") + what); }
    return false;
}
st::IRandomAccessStream OpenFile(std::wstring const& path) {
    st::IRandomAccessStream s{nullptr};
    check_hresult(CreateRandomAccessStreamOnFile(path.c_str(), 0 /* read */, guid_of<st::IRandomAccessStream>(), put_abi(s)));
    return s;
}

// ---- colour: the same rules as the desktop
Color SeedOf(st::IRandomAccessStream const& s, bool wall) {
    auto d = im::BitmapDecoder::CreateAsync(s).get();
    im::BitmapTransform t; t.ScaledWidth(96); t.ScaledHeight(96);
    auto px = d.GetPixelDataAsync(im::BitmapPixelFormat::Rgba8, im::BitmapAlphaMode::Ignore, t, im::ExifOrientationMode::IgnoreExifOrientation, im::ColorManagementMode::DoNotColorManage).get().DetachPixelData();
    double bins[24][4]{};
    unsigned vivid = 0, all = 0;
    for (uint32_t i = 0; i + 3 < px.size(); i += 4) {
        int r = px[i], g = px[i + 1], b = px[i + 2], max = std::max({r, g, b}), c = max - std::min({r, g, b});
        if (wall && c <= 60) continue; // a dark wallpaper: only its vivid spots count
        all++;
        if (c < 24) continue; // the noise of a black and white photo
        vivid++;
        double h = std::fmod(max == r ? double(g - b) / c + 6 : max == g ? double(b - r) / c + 2 : double(r - g) / c + 4, 6);
        auto& bin = bins[int(h * 4) % 24];
        bin[0] += r * c; bin[1] += g * c; bin[2] += b * c; bin[3] += c;
    }
    if (!vivid || vivid < all / 40.) return {255, 128, 128, 128};
    auto& top = *std::max_element(std::begin(bins), std::end(bins), [](auto& a, auto& b) { return a[3] < b[3]; });
    return {255, (uint8_t)std::lround(top[0] / top[3]), (uint8_t)std::lround(top[1] / top[3]), (uint8_t)std::lround(top[2] / top[3])};
}
// CSS oklch(from seed l min(c, most) h / alpha)
Color Tone(Color seed, double l, double most, double alpha = 1) {
    auto lin = [](double v) { v /= 255; return v <= .04045 ? v / 12.92 : std::pow((v + .055) / 1.055, 2.4); };
    double r = lin(seed.R), g = lin(seed.G), b = lin(seed.B);
    double L = std::cbrt(.4122214708 * r + .5363325363 * g + .0514459929 * b), M = std::cbrt(.2119034982 * r + .6806995451 * g + .1073969566 * b), S = std::cbrt(.0883024619 * r + .2817188376 * g + .6299787005 * b);
    double A = 1.9779984951 * L - 2.428592205 * M + .4505937099 * S, B = .0259040371 * L + .7827717662 * M - .808675766 * S, c = std::hypot(A, B);
    double k = c > most ? most / c : 1;
    A *= k; B *= k;
    L = std::pow(l + .3963377774 * A + .2158037573 * B, 3); M = std::pow(l - .1055613458 * A - .0638541728 * B, 3); S = std::pow(l - .0894841775 * A - 1.291485548 * B, 3);
    auto out = [](double v) { v = std::clamp(v, 0., 1.); return (uint8_t)std::lround(255 * (v <= .0031308 ? v * 12.92 : 1.055 * std::pow(v, 1 / 2.4) - .055)); };
    return {(uint8_t)std::lround(alpha * 255), out(4.0767416621 * L - 3.3077115913 * M + .2309699292 * S), out(-1.2684380046 * L + 2.6097574011 * M - .3413193965 * S), out(-.0041960863 * L - .7034186147 * M + 1.707614701 * S)};
}

// ---- the song: read on the worker thread, drawn on the lock screen's own
struct Song {
    std::wstring title, artist;
    bool playing = false, app = true; // app: not a browser, whose title can be any video
    double at = 0, length = 0; // seconds, at the moment `when`
    ULONGLONG when = 0;
    std::vector<uint8_t> bytes; // the cover
    st::IRandomAccessStream cover{nullptr};
    Color seed{255, 128, 128, 128};
    int turn = 0; // changes with the cover
    void Cover(std::vector<uint8_t> const& data, Color none) { // on a worker thread
        bytes = data; cover = nullptr; seed = none; turn++;
        if (!bytes.empty()) Try(L"cover", [&] {
            st::InMemoryRandomAccessStream mem;
            st::DataWriter w(mem);
            w.WriteBytes(bytes); w.StoreAsync().get(); w.DetachStream();
            cover = mem;
            seed = SeedOf(mem.CloneStream(), false);
        });
    }
    double Second() const { return at + (playing ? (GetTickCount64() - when) / 1000. : 0); }
    double Now() const { return length > 0 ? std::clamp(Second() / length, 0., 1.) : 0; }
};
Song g_song;
Color g_wallSeed{255, 128, 128, 128};
enum { kNone, kPrevious, kToggle, kNext };
std::atomic<int> g_key{kNone};
ULONGLONG g_hold = 0; // until then the button is believed, not the player, which tells it has paused a moment later (under g_songLock)
HANDLE g_stop = nullptr, g_wake = nullptr;
#ifndef VITRAL_PREVIEW
mc::GlobalSystemMediaTransportControlsSessionManager g_media{nullptr};
int g_recheck = 0;
std::vector<uint8_t> Bytes(st::IRandomAccessStreamReference const& ref) {
    if (!ref) return {};
    auto s = ref.OpenReadAsync().get();
    if (!s.Size() || s.Size() > 16 << 20) return {};
    st::DataReader r(s);
    std::vector<uint8_t> out(r.LoadAsync((uint32_t)s.Size()).get());
    r.ReadBytes(out);
    return out;
}
void ReadSong() {
    if (!g_media) g_media = mc::GlobalSystemMediaTransportControlsSessionManager::RequestAsync().get();
    Song now, was;
    { std::lock_guard lock(g_songLock); was = g_song; }
    if (auto s = g_media.GetCurrentSession()) {
        if (int key = g_key.exchange(kNone)) {
            bool ok = key == kToggle ? s.TryTogglePlayPauseAsync().get() : key == kNext ? s.TrySkipNextAsync().get() : s.TrySkipPreviousAsync().get();
            if (!ok) { Log(L"the player refused " + std::to_wstring(key)); std::lock_guard lock(g_songLock); g_hold = 0; }
            Sleep(120); // it answers before it has changed
        }
        auto p = s.TryGetMediaPropertiesAsync().get();
        now.title = p.Title(); now.artist = p.Artist();
        if (!now.title.empty()) {
            std::wstring owner = s.SourceAppUserModelId().c_str();
            CharLowerBuffW(owner.data(), (DWORD)owner.size());
            for (auto b : {L"brave", L"chrome", L"edge", L"firefox", L"308046b0af4a39cb", L"opera", L"vivaldi", L"browser"}) if (owner.find(b) != std::wstring::npos) now.app = false;
            now.playing = s.GetPlaybackInfo().PlaybackStatus() == mc::GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
            auto sec = [](TimeSpan t) { return std::chrono::duration<double>(t).count(); };
            auto line = s.GetTimelineProperties();
            now.length = sec(line.EndTime() - line.StartTime());
            now.at = sec(line.Position() - line.StartTime());
            double since = sec(winrt::clock::now() - line.LastUpdatedTime());
            if (now.playing && since > 0 && since < 86400) now.at += since;
            now.when = GetTickCount64();
            if (now.title != was.title || now.artist != was.artist) g_recheck = 6; // the cover often comes after the title
            now.bytes = was.bytes; now.cover = was.cover; now.seed = was.seed; now.turn = was.turn;
            if (g_recheck > 0) {
                g_recheck--;
                std::vector<uint8_t> bytes;
                Try(L"cover bytes", [&] { bytes = Bytes(p.Thumbnail()); });
                if (bytes != was.bytes && (!bytes.empty() || g_recheck < 3)) now.Cover(bytes, g_wallSeed);
            }
        }
    } else g_key = kNone;
    if (now.title.empty()) now.turn = was.turn + !was.title.empty();
    std::lock_guard lock(g_songLock);
    if (GetTickCount64() < g_hold && now.title == g_song.title) { now.playing = g_song.playing; now.at = g_song.at; now.when = g_song.when; }
    else if (now.playing != was.playing) Log(now.playing ? L"playing" : L"paused");
    g_song = std::move(now);
}
#endif

// ---- the weather, the lyrics and the notifications: read on a thread of their own, a slow network must not hold the song
struct Weather { bool known = false, failed = false, day = true; double temp = 0, max = 0, min = 0; int code = 0; std::vector<double> hours; ULONGLONG when = 0; };
struct Line { double at; std::wstring words; };
struct App { std::wstring name, count, icon; long long at = 0; };
struct News {
    Weather sky; int skyTurn = 0;
    std::vector<Line> lines; int linesTurn = 0;
    std::vector<App> apps; int appsTurn = 0;
    bool helper = false; // Vitral Shell answers
    std::wstring look; // "#main colour #text colour", the second only when the user chose one
    std::wstring plan; // the lines of vitral-lock.txt
} g_news;
std::mutex g_newsLock;

std::wstring ReadText(std::wstring const& name) {
    HANDLE f = CreateFileW((g_dir + name).c_str(), GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, nullptr, OPEN_EXISTING, 0, nullptr);
    if (f == INVALID_HANDLE_VALUE) return L"";
    std::string buf(16384, 0); DWORD n = 0; ReadFile(f, buf.data(), (DWORD)buf.size(), &n, nullptr); CloseHandle(f);
    return to_hstring(std::string_view(buf.data(), n)).c_str();
}
bool WriteText(std::wstring const& name, std::string const& text) {
    HANDLE f = CreateFileW((g_dir + name).c_str(), GENERIC_WRITE, FILE_SHARE_READ, nullptr, CREATE_ALWAYS, 0, nullptr);
    if (f == INVALID_HANDLE_VALUE) return false;
    DWORD n = 0; bool ok = WriteFile(f, text.data(), (DWORD)text.size(), &n, nullptr); CloseHandle(f);
    return ok;
}
// The answer as JSON, or null when there is none for that (404)
js::IJsonValue Get(std::wstring const& url) { // WinHTTP: WinRT's own client turns down open-meteo's valid certificate
    struct Handle { HINTERNET h; ~Handle() { if (h) WinHttpCloseHandle(h); } };
    auto need = [](bool ok) { if (!ok) throw_last_error(); };
    URL_COMPONENTS u{sizeof u}; wchar_t host[256], path[2048];
    u.lpszHostName = host; u.dwHostNameLength = 256; u.lpszUrlPath = path; u.dwUrlPathLength = 2048;
    need(WinHttpCrackUrl(url.c_str(), 0, 0, &u));
    Handle web{WinHttpOpen(L"Vitral", WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, nullptr, nullptr, 0)}; need(web.h);
    WinHttpSetTimeouts(web.h, 5000, 5000, 5000, 8000);
    Handle to{WinHttpConnect(web.h, host, INTERNET_DEFAULT_HTTPS_PORT, 0)}; need(to.h);
    Handle ask{WinHttpOpenRequest(to.h, L"GET", path, nullptr, nullptr, nullptr, WINHTTP_FLAG_SECURE)}; need(ask.h);
    need(WinHttpSendRequest(ask.h, nullptr, 0, nullptr, 0, 0, 0) && WinHttpReceiveResponse(ask.h, nullptr));
    DWORD code = 0, n = sizeof code;
    need(WinHttpQueryHeaders(ask.h, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, nullptr, &code, &n, nullptr));
    if (code == 404) return nullptr;
    if (code != 200) throw hresult_error(E_FAIL, L"HTTP " + to_hstring((uint32_t)code));
    std::string body;
    for (char part[16384];;) {
        need(WinHttpReadData(ask.h, part, sizeof part, &n));
        if (!n) break;
        body.append(part, n);
        if (body.size() > 8 << 20) throw hresult_error(E_FAIL, L"too long");
    }
    return js::JsonValue::Parse(to_hstring(body));
}
std::wstring Esc(std::wstring const& s) { return winrt::Windows::Foundation::Uri::EscapeComponent(s).c_str(); }
Weather FetchWeather(std::wstring const& place) { // "latitude longitude"
    double lat, lon;
    if (swscanf(place.c_str(), L"%lf %lf", &lat, &lon) != 2) throw hresult_error(E_FAIL, L"no place in vitral-place.txt");
    auto f = Get(L"https://api.open-meteo.com/v1/forecast?latitude=" + std::to_wstring(lat) + L"&longitude=" + std::to_wstring(lon)
        + L"&current=temperature_2m,weather_code,is_day&hourly=temperature_2m&daily=temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=1&forecast_hours=6").GetObject();
    auto now = f.GetNamedObject(L"current"), daily = f.GetNamedObject(L"daily");
    Weather w;
    w.temp = now.GetNamedNumber(L"temperature_2m"); w.code = (int)now.GetNamedNumber(L"weather_code"); w.day = now.GetNamedNumber(L"is_day") == 1;
    w.max = daily.GetNamedArray(L"temperature_2m_max").GetNumberAt(0); w.min = daily.GetNamedArray(L"temperature_2m_min").GetNumberAt(0);
    for (auto v : f.GetNamedObject(L"hourly").GetNamedArray(L"temperature_2m")) if (v.ValueType() == js::JsonValueType::Number) w.hours.push_back(v.GetNumber());
    if (w.hours.size() != 6) throw hresult_error(E_FAIL, L"no hours");
    w.hours[0] = w.temp; w.known = true; w.when = GetTickCount64();
    return w;
}
// Which song the words belong to
std::vector<Line> ParseLrc(std::wstring const& text) {
    std::vector<Line> out;
    for (size_t i = 0; i < text.size();) {
        size_t end = std::min(text.find(L'\n', i), text.size());
        std::vector<double> at; std::wstring words;
        while (i < end) {
            size_t close;
            if (text[i] == L'[' && (close = text.find(L']', i)) < end) { int m; double s; if (swscanf(text.c_str() + i, L"[%d:%lf]", &m, &s) == 2) at.push_back(m * 60 + s); i = close + 1; }
            else words += text[i++];
        }
        i = end + 1;
        size_t a = words.find_first_not_of(L" \r\t"), b = words.find_last_not_of(L" \r\t");
        words = a == std::wstring::npos ? L"" : words.substr(a, b - a + 1);
        for (double t : at) out.push_back({t, words});
    }
    std::stable_sort(out.begin(), out.end(), [](auto& a, auto& b) { return a.at < b.at; });
    return out;
}
std::vector<Line> FetchLyrics(std::wstring const& artist, std::wstring const& title, double seconds) {
    auto text = [](js::JsonObject const& o) -> std::wstring { auto v = o.GetNamedValue(L"syncedLyrics", nullptr); return v && v.ValueType() == js::JsonValueType::String ? v.GetString().c_str() : L""; };
    std::wstring api = L"https://lrclib.net/api/";
    if (auto exact = Get(api + L"get?artist_name=" + Esc(artist) + L"&track_name=" + Esc(title) + L"&duration=" + std::to_wstring(std::lround(seconds)))) if (auto t = text(exact.GetObject()); !t.empty()) return ParseLrc(t);
    std::wstring plain = title.substr(0, title.find_first_of(L"([-")); // "(feat. X)", "- Remastered"
    plain.erase(plain.find_last_not_of(L' ') + 1);
    if (plain.empty()) plain = title;
    std::wstring best; double off = 4;
    if (auto others = Get(api + L"search?artist_name=" + Esc(artist.substr(0, artist.find_first_of(L",&"))) + L"&track_name=" + Esc(plain))) for (auto v : others.GetArray()) {
        auto o = v.GetObject(); auto t = text(o); double d = std::abs(o.GetNamedNumber(L"duration", 0) - seconds);
        if (!t.empty() && d < off) { off = d; best = t; }
    }
    return ParseLrc(best);
}
std::vector<App> ReadApps() {
    std::vector<App> out;
    std::wstring t = ReadText(L"vitral-notes.txt");
    for (size_t i = 0; i < t.size();) {
        size_t end = std::min(t.find(L'\n', i), t.size()), a = t.find(L'\t', i), b = a < end ? t.find(L'\t', a + 1) : a;
        if (b < end) { size_t c = std::min(t.find(L'\t', b + 1), end); out.push_back({t.substr(i, a - i), t.substr(a + 1, b - a - 1), t.substr(b + 1, c - b - 1), c < end ? _wtoi64(t.c_str() + c + 1) : 0}); }
        i = end + 1;
    }
    return out;
}
#ifndef VITRAL_PREVIEW
DWORD WINAPI Net(void*) {
    init_apartment();
    std::wstring sung, place = ReadText(L"vitral-place.txt");
    ULONGLONG skyNext = 0, songNext = 0, beat = 0;
    std::vector<App> had;
    { auto look = ReadText(L"vitral-color.txt"), plan = ReadText(L"vitral-lock.txt"); std::lock_guard lock(g_newsLock); g_news.look = look; g_news.plan = plan; }
    do {
        ULONGLONG now = GetTickCount64();
        { // what Vitral Shell answered to the last beat
            WIN32_FILE_ATTRIBUTE_DATA d; FILETIME t; GetSystemTimeAsFileTime(&t);
            auto n = [](FILETIME f) { return (ULONGLONG)f.dwHighDateTime << 32 | f.dwLowDateTime; };
            bool helper = GetFileAttributesExW((g_dir + L"vitral-notes.txt").c_str(), GetFileExInfoStandard, &d) && n(t) - n(d.ftLastWriteTime) < 80000000ull;
            auto apps = helper ? ReadApps() : std::vector<App>();
            auto look = ReadText(L"vitral-color.txt"), plan = ReadText(L"vitral-lock.txt");
            bool same = std::equal(apps.begin(), apps.end(), had.begin(), had.end(), [](auto& a, auto& b) { return a.name == b.name && a.count == b.count && a.icon == b.icon && a.at == b.at; });
            std::lock_guard lock(g_newsLock);
            g_news.helper = helper; g_news.plan = plan;
            if (look != g_news.look) { g_news.look = look; Log(L"colour of the desktop: " + look); }
            if (!same) { had = apps; g_news.apps = apps; g_news.appsTurn++; }
        }
        if (now >= beat) { beat = now + 1000; WriteText(L"ask\\here", "1"); } // tells it that the lock screen is up
        if (now >= skyNext) {
            Weather w;
            bool ok = Try(L"weather", [&] { w = FetchWeather(place); });
            skyNext = GetTickCount64() + (ok ? 20 * 60000 : 60000);
            std::lock_guard lock(g_newsLock);
            if (ok) g_news.sky = w; else if (!g_news.sky.known || now - g_news.sky.when > 3 * 3600000) g_news.sky = {.failed = true}; // an old reading stays up
            g_news.skyTurn++;
        }
        Song s; { std::lock_guard lock(g_songLock); s = g_song; }
        std::wstring key = s.title.empty() || s.artist.empty() || !s.app ? L"" : s.artist + L"\n" + s.title;
        if (key != sung) {
            sung = key; songNext = now + 900; // the length arrives a moment after the title
            std::lock_guard lock(g_newsLock);
            g_news.lines.clear(); g_news.linesTurn++;
        } else if (!key.empty() && songNext && now >= songNext) {
            std::vector<Line> lines;
            songNext = Try(L"lyrics", [&] { lines = FetchLyrics(s.artist, s.title, s.length); }) ? 0 : GetTickCount64() + 30000;
            std::lock_guard lock(g_newsLock);
            g_news.lines = lines; g_news.linesTurn++;
            if (!songNext) Log(L"lyrics: " + std::to_wstring(lines.size()) + L" lines");
        }
    } while (WaitForSingleObject(g_stop, 400) == WAIT_TIMEOUT);
    uninit_apartment();
    return 0;
}
#endif

// ---- the glass: what the wallpaper looks like through each card. The shader of the desktop, on the processor, since here nothing moves behind it
struct Pane {
    std::wstring name; int x, y, w, h, r; // on the 2560x1440 the panel is drawn for
    std::wstring Key() const { return name + L" " + std::to_wstring(x) + L" " + std::to_wstring(y) + L" " + std::to_wstring(w) + L" " + std::to_wstring(h); }
};
std::mutex g_paneLock;
std::vector<Pane> g_want;
std::map<std::wstring, st::IRandomAccessStream> g_panes;
ULONGLONG g_paneWall = 0; // the wallpaper they were made from
int g_paneTurn = 0;
ULONGLONG WallTime() { // when the desktop's wallpaper was last put here
    WIN32_FILE_ATTRIBUTE_DATA d{};
    GetFileAttributesExW((g_dir + L"vitral-wall.jpg").c_str(), GetFileExInfoStandard, &d);
    return (ULONGLONG)d.ftLastWriteTime.dwHighDateTime << 32 | d.ftLastWriteTime.dwLowDateTime;
}
struct Rgb { float r, g, b; };
struct Behind { // the wallpaper as it covers the screen, and a small blurred copy
    int w, h, sw, sh, ox, oy;
    com_array<uint8_t> clear;
    std::vector<Rgb> soft;
    Behind() {
        double aspect = double(GetSystemMetrics(SM_CXSCREEN)) / std::max(1, GetSystemMetrics(SM_CYSCREEN));
        w = std::max(2560, (int)std::lround(1440 * aspect)); h = std::max(1440, (int)std::lround(2560 / aspect));
        ox = (w - 2560) / 2; oy = (h - 1440) / 2;
        auto d = im::BitmapDecoder::CreateAsync(OpenFile(g_dir + L"vitral-wall.jpg")).get();
        double k = std::max(double(w) / d.PixelWidth(), double(h) / d.PixelHeight());
        im::BitmapTransform t; t.InterpolationMode(im::BitmapInterpolationMode::Fant);
        uint32_t tw = std::max<uint32_t>(w, std::lround(d.PixelWidth() * k)), th = std::max<uint32_t>(h, std::lround(d.PixelHeight() * k));
        t.ScaledWidth(tw); t.ScaledHeight(th); t.Bounds({(tw - w) / 2, (th - h) / 2, (uint32_t)w, (uint32_t)h});
        clear = d.GetPixelDataAsync(im::BitmapPixelFormat::Bgra8, im::BitmapAlphaMode::Ignore, t, im::ExifOrientationMode::IgnoreExifOrientation, im::ColorManagementMode::DoNotColorManage).get().DetachPixelData();
        if (clear.size() < (size_t)w * h * 4) throw hresult_error(E_FAIL, L"wallpaper too small");
        sw = w / 4; sh = h / 4; soft.resize(sw * sh);
        for (int y = 0; y < sh; y++) for (int x = 0; x < sw; x++) {
            int b = 0, g = 0, r = 0;
            for (int j = 0; j < 4; j++) for (int i = 0; i < 4; i++) { auto p = &clear[((y * 4 + j) * w + x * 4 + i) * 4]; b += p[0]; g += p[1]; r += p[2]; }
            soft[y * sw + x] = {r / 4080.f, g / 4080.f, b / 4080.f};
        }
        std::vector<Rgb> line(std::max(sw, sh));
        auto box = [&](int n, int start, int step) { // a running mean; three of them are close to a Gauss
            const int R = 5; Rgb a{};
            auto at = [&](int i) -> Rgb& { return soft[start + std::clamp(i, 0, n - 1) * step]; };
            for (int i = -R; i <= R; i++) { auto& p = at(i); a.r += p.r; a.g += p.g; a.b += p.b; }
            for (int i = 0; i < n; i++) { line[i] = {a.r / 11, a.g / 11, a.b / 11}; auto &p = at(i + R + 1), &q = at(i - R); a.r += p.r - q.r; a.g += p.g - q.g; a.b += p.b - q.b; }
            for (int i = 0; i < n; i++) soft[start + i * step] = line[i];
        };
        for (int k = 0; k < 3; k++) { for (int y = 0; y < sh; y++) box(sw, y * sw, 1); for (int x = 0; x < sw; x++) box(sh, x, sw); }
    }
    template <class F> static Rgb Mix(float x, float y, int w, int h, F at) {
        x = std::clamp(x - .5f, 0.f, w - 1.001f); y = std::clamp(y - .5f, 0.f, h - 1.001f);
        int i = (int)x, j = (int)y; float u = x - i, v = y - j;
        Rgb a = at(i, j), b = at(i + 1, j), c = at(i, j + 1), d = at(i + 1, j + 1);
        auto m = [&](float a, float b, float c, float d) { return (a * (1 - u) + b * u) * (1 - v) + (c * (1 - u) + d * u) * v; };
        return {m(a.r, b.r, c.r, d.r), m(a.g, b.g, c.g, d.g), m(a.b, b.b, c.b, d.b)};
    }
    Rgb Frost(float x, float y) const { return Mix(x / 4, y / 4, sw, sh, [&](int i, int j) { return soft[j * sw + i]; }); }
    Rgb Clear(float x, float y) const { return Mix(x, y, w, h, [&](int i, int j) { auto p = &clear[(j * w + i) * 4]; return Rgb{p[2] / 255.f, p[1] / 255.f, p[0] / 255.f}; }); }
};
st::IRandomAccessStream Bend(Behind const& b, Pane const& p) {
    constexpr float S = 1.7f; // this screen is drawn larger than the desktop
    auto lum = [](Rgb c) { return c.r * .2126f + c.g * .7152f + c.b * .0722f; };
    auto step = [](float a, float b, float x) { x = std::clamp((x - a) / (b - a), 0.f, 1.f); return x * x * (3 - 2 * x); };
    auto lerp = [](float a, float b, float t) { return a + (b - a) * t; };
    auto vivid = [&](Rgb c, float s) { float l = lum(c); return Rgb{std::clamp(lerp(l, c.r, s), 0.f, 1.f), std::clamp(lerp(l, c.g, s), 0.f, 1.f), std::clamp(lerp(l, c.b, s), 0.f, 1.f)}; };
    float hx = p.w / 2.f, hy = p.h / 2.f, r = std::min<float>(p.r, std::min(hx, hy));
    auto edge = [&](float x, float y) { float qx = std::abs(x - hx) - hx + r, qy = std::abs(y - hy) - hy + r; return std::hypot(std::max(qx, 0.f), std::max(qy, 0.f)) + std::min(std::max(qx, qy), 0.f) - r; };
    BITMAPFILEHEADER fh{0x4D42, DWORD(54 + p.w * p.h * 4), 0, 0, 54};
    BITMAPINFOHEADER ih{sizeof ih, p.w, p.h, 1, 32};
    std::vector<uint8_t> out(fh.bfSize);
    memcpy(out.data(), &fh, 14); memcpy(out.data() + 14, &ih, 40);
    for (int y = 0; y < p.h; y++) for (int x = 0; x < p.w; x++) {
        float lx = x + .5f, ly = y + .5f, px = lx + p.x + b.ox, py = ly + p.y + b.oy, d = edge(lx, ly);
        Rgb soft = b.Frost(px, py), c = soft;
        float nx = 0, ny = 1;
        if (d > -22 * S) {
            float gx = edge(lx + S, ly) - edge(lx - S, ly), gy = edge(lx, ly + S) - edge(lx, ly - S), len = std::hypot(gx, gy);
            if (len > 1e-4f) { nx = gx / len; ny = gy / len; }
            float in = std::clamp(-d / (22 * S), 0.f, 1.f), rim = 1 - std::sqrt(std::max(0.f, 1 - (1 - in) * (1 - in)));
            float bend = std::pow(rim, 1.85f) * 24 * S, split = 3 * S * step(-6 * S, 0, d), sharp = std::pow(rim, .8f), qx = px - nx * bend, qy = py - ny * bend;
            auto see = [&](float k) { Rgb f = b.Frost(qx + nx * split * k, qy + ny * split * k), e = b.Clear(qx + nx * split * k, qy + ny * split * k); return Rgb{lerp(f.r, e.r, sharp), lerp(f.g, e.g, sharp), lerp(f.b, e.b, sharp)}; };
            c = {see(1).r, see(0).g, see(-1).b};
        }
        c = vivid(c, 1.35f);
        float hold = lerp(1, .46f, step(.25f, .95f, lum(soft)));
        c.r *= hold; c.g *= hold; c.b *= hold;
        if (d > -6 * S) {
            Rgb round = b.Frost(px + nx * 3 * S, py + ny * 3 * S), v = vivid(round, 1.65f), shine{lerp(1, v.r, .35f), lerp(1, v.g, .35f), lerp(1, v.b, .35f)};
            float light = lum(round), top = 1 - step(-.85f, .2f, ny), on = lerp(.22f, lerp(.78f, 1, top), step(.15f, .85f, std::abs(ny)));
            float line = step(-2 * S, -.5f * S, d), halo = step(-5.5f * S, -.5f * S, d);
            for (float k : {halo * halo * (1 - line) * (.03f + .02f * top + .16f * light) * on, line * (.14f + .04f * top + .52f * light) * on}) c = {lerp(c.r, shine.r, k), lerp(c.g, shine.g, k), lerp(c.b, shine.b, k)};
        }
        auto q = &out[54 + ((p.h - 1 - y) * p.w + x) * 4];
        q[0] = (uint8_t)std::lround(c.b * 255); q[1] = (uint8_t)std::lround(c.g * 255); q[2] = (uint8_t)std::lround(c.r * 255); q[3] = 255;
    }
    st::InMemoryRandomAccessStream mem;
    st::DataWriter w(mem);
    w.WriteBytes(out); w.StoreAsync().get(); w.DetachStream();
    return mem;
}
void MakePanes() { // on a worker thread: those that are wanted and not there yet
    ULONGLONG wall = WallTime(); std::vector<Pane> todo;
    {
        std::lock_guard lock(g_paneLock);
        for (auto& p : g_want) if (wall != g_paneWall || !g_panes.count(p.Key())) todo.push_back(p);
    }
    if (todo.empty()) return;
    ULONGLONG from = GetTickCount64();
    std::map<std::wstring, st::IRandomAccessStream> made;
    { Behind b; for (auto& p : todo) made[p.Key()] = Bend(b, p); }
    Log(L"glass: " + std::to_wstring(made.size()) + L" panes in " + std::to_wstring(GetTickCount64() - from) + L" ms");
    std::lock_guard lock(g_paneLock);
    if (wall != g_paneWall || g_panes.size() > 40) g_panes.clear();
    g_paneWall = wall; g_panes.merge(made); g_paneTurn++;
}

// ---- the panel (only the lock screen's thread touches these). Sizes are those of a 2560x1440 screen
const std::map<std::wstring, const wchar_t*> kIcons = { // Material Symbols
    {L"clear_day", L"F1 M12 5Q11.575 5 11.288 4.713T11 4L11 2Q11 1.575 11.288 1.288T12 1Q12.425 1 12.713 1.288T13 2L13 4Q13 4.425 12.713 4.713T12 5Z M16.95 7.05Q16.675 6.775 16.675 6.363T16.95 5.65L18.35 4.225Q18.65 3.925 19.062 3.925T19.775 4.225Q20.05 4.5 20.05 4.925T19.775 5.625L18.35 7.05Q18.075 7.325 17.65 7.325T16.95 7.05Z M20 13Q19.575 13 19.288 12.713T19 12Q19 11.575 19.288 11.288T20 11L22 11Q22.425 11 22.713 11.288T23 12Q23 12.425 22.713 12.713T22 13L20 13Z M12 23Q11.575 23 11.288 22.713T11 22L11 20Q11 19.575 11.288 19.288T12 19Q12.425 19 12.713 19.288T13 20L13 22Q13 22.425 12.713 22.713T12 23Z M5.65 7.05L4.225 5.65Q3.925 5.35 3.925 4.925T4.225 4.225Q4.5 3.95 4.925 3.95T5.625 4.225L7.05 5.65Q7.325 5.925 7.325 6.35T7.05 7.05Q6.75 7.325 6.35 7.325T5.65 7.05Z M18.35 19.775L16.95 18.35Q16.675 18.05 16.675 17.637T16.95 16.95Q17.225 16.675 17.637 16.675T18.35 16.95L19.775 18.35Q20.075 18.625 20.062 19.05T19.775 19.775Q19.475 20.075 19.05 20.075T18.35 19.775Z M2 13Q1.575 13 1.288 12.713T1 12Q1 11.575 1.288 11.288T2 11L4 11Q4.425 11 4.713 11.288T5 12Q5 12.425 4.713 12.713T4 13L2 13Z M4.225 19.775Q3.95 19.5 3.95 19.075T4.225 18.375L5.65 16.95Q5.925 16.675 6.338 16.675T7.05 16.95Q7.35 17.25 7.35 17.663T7.05 18.375L5.65 19.775Q5.35 20.075 4.925 20.075T4.225 19.775Z M12 18Q9.5 18 7.75 16.25T6 12Q6 9.5 7.75 7.75T12 6Q14.5 6 16.25 7.75T18 12Q18 14.5 16.25 16.25T12 18Z"},
    {L"clear_night", L"F1 M13.1 23Q11 23 9.162 22.2T5.963 20.038Q4.6 18.675 3.8 16.838T3 12.9Q3 9.25 5.325 6.463T11.25 3Q10.8 5.475 11.525 7.838T14.025 11.975Q15.8 13.75 18.163 14.475T23 14.75Q22.35 18.35 19.55 20.675T13.1 23Z"},
    {L"partly_cloudy_day", L"F1 M18.35 19.775L16.95 18.35Q16.675 18.05 16.675 17.637T16.95 16.95Q17.225 16.675 17.637 16.675T18.35 16.95L19.775 18.35Q20.075 18.65 20.075 19.062T19.775 19.775Q19.475 20.075 19.062 20.075T18.35 19.775Z M14.975 17.2Q14.875 15.625 13.838 14.475T11.225 13.05Q10.45 11.7 9.138 10.913T6.25 10Q6.9 8.175 8.475 7.088T12 6Q14.5 6 16.25 7.75T18 12Q18 13.625 17.2 15.013T14.975 17.2Z M20 13Q19.575 13 19.288 12.713T19 12Q19 11.575 19.288 11.288T20 11L22 11Q22.425 11 22.713 11.288T23 12Q23 12.425 22.713 12.713T22 13L20 13Z M5.65 7.05L4.225 5.625Q3.95 5.35 3.95 4.925T4.225 4.225Q4.525 3.925 4.938 3.925T5.65 4.225L7.05 5.65Q7.325 5.95 7.325 6.363T7.05 7.05Q6.775 7.325 6.35 7.325T5.65 7.05Z M16.95 7.05Q16.675 6.775 16.675 6.363T16.95 5.65L18.35 4.225Q18.65 3.925 19.062 3.925T19.775 4.225Q20.05 4.5 20.05 4.925T19.775 5.625L18.35 7.05Q18.075 7.325 17.65 7.325T16.95 7.05Z M12 5Q11.575 5 11.288 4.713T11 4L11 2Q11 1.575 11.288 1.288T12 1Q12.425 1 12.713 1.288T13 2L13 4Q13 4.425 12.713 4.713T12 5Z M6 20Q4.35 20 3.175 18.825T2 16Q2 14.35 3.175 13.175T6 12Q7.2 12 8.213 12.65T9.675 14.425L9.925 15L10.525 15Q11.575 15 12.288 15.725T13 17.5Q13 18.55 12.275 19.275T10.5 20L6 20Z"},
    {L"partly_cloudy_night", L"F1 M14.025 11.975Q15.525 13.475 17.488 14.238T21.575 14.85Q21.85 14.825 22.062 14.925T22.425 15.225Q22.575 15.425 22.625 15.65T22.6 16.125Q21.725 19.15 19.088 21.05T13.325 23Q14.125 22.35 14.562 21.438T15 19.5Q15 17.8 13.938 16.562T11.225 15.075Q10.425 13.65 9.037 12.825T6 12Q5.2 12 4.438 12.2T3 12.8Q3.05 9.525 4.913 7T9.85 3.45Q10.1 3.375 10.338 3.425T10.775 3.625Q10.975 3.775 11.088 3.988T11.175 4.475Q11.05 6.625 11.775 8.537T14.025 11.975Z M6 14Q7.2 14 8.2 14.65T9.675 16.425L9.925 17L10.55 17Q11.6 17 12.3 17.738T13 19.5Q13 20.55 12.275 21.275T10.5 22L6 22Q4.35 22 3.175 20.825T2 18Q2 16.325 3.175 15.163T6 14Z"},
    {L"cloud", L"F1 M6.5 20Q4.225 20 2.613 18.425T1 14.575Q1 12.625 2.175 11.1T5.25 9.15Q5.875 6.85 7.75 5.425T12 4Q14.925 4 16.963 6.038T19 11Q20.725 11.2 21.863 12.488T23 15.5Q23 17.375 21.688 18.688T18.5 20L6.5 20Z"},
    {L"foggy", L"F1 M18 19Q17.575 19 17.288 18.713T17 18Q17 17.575 17.288 17.288T18 17Q18.425 17 18.713 17.288T19 18Q19 18.425 18.713 18.713T18 19Z M7 22Q6.575 22 6.288 21.713T6 21Q6 20.575 6.288 20.288T7 20Q7.425 20 7.713 20.288T8 21Q8 21.425 7.713 21.713T7 22Z M6 19Q5.575 19 5.288 18.713T5 18Q5 17.575 5.288 17.288T6 17L15 17Q15.425 17 15.713 17.288T16 18Q16 18.425 15.713 18.713T15 19L6 19Z M10 22Q9.575 22 9.287 21.713T9 21Q9 20.575 9.287 20.288T10 20L17 20Q17.425 20 17.713 20.288T18 21Q18 21.425 17.713 21.713T17 22L10 22Z M7.5 16Q5.225 16 3.613 14.388T2 10.5Q2 8.425 3.375 6.875T6.775 5.05Q7.575 3.625 8.963 2.812T12 2Q14.25 2 15.913 3.438T17.925 7.025Q19.65 7.175 20.825 8.45T22 11.5Q22 13.375 20.688 14.688T17.5 16L7.5 16Z"},
    {L"rainy", L"F1 M13.95 21.9Q13.575 22.1 13.188 21.963T12.6 21.45L11.1 18.45Q10.9 18.075 11.038 17.688T11.55 17.1Q11.925 16.9 12.312 17.038T12.9 17.55L14.4 20.55Q14.6 20.925 14.463 21.312T13.95 21.9Z M19.95 21.9Q19.575 22.1 19.188 21.963T18.6 21.45L17.1 18.45Q16.9 18.075 17.038 17.688T17.55 17.1Q17.925 16.9 18.312 17.038T18.9 17.55L20.4 20.55Q20.6 20.925 20.463 21.312T19.95 21.9Z M7.95 21.9Q7.575 22.1 7.188 21.963T6.6 21.45L5.1 18.45Q4.9 18.075 5.038 17.688T5.55 17.1Q5.925 16.9 6.312 17.038T6.9 17.55L8.4 20.55Q8.6 20.925 8.463 21.312T7.95 21.9Z M7.5 16Q5.225 16 3.613 14.388T2 10.5Q2 8.425 3.375 6.875T6.775 5.05Q7.575 3.625 8.963 2.812T12 2Q14.25 2 15.913 3.438T17.925 7.025Q19.65 7.175 20.825 8.45T22 11.5Q22 13.375 20.688 14.688T17.5 16L7.5 16Z"},
    {L"weather_snowy", L"F1 M6.5 19Q5.975 19 5.613 18.637T5.25 17.75Q5.25 17.225 5.613 16.863T6.5 16.5Q7.025 16.5 7.388 16.863T7.75 17.75Q7.75 18.275 7.388 18.637T6.5 19Z M9.5 22Q8.975 22 8.613 21.638T8.25 20.75Q8.25 20.225 8.613 19.863T9.5 19.5Q10.025 19.5 10.388 19.863T10.75 20.75Q10.75 21.275 10.388 21.638T9.5 22Z M12.5 19Q11.975 19 11.613 18.637T11.25 17.75Q11.25 17.225 11.613 16.863T12.5 16.5Q13.025 16.5 13.388 16.863T13.75 17.75Q13.75 18.275 13.388 18.637T12.5 19Z M18.5 19Q17.975 19 17.613 18.637T17.25 17.75Q17.25 17.225 17.613 16.863T18.5 16.5Q19.025 16.5 19.388 16.863T19.75 17.75Q19.75 18.275 19.388 18.637T18.5 19Z M15.5 22Q14.975 22 14.613 21.638T14.25 20.75Q14.25 20.225 14.613 19.863T15.5 19.5Q16.025 19.5 16.387 19.863T16.75 20.75Q16.75 21.275 16.387 21.638T15.5 22Z M7.5 15Q5.225 15 3.613 13.388T2 9.5Q2 7.425 3.375 5.875T6.775 4.05Q7.575 2.625 8.963 1.812T12 1Q14.25 1 15.913 2.438T17.925 6.025Q19.65 6.175 20.825 7.45T22 10.5Q22 12.375 20.688 13.688T17.5 15L7.5 15Z"},
    {L"thunderstorm", L"F1 M13 22.35L13.9 21.325L13.05 20.9Q12.625 20.675 12.525 20.2T12.75 19.35L14.5 17.35Q14.625 17.175 14.838 17.088T15.25 17Q15.9 17 16.163 17.575T16 18.65L15.1 19.675L15.95 20.1Q16.375 20.325 16.475 20.8T16.25 21.65L14.5 23.65Q14.375 23.825 14.163 23.913T13.75 24Q13.1 24 12.838 23.425T13 22.35Z M7 22.35L7.9 21.325L7.05 20.9Q6.625 20.675 6.525 20.2T6.75 19.35L8.5 17.35Q8.625 17.175 8.838 17.088T9.25 17Q9.9 17 10.163 17.575T10 18.65L9.1 19.675L9.95 20.1Q10.375 20.325 10.475 20.8T10.25 21.65L8.5 23.65Q8.375 23.825 8.162 23.913T7.75 24Q7.1 24 6.838 23.425T7 22.35Z M7.5 16Q5.225 16 3.613 14.388T2 10.5Q2 8.425 3.375 6.875T6.775 5.05Q7.575 3.625 8.963 2.812T12 2Q14.25 2 15.913 3.438T17.925 7.025Q19.65 7.175 20.825 8.45T22 11.5Q22 13.375 20.688 14.688T17.5 16L7.5 16Z"},
    {L"bedtime", L"F1 M13.1 23q-2.1 0 -3.938 -0.8t-3.2 -2.163Q4.6 18.675 3.8 16.838T3 12.9q0 -3.2 1.8 -5.8t4.825 -3.65q0.55 -0.2 1.025 0.138t0.45 0.913q-0.075 2.125 0.675 4.05t2.25 3.425q1.5 1.5 3.425 2.25t4.05 0.675q0.65 -0.025 0.963 0.438T22.575 16.375q-1.1 3 -3.688 4.812T13.1 23Z"},
    {L"restart_alt", L"F1 M9.825 20.7q-2.575 -0.725 -4.2 -2.838T4 13q0 -1.425 0.475 -2.713t1.35 -2.363q0.275 -0.3 0.675 -0.312t0.725 0.312q0.275 0.275 0.288 0.675T7.25 9.35q-0.6 0.775 -0.925 1.7t-0.325 1.95q0 2.025 1.188 3.613T10.25 18.775q0.325 0.1 0.537 0.375t0.213 0.6q0 0.5 -0.35 0.788t-0.825 0.163ZM14.175 20.7q-0.475 0.125 -0.825 -0.175t-0.35 -0.8q0 -0.3 0.213 -0.575t0.537 -0.375q1.875 -0.6 3.062 -2.175T18 13q0 -2.5 -1.75 -4.25t-4.25 -1.75h-0.075l0.4 0.4q0.275 0.275 0.275 0.7t-0.275 0.7q-0.275 0.275 -0.7 0.275t-0.7 -0.275l-2.1 -2.1q-0.15 -0.15 -0.213 -0.325t-0.062 -0.375q0 -0.2 0.062 -0.375t0.213 -0.325l2.1 -2.1q0.275 -0.275 0.7 -0.275t0.7 0.275q0.275 0.275 0.275 0.7t-0.275 0.7l-0.4 0.4h0.075q3.35 0 5.675 2.325t2.325 5.675q0 2.725 -1.625 4.85T14.175 20.7Z"},
    {L"power_settings_new", L"F1 M11 12v-8q0 -0.425 0.288 -0.713T12 3q0.425 0 0.713 0.288T13 4v8q0 0.425 -0.288 0.713T12 13q-0.425 0 -0.713 -0.288T11 12ZM12 21q-1.85 0 -3.488 -0.713T5.65 18.35q-1.225 -1.225 -1.938 -2.863T3 12q0 -1.725 0.625 -3.275t1.75 -2.8q0.3 -0.35 0.738 -0.363T6.875 5.875q0.275 0.275 0.25 0.688T6.825 7.3q-0.875 0.95 -1.35 2.15t-0.475 2.55q0 2.9 2.05 4.95t4.95 2.05q2.925 0 4.963 -2.05T19 12q0 -1.35 -0.463 -2.55T17.2 7.3q-0.3 -0.325 -0.325 -0.738t0.25 -0.688q0.325 -0.325 0.775 -0.312t0.75 0.363q1.125 1.25 1.738 2.8T21 12q0 1.85 -0.713 3.488t-1.925 2.863q-1.213 1.225 -2.85 1.938T12 21Z"},
};
const wchar_t* kPlayIcon = L"M8 17.175v-10.35q0 -0.425 0.3 -0.713t0.7 -0.288q0.125 0 0.263 0.038T9.525 5.975l8.15 5.175q0.225 0.15 0.338 0.375t0.113 0.475q0 0.25 -0.113 0.475T17.675 12.85L9.525 18.025q-0.125 0.075 -0.263 0.113T9 18.175q-0.4 0 -0.7 -0.288T8 17.175Z";
const wchar_t* kPauseIcon = L"M16 19q-0.825 0 -1.413 -0.588T14 17v-10q0 -0.825 0.588 -1.413T16 5q0.825 0 1.413 0.588T18 7v10q0 0.825 -0.588 1.413T16 19ZM8 19q-0.825 0 -1.413 -0.588T6 17v-10q0 -0.825 0.588 -1.413T8 5q0.825 0 1.413 0.588T10 7v10q0 0.825 -0.588 1.413T8 19Z";
#define LOCK_ICON L"M6 22q-0.825 0 -1.413 -0.588T4 20v-10q0 -0.825 0.588 -1.413T6 8h1v-2q0 -2.075 1.463 -3.538T12 1q2.075 0 3.538 1.463T17 6v2h1q0.825 0 1.413 0.588T20 10v10q0 0.825 -0.588 1.413T18 22H6ZM12 17q0.825 0 1.413 -0.588T14 15q0 -0.825 -0.588 -1.413T12 13q-0.825 0 -1.413 0.588T10 15q0 0.825 0.588 1.413T12 17ZM9 8h6v-2q0 -1.25 -0.875 -2.125t-2.125 -0.875q-1.25 0 -2.125 0.875t-0.875 2.125v2Z"
#define NOTE_ICON L"F1 M10 21q-1.65 0 -2.825 -1.175t-1.175 -2.825q0 -1.65 1.175 -2.825t2.825 -1.175q0.575 0 1.062 0.138T12 13.55v-9.55q0 -0.425 0.288 -0.713T13 3h4q0.425 0 0.713 0.288T18 4v2q0 0.425 -0.288 0.713T17 7H14v10q0 1.65 -1.175 2.825t-2.825 1.175Z"
#define BELL_ICON L"F1 M5 19q-0.425 0 -0.713 -0.288T4 18q0 -0.425 0.288 -0.713T5 17h1v-7q0 -2.075 1.25 -3.688T10.5 4.2v-0.7q0 -0.625 0.438 -1.062T12 2q0.625 0 1.062 0.438T13.5 3.5v0.7q2 0.5 3.25 2.113T18 10v7h1q0.425 0 0.713 0.288T20 18q0 0.425 -0.288 0.713T19 19H5ZM12 22q-0.825 0 -1.413 -0.588T10 20h4q0 0.825 -0.588 1.413T12 22Z"
#define PREV_ICON L"M5.5 17v-10q0 -0.425 0.288 -0.713T6.5 6q0.425 0 0.713 0.288T7.5 7v10q0 0.425 -0.288 0.713T6.5 18q-0.425 0 -0.713 -0.288T5.5 17ZM16.95 16.975L10.75 12.825q-0.225 -0.15 -0.338 -0.363T10.3 12q0 -0.25 0.113 -0.463T10.75 11.175l6.2 -4.15q0.125 -0.1 0.275 -0.125t0.275 -0.025q0.4 0 0.7 0.275t0.3 0.725v8.25q0 0.45 -0.3 0.725t-0.7 0.275q-0.125 0 -0.275 -0.025t-0.275 -0.125Z"
#define NEXT_ICON L"M16.5 17v-10q0 -0.425 0.288 -0.713T17.5 6q0.425 0 0.713 0.288T18.5 7v10q0 0.425 -0.288 0.713T17.5 18q-0.425 0 -0.713 -0.288T16.5 17ZM5.5 16.125v-8.25q0 -0.45 0.3 -0.725t0.7 -0.275q0.125 0 0.275 0.025t0.275 0.125l6.2 4.15q0.225 0.15 0.338 0.363T13.7 12q0 0.25 -0.113 0.463T13.25 12.825L7.05 16.975q-0.125 0.1 -0.275 0.125t-0.275 0.025q-0.4 0 -0.7 -0.275t-0.3 -0.725Z"
#define FONT(w) L"FontFamily='@" w L"'"
#define ICON(size, attrs) L"<Viewbox Width='" size L"' Height='" size L"' IsHitTestVisible='False'><Canvas Width='24' Height='24'><Path " attrs L"/></Canvas></Viewbox>"

// The colour and the rim over a pane's glass. `out`: as far as its own padding
#define GLASS(out, round, tint) L"<Border Grid.RowSpan='9' Grid.ColumnSpan='9' Margin='" out L"' CornerRadius='" round L"' Background='{StaticResource " tint L"}' BorderThickness='2' BorderBrush='{StaticResource rim}' IsHitTestVisible='False'/>"
#define CARD(name) L"<Grid x:Name='" name L"' Width='680' Padding='44' CornerRadius='56' Margin='0,0,0,136' VerticalAlignment='Bottom' IsHitTestVisible='False'>" GLASS(L"-44", L"56", L"sheet") L"<StackPanel>"
#define TAB(name, say) L"<Button x:Name='" name L"' Style='{StaticResource key}' Width='88' Height='88' CornerRadius='44' Background='Transparent' AutomationProperties.Name='" say L"'>"
#define ORDER(name, icon) L"<Button x:Name='" name L"' Style='{StaticResource key}' Width='186' Height='152' CornerRadius='36' Background='Transparent'><StackPanel Spacing='12'>" ICON(L"48", L"x:Name='" name L"Icon' Data='" icon L"' Fill='{StaticResource ink}'") L"<TextBlock x:Name='" name L"Text' " FONT(L"500") L" FontSize='28' HorizontalAlignment='Center' Foreground='{StaticResource ink}'/></StackPanel></Button>"
const wchar_t kMarkup[] =
L"<Grid xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml'><Grid.Resources>"
L"<SolidColorBrush x:Key='ink'/><SolidColorBrush x:Key='dim'/><SolidColorBrush x:Key='accent'/><SolidColorBrush x:Key='label'/><SolidColorBrush x:Key='onaccent'/><SolidColorBrush x:Key='card'/><SolidColorBrush x:Key='soft'/><SolidColorBrush x:Key='faint'/><SolidColorBrush x:Key='sheet'/>"
L"<LinearGradientBrush x:Key='rim' StartPoint='0,0' EndPoint='0,1'><GradientStop Offset='0' Color='#66FFFFFF'/><GradientStop Offset='.14' Color='#22FFFFFF'/><GradientStop Offset='.86' Color='#16FFFFFF'/><GradientStop Offset='1' Color='#3CFFFFFF'/></LinearGradientBrush>"
L"<Style x:Key='key' TargetType='Button'>"
L"<Setter Property='IsTabStop' Value='False'/><Setter Property='AllowFocusOnInteraction' Value='False'/><Setter Property='Height' Value='72'/><Setter Property='Width' Value='72'/>"
L"<Setter Property='CornerRadius' Value='36'/><Setter Property='Background' Value='{StaticResource soft}'/><Setter Property='Foreground' Value='{StaticResource ink}'/>"
L"<Setter Property='Template'><Setter.Value><ControlTemplate TargetType='Button'>"
L"<Grid x:Name='g' Background='{TemplateBinding Background}' CornerRadius='{TemplateBinding CornerRadius}' RenderTransformOrigin='.5,.5'><Grid.RenderTransform><ScaleTransform x:Name='s'/></Grid.RenderTransform>"
L"<VisualStateManager.VisualStateGroups><VisualStateGroup x:Name='CommonStates'>"
L"<VisualState x:Name='Normal'><Storyboard><DoubleAnimation Storyboard.TargetName='over' Storyboard.TargetProperty='Opacity' To='0' Duration='0:0:0.15'/><DoubleAnimation Storyboard.TargetName='s' Storyboard.TargetProperty='ScaleX' To='1' Duration='0:0:0.15'/><DoubleAnimation Storyboard.TargetName='s' Storyboard.TargetProperty='ScaleY' To='1' Duration='0:0:0.15'/></Storyboard></VisualState>"
L"<VisualState x:Name='PointerOver'><Storyboard><DoubleAnimation Storyboard.TargetName='over' Storyboard.TargetProperty='Opacity' To='.14' Duration='0:0:0.15'/><DoubleAnimation Storyboard.TargetName='s' Storyboard.TargetProperty='ScaleX' To='1' Duration='0:0:0.15'/><DoubleAnimation Storyboard.TargetName='s' Storyboard.TargetProperty='ScaleY' To='1' Duration='0:0:0.15'/></Storyboard></VisualState>"
L"<VisualState x:Name='Pressed'><Storyboard><DoubleAnimation Storyboard.TargetName='over' Storyboard.TargetProperty='Opacity' To='.14' Duration='0'/><DoubleAnimation Storyboard.TargetName='s' Storyboard.TargetProperty='ScaleX' To='.95' Duration='0:0:0.08'/><DoubleAnimation Storyboard.TargetName='s' Storyboard.TargetProperty='ScaleY' To='.95' Duration='0:0:0.08'/></Storyboard></VisualState>"
L"</VisualStateGroup></VisualStateManager.VisualStateGroups>"
L"<Rectangle x:Name='over' Fill='White' Opacity='0'/><ContentPresenter HorizontalAlignment='Center' VerticalAlignment='Center' Foreground='{TemplateBinding Foreground}'/></Grid>"
L"</ControlTemplate></Setter.Value></Setter></Style></Grid.Resources>"
L"<Image x:Name='wall' Stretch='UniformToFill' HorizontalAlignment='Center' VerticalAlignment='Center' IsHitTestVisible='False'/>"
L"<Grid x:Name='shade' IsHitTestVisible='False'><Rectangle><Rectangle.Fill><LinearGradientBrush StartPoint='0,0' EndPoint='1,0'><GradientStop Offset='0' Color='#B8040817'/><GradientStop Offset='.62' Color='#00040817'/></LinearGradientBrush></Rectangle.Fill></Rectangle>"
L"<Rectangle><Rectangle.Fill><LinearGradientBrush StartPoint='0,1' EndPoint='0,0'><GradientStop Offset='0' Color='#A0040817'/><GradientStop Offset='.34' Color='#00040817'/></LinearGradientBrush></Rectangle.Fill></Rectangle></Grid>"
L"<Viewbox Stretch='Uniform'><Grid x:Name='stage' Width='2560' Height='1440'>"
L"<Grid x:Name='shut' Width='170' Height='170' CornerRadius='54' IsHitTestVisible='False' HorizontalAlignment='Center' VerticalAlignment='Center'>" GLASS(L"0", L"54", L"card") ICON(L"76", L"Data='" LOCK_ICON L"' Fill='{StaticResource accent}'") L"</Grid>"
L"<Grid x:Name='panel'>"
L"<StackPanel IsHitTestVisible='False' Margin='130,150,0,0'><TextBlock x:Name='clock' " FONT(L"400") L" FontSize='300' LineHeight='240' LineStackingStrategy='BlockLineHeight' CharacterSpacing='-20' Margin='-14,0,0,0' Typography.NumeralAlignment='Tabular' Foreground='{StaticResource ink}'/>"
L"<TextBlock x:Name='date' " FONT(L"500") L" FontSize='40' Margin='0,44,0,0' Foreground='{StaticResource ink}'/></StackPanel>"
L"<Grid x:Name='line' IsHitTestVisible='False' HorizontalAlignment='Left' VerticalAlignment='Bottom' Margin='130,0,0,248'><TextBlock x:Name='now' " FONT(L"650") L" Width='1000' FontSize='52' LineHeight='62' LineStackingStrategy='BlockLineHeight' MaxLines='3' TextWrapping='Wrap' TextTrimming='CharacterEllipsis' Foreground='{StaticResource ink}'/></Grid>"
L"<StackPanel IsHitTestVisible='False' Orientation='Horizontal' Spacing='24' Height='112' HorizontalAlignment='Right' VerticalAlignment='Bottom' Margin='0,0,130,80'><TextBlock Text='Presiona una tecla para entrar' " FONT(L"500") L" FontSize='30' VerticalAlignment='Center' Foreground='{StaticResource ink}'/><Ellipse x:Name='face' Width='76' Height='76'/></StackPanel>"

L"<Grid x:Name='deck' HorizontalAlignment='Left' VerticalAlignment='Bottom' Margin='130,0,0,80'>"
CARD(L"c0") L"<Grid ColumnSpacing='24' Height='150'><Grid.ColumnDefinitions><ColumnDefinition Width='150'/><ColumnDefinition/></Grid.ColumnDefinitions>"
L"<Grid CornerRadius='24' Background='{StaticResource soft}'>" ICON(L"64", L"Data='" NOTE_ICON L"' Fill='{StaticResource dim}'") L"<Image x:Name='cover' Stretch='UniformToFill' HorizontalAlignment='Center' VerticalAlignment='Center'/></Grid>"
L"<StackPanel Grid.Column='1' VerticalAlignment='Center' Spacing='4'><TextBlock x:Name='song' " FONT(L"650") L" FontSize='40' LineHeight='48' LineStackingStrategy='BlockLineHeight' MaxLines='2' TextWrapping='Wrap' TextTrimming='CharacterEllipsis' Foreground='{StaticResource ink}'/><TextBlock x:Name='artist' " FONT(L"500") L" FontSize='28' TextTrimming='CharacterEllipsis' Foreground='{StaticResource dim}'/></StackPanel></Grid>"
L"<Canvas x:Name='lyrics' Width='592' Height='204' Margin='0,30,0,0'><Canvas.Clip><RectangleGeometry Rect='0,0,592,204'/></Canvas.Clip><StackPanel x:Name='lines' Canvas.Top='51' Width='592'/></Canvas>"
L"<Canvas Width='592' Height='28' Margin='0,28,0,0'><Path x:Name='rail' Stroke='{StaticResource soft}' StrokeThickness='7' StrokeStartLineCap='Round' StrokeEndLineCap='Round'/><Path x:Name='wave' Stroke='{StaticResource accent}' StrokeThickness='7' StrokeStartLineCap='Round' StrokeEndLineCap='Round' StrokeLineJoin='Round'/></Canvas>"
L"<StackPanel Orientation='Horizontal' Spacing='20' Margin='0,28,0,0' HorizontalAlignment='Center'>"
L"<Button x:Name='previous' Style='{StaticResource key}' Width='80' Height='80' CornerRadius='40' Background='Transparent' AutomationProperties.Name='Anterior'>" ICON(L"46", L"Data='" PREV_ICON L"' Fill='{StaticResource ink}'") L"</Button>"
L"<Button x:Name='play' Style='{StaticResource key}' Width='80' Height='80' CornerRadius='40' Background='{StaticResource accent}' AutomationProperties.Name='Pausar'><Grid>" ICON(L"46", L"x:Name='pauseIcon' Data='@pause' Fill='{StaticResource onaccent}'") ICON(L"46", L"x:Name='playIcon' Data='@play' Fill='{StaticResource onaccent}'") L"</Grid></Button>"
L"<Button x:Name='next' Style='{StaticResource key}' Width='80' Height='80' CornerRadius='40' Background='Transparent' AutomationProperties.Name='Siguiente'>" ICON(L"46", L"Data='" NEXT_ICON L"' Fill='{StaticResource ink}'") L"</Button>"
L"</StackPanel></StackPanel></Grid>"

CARD(L"c1") L"<TextBlock x:Name='skyWord' " FONT(L"650") L" FontSize='40' Foreground='{StaticResource ink}'/><TextBlock x:Name='range' " FONT(L"500") L" FontSize='28' Margin='0,4,0,0' Foreground='{StaticResource dim}'/><Grid x:Name='hours' Margin='0,36,0,0'/><Grid x:Name='week' Margin='0,36,0,0'/></StackPanel></Grid>"
CARD(L"c2") L"<StackPanel x:Name='apps' Spacing='28'/></StackPanel></Grid>"
CARD(L"c3") L"<TextBlock x:Name='charge' " FONT(L"650") L" FontSize='40' Foreground='{StaticResource ink}'/><TextBlock x:Name='plug' " FONT(L"500") L" FontSize='28' Margin='0,4,0,0' Foreground='{StaticResource dim}'/>"
L"<StackPanel x:Name='orders' Orientation='Horizontal' Spacing='17' Margin='0,36,0,0'>" ORDER(L"suspend", L"@bedtime") ORDER(L"restart", L"@restart_alt") ORDER(L"shutdown", L"@power_settings_new") L"</StackPanel></StackPanel></Grid>"

L"<Grid x:Name='dock' Height='112' CornerRadius='56' HorizontalAlignment='Left' VerticalAlignment='Bottom'>" GLASS(L"0", L"56", L"card") L"<StackPanel Orientation='Horizontal' Spacing='8' Margin='12'>"
TAB(L"t0", L"Música") L"<Grid>" ICON(L"42", L"x:Name='i0' Data='" NOTE_ICON L"' Fill='{StaticResource ink}'") L"<Ellipse x:Name='disc' Width='60' Height='60'/></Grid></Button>"
TAB(L"t1", L"Clima y calendario") ICON(L"42", L"x:Name='i1' Fill='{StaticResource ink}'") L"</Button>"
TAB(L"t2", L"Notificaciones") L"<Grid>" ICON(L"42", L"x:Name='i2' Data='" BELL_ICON L"' Fill='{StaticResource ink}'") L"<Ellipse x:Name='dot' Width='16' Height='16' Margin='0,-2,-4,0' HorizontalAlignment='Right' VerticalAlignment='Top' Fill='{StaticResource accent}'/></Grid></Button>"
TAB(L"t3", L"Energía") ICON(L"42", L"x:Name='i3' Data='@power_settings_new' Fill='{StaticResource ink}'") L"</Button>"
L"</StackPanel></Grid></Grid></Grid></Grid></Viewbox></Grid>";

struct Drawn {
    Grid all{nullptr}, hours{nullptr}, week{nullptr};
    FrameworkElement shut{nullptr}, panel{nullptr}, shade{nullptr}, line{nullptr}, deck{nullptr}, dock{nullptr}, lyrics{nullptr}, orders{nullptr}, playIcon{nullptr}, pauseIcon{nullptr};
    FrameworkElement card[4]{nullptr, nullptr, nullptr, nullptr};
    Button tab[4]{nullptr, nullptr, nullptr, nullptr};
    Shapes::Path icon[4]{nullptr, nullptr, nullptr, nullptr};
    TextBlock clock{nullptr}, date{nullptr}, now{nullptr}, song{nullptr}, artist{nullptr}, skyWord{nullptr}, range{nullptr}, charge{nullptr}, plug{nullptr};
    StackPanel lines{nullptr}, apps{nullptr};
    Image cover{nullptr};
    Shapes::Ellipse disc{nullptr}, dot{nullptr};
    Shapes::Path wave{nullptr}, rail{nullptr};
    std::vector<std::function<void()>> undo; // every handler of ours, taken off before the code goes
    DispatcherTimer wait{nullptr};
    int open = -1, next = -1, fixed = -1; // the card that is open, the one about to be, the one that never closes
    bool pinned = false, has[4]{};
    std::map<std::wstring, std::wstring> glazed; // pane: the glass it shows
    int panes = -1, turn = -1, skyTurn = -1, linesTurn = -1, today = 0, sung = -2, asked = -1;
    double waved = -1;
    bool first = true;
    ULONGLONG opened = 0, sent = 0, wall = 0;
    std::vector<Line> words;
    std::vector<double> tops;
    std::wstring painted, told, plan = L"?", name;
    struct { bool on[4]{true, true, true, true}; int open = -1; std::vector<std::pair<long long, std::wstring>> next; } wish; // vitral-lock.txt
} ui;
bool g_broken = false;

TimeSpan Ms(int n) { return std::chrono::milliseconds(n); }
wc::Visual VisualOf(UIElement const& e) { return Hosting::ElementCompositionPreview::GetElementVisual(e); }
void Fade(UIElement const& e, float to, int ms, int delay = 0) {
    auto v = VisualOf(e);
    auto a = v.Compositor().CreateScalarKeyFrameAnimation();
    a.InsertKeyFrame(1, to); a.Duration(Ms(ms)); a.DelayTime(Ms(delay));
    v.StartAnimation(L"Opacity", a);
}
void Slide(UIElement const& e, float to, int ms, int delay = 0) {
    Hosting::ElementCompositionPreview::SetIsTranslationEnabled(e, true);
    auto v = VisualOf(e);
    auto a = v.Compositor().CreateVector3KeyFrameAnimation();
    a.InsertKeyFrame(1, {0, to, 0}, v.Compositor().CreateCubicBezierEasingFunction({.25f, .1f}, {.1f, 1})); a.Duration(Ms(ms)); a.DelayTime(Ms(delay));
    v.StartAnimation(L"Translation", a);
}
Brush Ink(const wchar_t* key) { return ui.all.Resources().Lookup(box_value(key)).as<Brush>(); }
void Show(UIElement const& e, bool on) { if (auto v = on ? Visibility::Visible : Visibility::Collapsed; e.Visibility() != v) e.Visibility(v); }
template <class T> void Set(T const& t, std::wstring const& s) { if (t.Text() != s) t.Text(s); }

// ---- the cards: a glance with the mouse, and a click keeps one open until the next click
void Calm();
void Turn(int i) { // to that card, or -1: to the one that never closes, if any
    if (i < 0 || !ui.has[i]) i = ui.fixed;
    ui.next = i;
    if (i == ui.open) return;
    ui.open = i;
    Calm();
    for (int j = 0; j < 4; j++) {
        bool on = j == i;
        ui.card[j].IsHitTestVisible(on);
        Fade(ui.card[j], on ? 1 : 0, on ? 250 : 200, on ? 60 : 0); Slide(ui.card[j], on ? 0 : 24, 380);
        ui.tab[j].Background(on ? Ink(L"accent") : SolidColorBrush(Color{0, 0, 0, 0})); ui.icon[j].Fill(Ink(on ? L"onaccent" : L"ink"));
    }
    ui.dot.Fill(Ink(i == 2 ? L"onaccent" : L"accent"));
    Fade(ui.line, i < 0 ? 1 : 0, 300);
}
void Later(int i, int ms) { ui.wait.Stop(); ui.next = i; ui.wait.Interval(Ms(ms)); ui.wait.Start(); }
void Pin(int i) {
    ui.wait.Stop();
    ui.pinned = !(ui.pinned && ui.open == i);
    Turn(ui.pinned ? i : -1);
}
bool Over(in::PointerRoutedEventArgs const& e) { // still on the glass, or in the gap between the two panes
    auto in = [&](FrameworkElement const& f, double below) { auto p = e.GetCurrentPoint(f).Position(); return p.X >= 0 && p.Y >= 0 && p.X < f.ActualWidth() && p.Y < f.ActualHeight() + below; };
    return in(ui.dock, 0) || (ui.open >= 0 && in(ui.card[ui.open], 24));
}

constexpr int kRest = 500, kLock = 350; // the wallpaper with the padlock, then everything else
void Open() { // everything from the start, on the compositor's own clock
    ui.opened = GetTickCount64();
    ui.wait.Stop(); ui.pinned = false; ui.open = -2; Turn(-1);
    VisualOf(ui.shade).Opacity(0); VisualOf(ui.shut).Opacity(1); VisualOf(ui.panel).Opacity(0);
    Slide(ui.panel, 28, 1);
    Fade(ui.shade, 1, 600, kRest); Fade(ui.shut, 0, 250, kRest + kLock);
    Fade(ui.panel, 1, 450, kRest + kLock + 100);
    auto v = VisualOf(ui.panel);
    auto a = v.Compositor().CreateVector3KeyFrameAnimation();
    a.InsertKeyFrame(0, {0, 28, 0}); a.InsertKeyFrame(1, {0, 0, 0}, v.Compositor().CreateCubicBezierEasingFunction({.25f, .1f}, {.1f, 1})); a.Duration(Ms(700)); a.DelayTime(Ms(kRest + kLock + 100));
    v.StartAnimation(L"Translation", a);
}

bool Hex(std::wstring const& s, size_t from, Color& out) {
    size_t at = s.find(L'#', from); unsigned v;
    if (at == std::wstring::npos || swscanf(s.c_str() + at, L"#%6x", &v) != 1) return false;
    out = {255, (uint8_t)(v >> 16), (uint8_t)(v >> 8), (uint8_t)v};
    return true;
}
void Paint(Color seed, Color const* own) { // own: the user's colour for the text
    auto res = ui.all.Resources();
    Animation::Storyboard all;
    auto to = [&](DependencyObject const& o, Color c) {
        if (ui.first) { o.as<SolidColorBrush>().Color(c); return; }
        Animation::ColorAnimation a; a.To(c); a.Duration(DurationHelper::FromTimeSpan(Ms(500))); a.EnableDependentAnimation(true);
        Animation::Storyboard::SetTarget(a, o); Animation::Storyboard::SetTargetProperty(a, L"Color");
        all.Children().Append(a);
    };
    auto brush = [&](const wchar_t* key, Color c) { to(res.Lookup(box_value(key)).as<DependencyObject>(), c); };
    auto ink = [&](double alpha) { Color c = own ? *own : Tone(seed, .9, .03); c.A = (uint8_t)std::lround(alpha * 255); return c; };
    brush(L"ink", ink(1)); brush(L"dim", ink(.78)); brush(L"soft", ink(.16)); brush(L"faint", ink(.08)); brush(L"label", own ? *own : Tone(seed, .765, .16));
    brush(L"accent", Tone(seed, .765, .16)); brush(L"onaccent", Tone(seed, .29, .06)); brush(L"card", Tone(seed, .23, .07, .42));
    brush(L"sheet", Tone(seed, .23, .07, .64));
    if (!ui.first) all.Begin();
}

Imaging::BitmapImage Picture(st::IRandomAccessStream const& s) { Imaging::BitmapImage b; b.SetSourceAsync(s); return b; }

// ---- the cards
Geometry Shape(std::wstring const& d) { return Markup::XamlBindingHelper::ConvertValue(xaml_typename<Geometry>(), box_value(d)).as<Geometry>(); }
TextBlock Text(std::wstring const& text, double size, const wchar_t* weight, const wchar_t* ink) {
    TextBlock t; t.Text(text); t.FontSize(size); t.Foreground(Ink(ink));
    t.FontFamily(FontFamily(g_fonts + weight + L".ttf#Vitral Lock " + weight + L", Segoe UI Variable Display"));
    return t;
}
std::wstring Degrees(double v) { return std::to_wstring(std::lround(v)) + L"°"; }

void Columns(Grid const& g, int n) { g.Children().Clear(); g.ColumnDefinitions().Clear(); for (int i = 0; i < n; i++) g.ColumnDefinitions().Append(ColumnDefinition()); }
void Under(Grid const& g, int i, std::wstring const& head, FrameworkElement const& what) {
    StackPanel s; s.Spacing(8);
    auto t = Text(head, 27, L"500", L"dim"); t.HorizontalAlignment(HorizontalAlignment::Center); what.HorizontalAlignment(HorizontalAlignment::Center);
    s.Children().Append(t); s.Children().Append(what); Grid::SetColumn(s, i); g.Children().Append(s);
}
void DrawSky(Weather const& w, int hour) {
    int c = w.code;
    const wchar_t* icon = !w.known ? L"cloud" : c == 0 ? (w.day ? L"clear_day" : L"clear_night") : c <= 3 ? (w.day ? L"partly_cloudy_day" : L"partly_cloudy_night") : c <= 48 ? L"foggy" : c <= 67 ? L"rainy" : c <= 77 ? L"weather_snowy" : c <= 82 ? L"rainy" : c <= 86 ? L"weather_snowy" : L"thunderstorm";
    const wchar_t* word = L"Tormenta";
    for (auto [upTo, name] : {std::pair{0, L"Despejado"}, {1, L"Casi despejado"}, {2, L"Algo nublado"}, {3, L"Nublado"}, {48, L"Niebla"}, {57, L"Llovizna"}, {67, L"Lluvia"}, {77, L"Nieve"}, {82, L"Chubascos"}, {86, L"Nevadas"}}) if (c <= upTo) { word = name; break; }
    ui.icon[1].Data(Shape(kIcons.at(icon)));
    std::wstring say = word;
    CharLowerBuffW(say.data(), 1);
    Set(ui.skyWord, w.known ? Degrees(w.temp) + L", " + say : w.failed ? L"Clima no disponible" : L"Buscando el clima");
    Set(ui.range, w.known ? L"Máx. " + Degrees(w.max) + L", mín. " + Degrees(w.min) : L"");
    Show(ui.range, w.known); Show(ui.hours, w.known);
    Columns(ui.hours, 6);
    if (w.known) for (int i = 0; i < 6; i++) {
        int h = (hour + i) % 12;
        Under(ui.hours, i, i ? std::to_wstring(h ? h : 12) : L"Ahora", Text(Degrees(w.hours[i]), 32, L"650", L"ink"));
    }
}
int DaysIn(int y, int m) { return m == 2 ? 28 + (y % 4 == 0 && (y % 100 || y % 400 == 0)) : 30 + (m + (m > 7)) % 2; }
void DrawDays(SYSTEMTIME const& t) {
    Columns(ui.week, 7);
    int today = (t.wDayOfWeek + 6) % 7, count = DaysIn(t.wYear, t.wMonth), before = DaysIn(t.wYear, t.wMonth == 1 ? 12 : t.wMonth - 1);
    for (int i = 0; i < 7; i++) {
        int n = t.wDay - today + i;
        Border b; b.Width(60); b.Height(60); b.CornerRadius({30, 30, 30, 30});
        auto d = Text(std::to_wstring(n < 1 ? n + before : n > count ? n - count : n), 28, L"650", i == today ? L"onaccent" : L"ink");
        d.HorizontalAlignment(HorizontalAlignment::Center); d.VerticalAlignment(VerticalAlignment::Center);
        if (i == today) b.Background(Ink(L"accent"));
        b.Child(d);
        Under(ui.week, i, std::wstring(1, L"LMMJVSD"[i]), b);
    }
}
void DrawLines() {
    ui.lines.Children().Clear(); ui.tops.clear(); ui.sung = -2;
    TranslateTransform still; ui.lines.RenderTransform(still);
    double y = 0;
    for (auto& l : ui.words) {
        auto t = Text(l.words.empty() ? L"♪" : l.words, 32, L"650", L"ink");
        t.TextWrapping(TextWrapping::Wrap); t.LineHeight(43); t.LineStackingStrategy(LineStackingStrategy::BlockLineHeight); t.Padding({0, 4, 0, 4}); t.Opacity(0);
        t.Measure({592, 9999});
        ui.tops.push_back(y); y += t.DesiredSize().Height;
        ui.lines.Children().Append(t);
    }
    ui.tops.push_back(y);
}
void Move(Animation::Storyboard const& all, DependencyObject const& what, const wchar_t* prop, double to, int ms) {
    Animation::DoubleAnimation a; a.To(to); a.Duration(DurationHelper::FromTimeSpan(Ms(ms)));
    Animation::CubicEase e; e.EasingMode(Animation::EasingMode::EaseInOut); a.EasingFunction(e);
    Animation::Storyboard::SetTarget(a, what); Animation::Storyboard::SetTargetProperty(a, prop);
    all.Children().Append(a);
}
void Sing(double second) { // the line being sung, lit and in its place
    int at = -1, n = (int)ui.words.size();
    while (at + 1 < n && ui.words[at + 1].at <= second) at++;
    if (at == ui.sung || !n) return;
    int was = ui.sung; ui.sung = at;
    Animation::Storyboard all;
    double from = ui.tops[std::max(at, 0)];
    Move(all, ui.lines.RenderTransform(), L"Y", -from, 550);
    for (int i = 0; i < n; i++) {
        if (std::min(std::abs(i - at), std::abs(i - was)) > 4 && was != -2) continue; // far from both: not seen
        bool cut = 51 + ui.tops[i] - from < 0 || 51 + ui.tops[i + 1] - from > 204; // half a line at the edge
        Move(all, ui.lines.Children().GetAt(i), L"Opacity", cut ? 0 : i == at ? 1 : .5, 400);
    }
    all.Begin();
}
std::wstring Ago(long long at, long long now) {
    long long m = std::max(0ll, now - at) / 60, h = m / 60, d = h / 24;
    return m < 1 ? L"Recién" : h < 1 ? L"Hace " + std::to_wstring(m) + L" min" : d < 1 ? L"Hace " + std::to_wstring(h) + L" h" : L"Hace " + std::to_wstring(d) + (d == 1 ? L" día" : L" días");
}
void DrawApps(std::vector<App> const& all, long long now) {
    ui.apps.Children().Clear();
    for (size_t i = 0; i < std::min<size_t>(all.size(), 6); i++) {
        auto& a = all[i];
        Grid row; row.ColumnSpacing(24);
        for (auto w : {GridLength{68, GridUnitType::Pixel}, GridLength{1, GridUnitType::Star}, GridLength{1, GridUnitType::Auto}}) { ColumnDefinition c; c.Width(w); row.ColumnDefinitions().Append(c); }
        Image pic; pic.Width(68); pic.Height(68);
        if (a.icon.empty() || !Try(L"icon", [&] { pic.Source(Picture(OpenFile(g_dir + a.icon))); })) { // its letter
            Border b; b.Width(68); b.Height(68); b.CornerRadius({34, 34, 34, 34}); b.Background(Ink(L"soft"));
            auto t = Text(a.name.substr(0, 1), 32, L"650", L"ink"); t.HorizontalAlignment(HorizontalAlignment::Center); t.VerticalAlignment(VerticalAlignment::Center); b.Child(t); row.Children().Append(b);
        } else row.Children().Append(pic);
        StackPanel s; s.VerticalAlignment(VerticalAlignment::Center); Grid::SetColumn(s, 1);
        auto name = Text(a.name, 30, L"650", L"ink"); name.TextTrimming(TextTrimming::CharacterEllipsis);
        s.Children().Append(name); if (a.at) s.Children().Append(Text(Ago(a.at, now), 26, L"500", L"dim"));
        auto n = Text(a.count, 30, L"650", L"ink"); n.VerticalAlignment(VerticalAlignment::Center); Grid::SetColumn(n, 2);
        row.Children().Append(s); row.Children().Append(n);
        ui.apps.Children().Append(row);
    }
}

// ---- sleep, restart and shut down. The last two lose what is not saved: the first click only asks
struct Power { const wchar_t *button, *name, *ask, *doing, *icon; const char* order; };
const Power kPower[] = {
    {L"suspend", L"Suspender", nullptr, L"Suspendiendo…", L"bedtime", "suspend"},
    {L"restart", L"Reiniciar", L"¿Reiniciar?", L"Reiniciando…", L"restart_alt", "restart"},
    {L"shutdown", L"Apagar", L"¿Apagar?", L"Apagando…", L"power_settings_new", "shutdown"}};
void Charge() { // the words of the last card
    SYSTEM_POWER_STATUS p{};
    bool has = GetSystemPowerStatus(&p) && p.BatteryLifePercent <= 100 && !(p.BatteryFlag & 128);
    Set(ui.charge, ui.sent ? kPower[ui.asked].doing : has ? L"Batería al " + std::to_wstring(p.BatteryLifePercent) + L"%" : L"Energía");
    Set(ui.plug, ui.sent ? L"" : ui.asked >= 0 ? L"Se pierde lo que no hayas guardado" : p.ACLineStatus == 1 ? L"Conectado" : L"Con batería");
    ui.has[3] = has;
}
void Mark() {
    for (int i = 0; i < 3; i++) {
        bool on = i == ui.asked; std::wstring b = kPower[i].button;
        ui.all.FindName(b).as<Button>().Background(on ? Ink(L"accent") : SolidColorBrush(Color{0, 0, 0, 0}));
        ui.all.FindName(b + L"Icon").as<Shapes::Path>().Fill(Ink(on ? L"onaccent" : L"ink"));
        auto t = ui.all.FindName(b + L"Text").as<TextBlock>(); t.Foreground(Ink(on ? L"onaccent" : L"ink")); t.Text(on && kPower[i].ask ? kPower[i].ask : kPower[i].name);
        Automation::AutomationProperties::SetName(ui.all.FindName(b).as<Button>(), t.Text());
    }
    Charge();
}
void Calm() { if (ui.asked >= 0) { ui.asked = -1; ui.sent = 0; Mark(); } }
void Order(int i) {
    if (ui.sent) return; // another click does not send it again
    bool sure = !kPower[i].ask || ui.asked == i;
    ui.asked = i;
    if (sure) {
        bool ok = WriteText(L"ask\\do", kPower[i].order);
        Log((ok ? L"asked for " : L"FAILED to ask for ") + std::wstring(kPower[i].name));
        if (ok) ui.sent = GetTickCount64(); else ui.asked = -1;
    }
    Mark();
}

void Remove() {
    if (!ui.all) return;
    Try(L"remove", [] {
        ui.wait.Stop();
        for (auto& f : ui.undo) f();
        if (auto up = VisualTreeHelper::GetParent(ui.all).try_as<Panel>()) { uint32_t i; if (up.Children().IndexOf(ui.all, i)) up.Children().RemoveAt(i); }
    });
    ui = {};
}

void Refresh();
void Build(Grid const& root) {
    std::wstring xaml = kMarkup;
    auto put = [&](std::wstring const& k, std::wstring const& v) { for (size_t i = 0; (i = xaml.find(k, i)) != std::wstring::npos; i += v.size()) xaml.replace(i, k.size(), v); };
    for (auto w : {L"400", L"500", L"650"}) put(std::wstring(L"@") + w, g_fonts + w + L".ttf#Vitral Lock " + w + L", Segoe UI Variable Display");
    put(L"@pause", kPauseIcon); put(L"@play", kPlayIcon);
    for (auto& p : kPower) put(std::wstring(L"@") + p.icon, kIcons.at(p.icon));
    ui.all = Markup::XamlReader::Load(xaml).as<Grid>();
    auto get = [](auto& to, std::wstring const& n) { auto o = ui.all.FindName(n); if (!o) throw hresult_error(E_FAIL, L"no element " + n); to = o.as<std::decay_t<decltype(to)>>(); };
    get(ui.hours, L"hours"); get(ui.week, L"week"); get(ui.shut, L"shut"); get(ui.panel, L"panel"); get(ui.shade, L"shade"); get(ui.line, L"line"); get(ui.deck, L"deck"); get(ui.dock, L"dock"); get(ui.lyrics, L"lyrics"); get(ui.orders, L"orders");
    get(ui.playIcon, L"playIcon"); get(ui.pauseIcon, L"pauseIcon"); get(ui.clock, L"clock"); get(ui.date, L"date"); get(ui.now, L"now"); get(ui.song, L"song"); get(ui.artist, L"artist"); get(ui.skyWord, L"skyWord"); get(ui.range, L"range"); get(ui.charge, L"charge"); get(ui.plug, L"plug");
    get(ui.lines, L"lines"); get(ui.apps, L"apps"); get(ui.cover, L"cover"); get(ui.disc, L"disc"); get(ui.dot, L"dot"); get(ui.wave, L"wave"); get(ui.rail, L"rail");
    for (int i = 0; i < 4; i++) { auto n = std::to_wstring(i); get(ui.card[i], L"c" + n); get(ui.tab[i], L"t" + n); get(ui.icon[i], L"i" + n); VisualOf(ui.card[i]).Opacity(0); }
    Try(L"photo", [&] { ImageBrush b; b.ImageSource(Picture(OpenFile(g_dir + L"vitral-face.jpg"))); b.Stretch(Stretch::UniformToFill); ui.all.FindName(L"face").as<Shapes::Ellipse>().Fill(b); });
    ui.name = ReadText(L"vitral-name.txt");
    { TextBlock a, b; a.FontFamily(ui.song.FontFamily()); b.FontFamily(FontFamily(L"Segoe UI Variable Display")); for (auto t : {a, b}) { t.FontSize(100); t.Text(L"Clarity"); t.Measure({9999, 9999}); } if (a.DesiredSize().Width == b.DesiredSize().Width) Log(L"FAILED font: Windows' own is used"); }

    auto click = [](Button const& b, auto f) { auto t = b.Click([f](auto&&, auto&&) { Try(L"click", f); }); ui.undo.push_back([b, t] { b.Click(t); }); };
    for (auto [n, k] : {std::pair{L"previous", kPrevious}, {L"play", kToggle}, {L"next", kNext}}) {
        click(ui.all.FindName(n).as<Button>(), [k = k] {
            if (k == kToggle) {
                { std::lock_guard lock(g_songLock); g_song.at = g_song.Second(); g_song.when = GetTickCount64(); g_song.playing = !g_song.playing; g_hold = g_song.when + 2000; }
                Refresh();
            }
            g_key = k; SetEvent(g_wake);
        });
    }
    auto mouse = [](in::PointerRoutedEventArgs const& e) { return e.Pointer().PointerDeviceType() == winrt::Windows::Devices::Input::PointerDeviceType::Mouse; };
    for (int i = 0; i < 3; i++) {
        auto b = ui.all.FindName(kPower[i].button).as<Button>();
        click(b, [i] { Order(i); });
        auto t = b.PointerExited([mouse](auto&&, auto const& e) { if (mouse(e) && !ui.sent) Try(L"calm", Calm); }); // the question goes with the mouse
        ui.undo.push_back([b, t] { b.PointerExited(t); });
    }
    ui.wait = DispatcherTimer();
    { auto w = ui.wait; auto t = w.Tick([w](auto&&, auto&&) { w.Stop(); Try(L"card", [] { Turn(ui.next); }); }); ui.undo.push_back([w, t] { w.Tick(t); }); }
    for (int i = 0; i < 4; i++) {
        auto b = ui.tab[i];
        click(b, [i] { Pin(i); });
        auto t = b.PointerEntered([mouse, i](auto&&, auto const& e) { if (mouse(e)) Later(i, ui.open < 0 ? 160 : 70); });
        ui.undo.push_back([b, t] { b.PointerEntered(t); });
    }
    auto d = ui.deck;
    auto out = d.PointerExited([mouse](auto&&, auto const& e) { if (mouse(e) && !Over(e)) { if (ui.pinned) ui.wait.Stop(); else Later(-1, 320); } });
    auto in = d.PointerMoved([mouse](auto&&, auto const& e) { if (mouse(e) && ui.next == -1 && ui.open >= 0) { ui.wait.Stop(); ui.next = ui.open; } }); // back before it closed
    auto down = d.PointerPressed([](auto&&, auto const& e) { e.Handled(true); });
    ui.undo.push_back([d, out, in, down] { d.PointerExited(out); d.PointerMoved(in); d.PointerPressed(down); });
    Mark();

    // over every row and column of the lock screen's grid
    Grid::SetRowSpan(ui.all, 99); Grid::SetColumnSpan(ui.all, 99); Canvas::SetZIndex(ui.all, 1000);
    root.Children().Append(ui.all);
}

void DrawWave(Song const& s) { // what has been played as a wave that dies out at both ends, as on the desktop
    double v = s.Now(), end = v * 592 - 12; wchar_t b[64];
    double key = std::round(v * 1184) + (s.playing ? 0 : .25);
    if (key == ui.waved) return;
    ui.waved = key;
    auto soft = [](double t) { t = std::clamp(t, 0., 1.); return t * t * (3 - 2 * t); };
    std::wstring d;
    for (double x = 4; x <= end; x += 4) {
        swprintf_s(b, L"%c%.1f %.2f", d.empty() ? L'M' : L'L', x, 14 + (s.playing ? 6 : 0) * std::sin(x / 45 * 6.2832) * std::min(soft((x - 4) / 63), soft((end - x) / 63)));
        d += b;
    }
    double at = std::clamp(v * 592, 4., 588.);
    swprintf_s(b, L"M%.1f 3V25", at); d += b;
    ui.wave.Data(Shape(d));
    if (at < 570) { swprintf_s(b, L"M%.1f 14H588", at + 14); ui.rail.Data(Shape(b)); }
    Show(ui.rail, at < 570);
}
void Wish(std::wstring const& plan) { // which cards there are, the one that stays open, the next events
    ui.wish = {};
    const wchar_t* names[] = {L"music", L"sky", L"news", L"power"};
    for (size_t i = 0; i < plan.size();) {
        size_t end = std::min(plan.find(L'\n', i), plan.size()); auto l = plan.substr(i, end - i) + L" "; i = end + 1;
        for (int k = 0; k < 4; k++) {
            bool has = l.find(std::wstring(L" ") + names[k] + L" ") != std::wstring::npos;
            if (l.starts_with(L"show ")) ui.wish.on[k] = has; else if (l.starts_with(L"open ") && has) ui.wish.open = k;
        }
        if (size_t a = l.find(L' ', 5); l.starts_with(L"next ") && a != std::wstring::npos) ui.wish.next.push_back({_wtoi64(l.c_str() + 5), l.substr(a + 1, l.size() - a - 2)});
    }
}
std::wstring Event(long long now) { // "Dentista, hoy a las 16:00"
    for (auto& [at, title] : ui.wish.next) if (long long days = at / 86400 - now / 86400; at > now - 300 && days < 2) {
        wchar_t b[48]; int h = at / 3600 % 24; swprintf_s(b, L", %ls a la%ls %d:%02d", days ? L"mañana" : L"hoy", h == 1 ? L"" : L"s", h, int(at / 60 % 60));
        return title + b;
    }
    return L"";
}
void Glaze() { // asks for the glass of every card where it stands, and puts it on when it has been made
    auto stage = ui.all.FindName(L"stage").as<UIElement>();
    std::vector<Pane> want;
    for (auto [name, r] : {std::pair{L"shut", 54}, {L"dock", 56}, {L"c0", 56}, {L"c1", 56}, {L"c2", 56}, {L"c3", 56}}) {
        auto e = ui.all.FindName(name).as<FrameworkElement>();
        if (e.Visibility() != Visibility::Visible || e.ActualWidth() < 1) continue;
        auto at = e.TransformToVisual(stage).TransformPoint({0, 0});
        want.push_back({name, (int)std::lround(at.X), (int)std::lround(at.Y), (int)std::lround(e.ActualWidth()), (int)std::lround(e.ActualHeight()), r});
    }
    std::lock_guard lock(g_paneLock);
    g_want = want;
    if (ui.panes != g_paneTurn) { ui.panes = g_paneTurn; ui.glazed.clear(); }
    for (auto& p : want) {
        auto key = p.Key(); auto it = g_panes.find(key);
        if (it == g_panes.end() || ui.glazed[p.name] == key) continue;
        ui.glazed[p.name] = key;
        ImageBrush b; b.Stretch(Stretch::Fill); b.ImageSource(Picture(it->second.CloneStream()));
        ui.all.FindName(p.name).as<Grid>().Background(b);
    }
}
void Refresh() {
    if (auto at = WallTime(); at && at != ui.wall) {
        ui.wall = at;
        Try(L"wallpaper", [&] { ui.all.FindName(L"wall").as<Image>().Source(Picture(OpenFile(g_dir + L"vitral-wall.jpg"))); });
    }
    SYSTEMTIME t; GetLocalTime(&t);
    wchar_t time[16], date[80];
    swprintf_s(time, L"%d:%02d", t.wHour % 12 ? t.wHour % 12 : 12, t.wMinute);
    GetDateFormatEx(L"es-ES", 0, &t, L"dddd, d 'de' MMMM", date, 80, nullptr);
    CharUpperBuffW(date, 1);
    Set(ui.clock, time); Set(ui.date, date);
    FILETIME f; SystemTimeToFileTime(&t, &f);
    long long local = ((long long)f.dwHighDateTime << 32 | f.dwLowDateTime) / 10000000 - 11644473600ll;
    GetSystemTimeAsFileTime(&f);
    long long world = ((long long)f.dwHighDateTime << 32 | f.dwLowDateTime) / 10000000 - 11644473600ll;

    Song s; { std::lock_guard lock(g_songLock); s = g_song; }
    News news; { std::lock_guard lock(g_newsLock); news = g_news; }
    bool quiet = s.title.empty();
    if (news.plan != ui.plan) { ui.plan = news.plan; Wish(ui.plan); }
    if (int today = t.wYear * 10000 + t.wMonth * 100 + t.wDay; today != ui.today) { ui.today = today; DrawDays(t); }
    if (int turn = news.skyTurn * 24 + t.wHour; turn != ui.skyTurn) { ui.skyTurn = turn; DrawSky(news.sky, t.wHour); }
    if (news.linesTurn != ui.linesTurn) { ui.linesTurn = news.linesTurn; ui.words = news.lines; DrawLines(); }
    if (auto told = std::to_wstring(news.appsTurn) + L" " + std::to_wstring(t.wMinute); told != ui.told) { ui.told = told; DrawApps(news.apps, world); }
    bool words = !quiet && !ui.words.empty();
    Show(ui.lyrics, words);
    if (words) Sing(s.Second() + .3); // it looks four times a second
    if (s.turn != ui.turn || ui.first) {
        ui.turn = s.turn;
        if (!quiet && s.cover) { auto p = Picture(s.cover.CloneStream()); ui.cover.Source(p); ImageBrush b; b.Stretch(Stretch::UniformToFill); b.ImageSource(p); ui.disc.Fill(b); }
        else { ui.cover.Source(nullptr); ui.disc.Fill(nullptr); }
    }
    Color seed = quiet ? g_wallSeed : s.seed, text; // only until Vitral Shell has told the desktop's
    if (std::wstring key = news.look.empty() ? std::to_wstring(seed.R << 16 | seed.G << 8 | seed.B) : news.look; key != ui.painted) {
        ui.painted = key;
        Hex(news.look, 0, seed);
        Paint(seed, news.look.size() > 1 && Hex(news.look, 1, text) ? &text : nullptr);
    }
    if (!quiet) {
        Set(ui.song, s.title); Set(ui.artist, s.artist);
        ui.playIcon.Opacity(s.playing ? 0 : 1); ui.pauseIcon.Opacity(s.playing ? 1 : 0);
        Automation::AutomationProperties::SetName(ui.all.FindName(L"play").as<Button>(), s.playing ? L"Pausar" : L"Reproducir");
        DrawWave(s);
    }

    // one line over the wallpaper: what is being sung, or the song, or the next event, or a greeting
    auto event = Event(local);
    std::wstring say = words ? (ui.sung < 0 || ui.words[ui.sung].words.empty() ? L"♪" : ui.words[ui.sung].words) : !quiet && s.playing ? s.title + (s.artist.empty() ? L"" : L", " + s.artist) : !event.empty() ? event
        : (t.wHour < 6 || t.wHour >= 20 ? L"Buenas noches" : t.wHour < 12 ? L"Buenos días" : L"Buenas tardes") + (ui.name.empty() ? L"" : L", " + ui.name);
    if (say != ui.now.Text()) { ui.now.Text(say); if (!ui.first) { VisualOf(ui.now).Opacity(0); Fade(ui.now, 1, 300); } }

    if (ui.sent && GetTickCount64() - ui.sent > 10000) Calm();
    Charge();
    Show(ui.orders, news.helper);
    bool has[] = {!quiet, true, !news.apps.empty(), ui.has[3] || news.helper};
    for (int i = 0; i < 4; i++) { ui.has[i] = has[i] && ui.wish.on[i]; Show(ui.tab[i], ui.has[i]); Show(ui.card[i], ui.has[i]); }
    Show(ui.dock, ui.has[0] || ui.has[1] || ui.has[2] || ui.has[3]);
    int fixed = ui.wish.open >= 0 && ui.has[ui.wish.open] ? ui.wish.open : -1;
    bool other = std::exchange(ui.fixed, fixed) != fixed;
    if (ui.first) { ui.first = false; ui.all.UpdateLayout(); Open(); }
    else if ((other && !ui.pinned) || (ui.open >= 0 && !ui.has[ui.open])) { ui.pinned = false; Turn(-1); }
    Glaze();
}

#ifndef VITRAL_PREVIEW
// ---- getting onto the lock screen's thread, and off it
Grid FindRoot(DependencyObject const& o, int d = 0) {
    if (!o || d > 40) return nullptr;
    if (auto g = o.try_as<Grid>(); g && g.Name() == L"LockRootGrid") return g;
    for (int i = 0, n = VisualTreeHelper::GetChildrenCount(o); i < n; i++) if (auto g = FindRoot(VisualTreeHelper::GetChild(o, i), d + 1)) return g;
    return nullptr;
}
ULONGLONG g_last = 0;
bool g_shown = false;
void Tick() {
    ULONGLONG now = GetTickCount64(), gap = now - g_last;
    if (gap < 200 || g_broken) return;
    g_last = now;
    auto w = Window::Current();
    bool shown = w && w.Visible(), again = shown && (!g_shown || gap > 3000); // it sleeps while unlocked, without saying it was hidden
    if (shown != g_shown || again) Log(shown ? L"shown, asleep before it for " + std::to_wstring(gap) + L" ms" : L"hidden");
    g_shown = shown;
    if (!shown || !w.Content()) return;
    if (!ui.all || !VisualTreeHelper::GetParent(ui.all)) {
        Remove();
        auto root = FindRoot(w.Content());
        if (!root || root.ActualWidth() < 1) return;
        if (!Try(L"build", [&] { Build(root); Refresh(); })) { g_broken = true; Remove(); return; } // Windows' own screen stays
        Log(L"OK drawn in " + std::to_wstring(GetTickCount64() - now) + L" ms");
        return;
    }
    if (again) Open();
    Refresh();
}
HANDLE g_worker = nullptr, g_net = nullptr;
std::atomic<HWND> g_window{nullptr};
std::atomic<HHOOK> g_hook{nullptr};
UINT g_leave = 0;
LRESULT CALLBACK OnMessage(int code, WPARAM w, LPARAM l) {
    if (code == HC_ACTION) {
        Try(L"tick", Tick);
    }
    return CallNextHookEx(nullptr, code, w, l);
}
LRESULT CALLBACK OnLeave(int code, WPARAM w, LPARAM l) {
    if (code == HC_ACTION && ((CWPSTRUCT*)l)->message == g_leave) {
        if (HHOOK h = g_hook.exchange(nullptr)) UnhookWindowsHookEx(h);
        Remove();
    }
    return CallNextHookEx(nullptr, code, w, l);
}
HWND FindWindowHere() {
    HWND found = nullptr;
    EnumWindows([](HWND h, LPARAM out) -> BOOL {
        DWORD pid; wchar_t c[64];
        if (GetWindowThreadProcessId(h, &pid) && pid == GetCurrentProcessId() && GetClassNameW(h, c, 64) && !wcscmp(c, L"Windows.UI.Core.CoreWindow")) { *(HWND*)out = h; return FALSE; }
        return TRUE;
    }, (LPARAM)&found);
    return found;
}
DWORD WINAPI Work(void*) {
    init_apartment();
    Log(L"---- inside LockApp " + std::to_wstring(GetCurrentProcessId()));
    ULONGLONG wall = 0;
    HANDLE both[] = {g_stop, g_wake};
    for (int i = 0;; i++) {
        if (auto at = WallTime(); at && at != wall) { wall = at; Try(L"wallpaper colour", [] { g_wallSeed = SeedOf(OpenFile(g_dir + L"vitral-wall.jpg"), true); }); }
        if ((i % 4 == 0 || g_key) && !Try(L"song", ReadSong)) { g_media = nullptr; g_key = kNone; }
        Try(L"glass", MakePanes);
        HWND h = g_window;
        if (!h || !IsWindow(h)) {
            g_window = h = FindWindowHere();
            if (h) { g_hook = SetWindowsHookExW(WH_GETMESSAGE, OnMessage, nullptr, GetWindowThreadProcessId(h, nullptr)); if (!g_hook.load()) Log(L"FAILED hook"); }
        }
        if (h) PostMessageW(h, WM_NULL, 0, 0);
        if (WaitForMultipleObjects(2, both, FALSE, 250) == WAIT_OBJECT_0) break;
    }
    g_media = nullptr;
    { std::lock_guard lock(g_songLock); g_song = {}; }
    uninit_apartment();
    return 0;
}

BOOL Wh_ModInit() {
    wchar_t home[MAX_PATH];
    GetEnvironmentVariableW(L"USERPROFILE", home, MAX_PATH);
    g_dir = std::wstring(home) + L"\\AppData\\Local\\Packages\\Microsoft.LockApp_cw5n1h2txyewy\\LocalState\\";
    g_fonts = L"ms-appdata:///local/vitral-";
    g_leave = RegisterWindowMessageW(L"VitralLockLeave");
    g_stop = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    g_wake = CreateEventW(nullptr, FALSE, FALSE, nullptr);
    g_worker = CreateThread(nullptr, 0, Work, nullptr, 0, nullptr);
    g_net = CreateThread(nullptr, 0, Net, nullptr, 0, nullptr);
    return g_worker && g_net;
}
void Wh_ModUninit() {
    SetEvent(g_stop);
    WaitForSingleObject(g_worker, INFINITE);
    WaitForSingleObject(g_net, INFINITE);
    HWND h = g_window;
    if (h && IsWindow(h)) { // everything of ours goes before the code does
        HHOOK hook = SetWindowsHookExW(WH_CALLWNDPROC, OnLeave, nullptr, GetWindowThreadProcessId(h, nullptr));
        SendMessageW(h, g_leave, 0, 0);
        if (hook) UnhookWindowsHookEx(hook);
    }
    CloseHandle(g_worker); CloseHandle(g_net); CloseHandle(g_stop); CloseHandle(g_wake);
}
#endif
