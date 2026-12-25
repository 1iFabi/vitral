// ==WindhawkMod==
// @id              vitral-lock
// @name            Vitral Lock
// @description     Pantalla de bloqueo de Vitral: un candado de vidrio que se abre en un panel con la hora, tu foto, la música y su letra, el clima, tus notificaciones y los botones de apagado
// @version         0.6
// @author          iFabi
// @include         LockApp.exe
// @architecture    x86-64
// @compilerOptions -lole32 -loleaut32 -lruntimeobject -lshcore -lwinhttp
// ==/WindhawkMod==

// Draws over the first page of the lock screen (LockApp.exe) and never enters the PIN screen (LogonUI.exe).
// Only the music card, the power buttons and their question take clicks: anywhere else they reach Windows, which opens the PIN.
// It asks open-meteo.com for the weather of the place in vitral-place.txt and lrclib.net for the lyrics, with the artist, title and length.
// Its colour is the one the desktop has at that moment: the cover's, or the user's own when that switch of Vitral is off.
// That colour, the notifications and the power come through Vitral Glass (glass/src/lock.rs); without it the last two are not shown.
// Its files (lock/make.py) and its log are in LockApp's own folder, LocalState. lock/preview.cpp draws the same in a window.

#include <windows.h>
#undef GetCurrentTime
#include <shcore.h>
#include <winhttp.h>
#include <algorithm>
#include <atomic>
#include <cmath>
#include <map>
#include <mutex>
#include <string>
#include <vector>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.Foundation.Numerics.h>
#include <winrt/Windows.Data.Json.h>
#include <winrt/Windows.Graphics.Imaging.h>
#include <winrt/Windows.Media.Control.h>
#include <winrt/Windows.Storage.Streams.h>
#include <winrt/Windows.UI.h>
#include <winrt/Windows.UI.Composition.h>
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

// ---- colour: the rules of src/cover-color.js and src/common.css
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
struct App { std::wstring name, count, icon; };
struct News {
    Weather sky; int skyTurn = 0;
    std::vector<Line> lines; int linesTurn = 0;
    std::vector<App> apps; int appsTurn = 0;
    bool helper = false; // Vitral Glass answers
    std::wstring look; // "#main colour #text colour", the second only when the user chose one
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
// The rules of src/lyrics.js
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
        if (b < end) out.push_back({t.substr(i, a - i), t.substr(a + 1, b - a - 1), t.substr(b + 1, end - b - 1)});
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
    { auto look = ReadText(L"vitral-color.txt"); std::lock_guard lock(g_newsLock); g_news.look = look; }
    do {
        ULONGLONG now = GetTickCount64();
        { // what Vitral Glass answered to the last beat
            WIN32_FILE_ATTRIBUTE_DATA d; FILETIME t; GetSystemTimeAsFileTime(&t);
            auto n = [](FILETIME f) { return (ULONGLONG)f.dwHighDateTime << 32 | f.dwLowDateTime; };
            bool helper = GetFileAttributesExW((g_dir + L"vitral-notes.txt").c_str(), GetFileExInfoStandard, &d) && n(t) - n(d.ftLastWriteTime) < 80000000ull;
            auto apps = helper ? ReadApps() : std::vector<App>();
            auto look = ReadText(L"vitral-color.txt");
            bool same = std::equal(apps.begin(), apps.end(), had.begin(), had.end(), [](auto& a, auto& b) { return a.name == b.name && a.count == b.count && a.icon == b.icon; });
            std::lock_guard lock(g_newsLock);
            g_news.helper = helper;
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
    {L"battery_0_bar", L"F1 M8 22q-0.425 0 -0.713 -0.288T7 21v-16q0 -0.425 0.288 -0.713T8 4h2v-1q0 -0.425 0.288 -0.713T11 2h2q0.425 0 0.713 0.288T14 3v1h2q0.425 0 0.713 0.288T17 5v16q0 0.425 -0.288 0.713T16 22H8ZM9 20h6v-14H9v14Z"},
    {L"battery_1_bar", L"F1 M8 22q-0.425 0 -0.713 -0.288T7 21v-16q0 -0.425 0.288 -0.713T8 4h2v-1q0 -0.425 0.288 -0.713T11 2h2q0.425 0 0.713 0.288T14 3v1h2q0.425 0 0.713 0.288T17 5v16q0 0.425 -0.288 0.713T16 22H8ZM9 18h6v-12H9v12Z"},
    {L"battery_2_bar", L"F1 M8 22q-0.425 0 -0.713 -0.288T7 21v-16q0 -0.425 0.288 -0.713T8 4h2v-1q0 -0.425 0.288 -0.713T11 2h2q0.425 0 0.713 0.288T14 3v1h2q0.425 0 0.713 0.288T17 5v16q0 0.425 -0.288 0.713T16 22H8ZM9 16h6v-10H9v10Z"},
    {L"battery_3_bar", L"F1 M8 22q-0.425 0 -0.713 -0.288T7 21v-16q0 -0.425 0.288 -0.713T8 4h2v-1q0 -0.425 0.288 -0.713T11 2h2q0.425 0 0.713 0.288T14 3v1h2q0.425 0 0.713 0.288T17 5v16q0 0.425 -0.288 0.713T16 22H8ZM9 14h6v-8H9v8Z"},
    {L"battery_4_bar", L"F1 M9 12h6v-6H9v6ZM8 22q-0.425 0 -0.713 -0.288T7 21v-16q0 -0.425 0.288 -0.713T8 4h2v-1q0 -0.425 0.288 -0.713T11 2h2q0.425 0 0.713 0.288T14 3v1h2q0.425 0 0.713 0.288T17 5v16q0 0.425 -0.288 0.713T16 22H8Z"},
    {L"battery_5_bar", L"F1 M8 22q-0.425 0 -0.713 -0.288T7 21v-16q0 -0.425 0.288 -0.713T8 4h2v-1q0 -0.425 0.288 -0.713T11 2h2q0.425 0 0.713 0.288T14 3v1h2q0.425 0 0.713 0.288T17 5v16q0 0.425 -0.288 0.713T16 22H8ZM9 10h6v-4H9v4Z"},
    {L"battery_6_bar", L"F1 M8 22q-0.425 0 -0.713 -0.288T7 21v-16q0 -0.425 0.288 -0.713T8 4h2v-1q0 -0.425 0.288 -0.713T11 2h2q0.425 0 0.713 0.288T14 3v1h2q0.425 0 0.713 0.288T17 5v16q0 0.425 -0.288 0.713T16 22H8ZM9 8h6v-2H9v2Z"},
    {L"battery_full", L"F1 M8 22q-0.425 0 -0.713 -0.288T7 21v-16q0 -0.425 0.288 -0.713T8 4h2v-1q0 -0.425 0.288 -0.713T11 2h2q0.425 0 0.713 0.288T14 3v1h2q0.425 0 0.713 0.288T17 5v16q0 0.425 -0.288 0.713T16 22H8Z"},
    {L"battery_charging_full", L"F1 M16.5 19h-1.55q-0.3 0 -0.438 -0.263T14.55 18.225l2.5 -3.575q0.125 -0.15 0.288 -0.1t0.163 0.25v2.2h1.55q0.3 0 0.438 0.263T19.45 17.775L16.95 21.35q-0.125 0.15 -0.288 0.1t-0.163 -0.25v-2.2ZM8 22q-0.425 0 -0.713 -0.288T7 21v-16q0 -0.425 0.288 -0.713T8 4h2v-1q0 -0.425 0.288 -0.713T11 2h2q0.425 0 0.713 0.288T14 3v1h2q0.425 0 0.713 0.288T17 5v6.325q0 0.275 -0.2 0.475t-0.475 0.25q-1.05 0.125 -1.95 0.562T12.775 13.75q-0.8 0.8 -1.288 1.888T11 18q0 0.75 0.175 1.45t0.525 1.35q0.2 0.425 0 0.812T11.075 22H8Z"},
};
#define COOKIE L"M99.19 50.00C98.95 50.71 98.64 51.42 98.30 52.11C97.96 52.80 97.49 53.46 97.14 54.12C96.80 54.79 96.48 55.43 96.22 56.09C95.96 56.74 95.77 57.38 95.61 58.04C95.44 58.70 95.33 59.36 95.25 60.03C95.18 60.71 95.14 61.39 95.16 62.10C95.17 62.81 95.26 63.54 95.36 64.30C95.46 65.06 95.68 65.87 95.76 66.66C95.85 67.44 95.89 68.23 95.86 69.00C95.84 69.77 95.75 70.53 95.61 71.27C95.48 72.01 95.29 72.75 95.05 73.45C94.81 74.16 94.52 74.85 94.19 75.51C93.86 76.17 93.47 76.82 93.05 77.43C92.63 78.03 92.16 78.62 91.65 79.16C91.14 79.71 90.59 80.22 90.00 80.70C89.42 81.17 88.79 81.61 88.13 82.00C87.47 82.39 86.76 82.72 86.04 83.03C85.32 83.33 84.52 83.53 83.83 83.83C83.13 84.12 82.49 84.43 81.87 84.78C81.26 85.14 80.70 85.52 80.15 85.94C79.61 86.35 79.10 86.80 78.61 87.29C78.12 87.78 77.66 88.29 77.22 88.88C76.78 89.46 76.40 90.12 75.98 90.78C75.57 91.44 75.19 92.20 74.74 92.85C74.28 93.49 73.78 94.10 73.24 94.65C72.71 95.21 72.14 95.72 71.54 96.19C70.94 96.65 70.30 97.07 69.65 97.44C69.00 97.81 68.31 98.13 67.62 98.40C66.92 98.68 66.20 98.90 65.47 99.07C64.74 99.24 63.99 99.36 63.24 99.42C62.49 99.49 61.73 99.50 60.96 99.45C60.20 99.41 59.43 99.30 58.67 99.14C57.90 98.98 57.13 98.72 56.38 98.48C55.63 98.24 54.89 97.90 54.17 97.70C53.45 97.50 52.76 97.37 52.06 97.27C51.37 97.18 50.69 97.14 50.00 97.14C49.31 97.14 48.63 97.18 47.94 97.27C47.24 97.37 46.55 97.50 45.83 97.70C45.11 97.90 44.37 98.24 43.62 98.48C42.87 98.72 42.10 98.98 41.33 99.14C40.57 99.30 39.80 99.41 39.04 99.45C38.27 99.50 37.51 99.49 36.76 99.42C36.01 99.36 35.26 99.24 34.53 99.07C33.80 98.90 33.08 98.68 32.38 98.40C31.69 98.13 31.00 97.81 30.35 97.44C29.70 97.07 29.06 96.65 28.46 96.19C27.86 95.72 27.29 95.21 26.76 94.65C26.22 94.10 25.72 93.49 25.26 92.85C24.81 92.20 24.43 91.44 24.02 90.78C23.60 90.12 23.22 89.46 22.78 88.88C22.34 88.29 21.88 87.78 21.39 87.29C20.90 86.80 20.39 86.35 19.85 85.94C19.30 85.52 18.74 85.14 18.13 84.78C17.51 84.43 16.87 84.12 16.17 83.83C15.48 83.53 14.68 83.33 13.96 83.03C13.24 82.72 12.53 82.39 11.87 82.00C11.21 81.61 10.58 81.17 10.00 80.70C9.41 80.22 8.86 79.71 8.35 79.16C7.84 78.62 7.37 78.03 6.95 77.43C6.53 76.82 6.14 76.17 5.81 75.51C5.48 74.85 5.19 74.16 4.95 73.45C4.71 72.75 4.52 72.01 4.39 71.27C4.25 70.53 4.16 69.77 4.14 69.00C4.11 68.23 4.15 67.44 4.24 66.66C4.32 65.87 4.54 65.06 4.64 64.30C4.74 63.54 4.83 62.81 4.84 62.10C4.86 61.39 4.82 60.71 4.75 60.03C4.67 59.36 4.56 58.70 4.39 58.04C4.23 57.38 4.04 56.74 3.78 56.09C3.52 55.43 3.20 54.79 2.86 54.12C2.51 53.46 2.04 52.80 1.70 52.11C1.36 51.42 1.05 50.71 0.81 50.00C0.57 49.29 0.39 48.56 0.25 47.83C0.12 47.10 0.04 46.36 0.01 45.63C-0.02 44.89 0.01 44.16 0.08 43.43C0.15 42.70 0.28 41.97 0.45 41.26C0.63 40.55 0.85 39.85 1.13 39.17C1.40 38.48 1.72 37.81 2.09 37.16C2.46 36.52 2.88 35.89 3.35 35.29C3.82 34.70 4.35 34.13 4.91 33.59C5.47 33.05 6.15 32.58 6.71 32.07C7.27 31.56 7.79 31.06 8.26 30.54C8.73 30.01 9.13 29.48 9.51 28.92C9.88 28.37 10.21 27.80 10.51 27.20C10.81 26.61 11.08 26.00 11.30 25.35C11.53 24.70 11.71 24.02 11.87 23.30C12.03 22.58 12.09 21.78 12.26 21.04C12.43 20.30 12.64 19.57 12.90 18.87C13.16 18.17 13.47 17.50 13.83 16.85C14.18 16.21 14.57 15.59 15.01 15.01C15.44 14.42 15.92 13.87 16.42 13.36C16.93 12.84 17.47 12.36 18.05 11.92C18.62 11.48 19.23 11.08 19.86 10.72C20.49 10.36 21.15 10.04 21.83 9.77C22.51 9.50 23.22 9.27 23.94 9.10C24.66 8.92 25.41 8.80 26.17 8.73C26.93 8.66 27.74 8.70 28.49 8.68C29.24 8.65 29.98 8.66 30.68 8.58C31.38 8.50 32.04 8.37 32.69 8.21C33.34 8.05 33.96 7.85 34.57 7.61C35.19 7.37 35.78 7.10 36.37 6.77C36.96 6.45 37.54 6.09 38.12 5.66C38.70 5.24 39.26 4.69 39.85 4.23C40.45 3.77 41.06 3.29 41.69 2.89C42.33 2.49 42.99 2.15 43.66 1.85C44.33 1.55 45.03 1.31 45.72 1.11C46.42 0.91 47.13 0.77 47.85 0.67C48.56 0.57 49.28 0.52 50.00 0.52C50.72 0.52 51.44 0.57 52.15 0.67C52.87 0.77 53.58 0.91 54.28 1.11C54.97 1.31 55.67 1.55 56.34 1.85C57.01 2.15 57.67 2.49 58.31 2.89C58.94 3.29 59.55 3.77 60.15 4.23C60.74 4.69 61.30 5.24 61.88 5.66C62.46 6.09 63.04 6.45 63.63 6.77C64.22 7.10 64.81 7.37 65.43 7.61C66.04 7.85 66.66 8.05 67.31 8.21C67.96 8.37 68.62 8.50 69.32 8.58C70.02 8.66 70.76 8.65 71.51 8.68C72.26 8.70 73.07 8.66 73.83 8.73C74.59 8.80 75.34 8.92 76.06 9.10C76.78 9.27 77.49 9.50 78.17 9.77C78.85 10.04 79.51 10.36 80.14 10.72C80.77 11.08 81.38 11.48 81.95 11.92C82.53 12.36 83.07 12.84 83.58 13.36C84.08 13.87 84.56 14.42 84.99 15.01C85.43 15.59 85.82 16.21 86.17 16.85C86.53 17.50 86.84 18.17 87.10 18.87C87.36 19.57 87.57 20.30 87.74 21.04C87.91 21.78 87.97 22.58 88.13 23.30C88.29 24.02 88.47 24.70 88.70 25.35C88.92 26.00 89.19 26.61 89.49 27.20C89.79 27.80 90.12 28.37 90.49 28.92C90.87 29.48 91.27 30.01 91.74 30.54C92.21 31.06 92.73 31.56 93.29 32.07C93.85 32.58 94.53 33.05 95.09 33.59C95.65 34.13 96.18 34.70 96.65 35.29C97.12 35.89 97.54 36.52 97.91 37.16C98.28 37.81 98.60 38.48 98.87 39.17C99.15 39.85 99.37 40.55 99.55 41.26C99.72 41.97 99.85 42.70 99.92 43.43C99.99 44.16 100.02 44.89 99.99 45.63C99.96 46.36 99.88 47.10 99.75 47.83C99.61 48.56 99.43 49.29 99.19 50.00Z"
constexpr double kRing = 318.52, kRingWidth = 2.2; // the length of COOKIE
constexpr float kTall = 1070, kWide = 1900, kShut = 170;
const wchar_t* kPlayIcon = L"M8 17.175v-10.35q0 -0.425 0.3 -0.713t0.7 -0.288q0.125 0 0.263 0.038T9.525 5.975l8.15 5.175q0.225 0.15 0.338 0.375t0.113 0.475q0 0.25 -0.113 0.475T17.675 12.85L9.525 18.025q-0.125 0.075 -0.263 0.113T9 18.175q-0.4 0 -0.7 -0.288T8 17.175Z";
const wchar_t* kPauseIcon = L"M16 19q-0.825 0 -1.413 -0.588T14 17v-10q0 -0.825 0.588 -1.413T16 5q0.825 0 1.413 0.588T18 7v10q0 0.825 -0.588 1.413T16 19ZM8 19q-0.825 0 -1.413 -0.588T6 17v-10q0 -0.825 0.588 -1.413T8 5q0.825 0 1.413 0.588T10 7v10q0 0.825 -0.588 1.413T8 19Z";
#define LOCK_ICON L"M6 22q-0.825 0 -1.413 -0.588T4 20v-10q0 -0.825 0.588 -1.413T6 8h1v-2q0 -2.075 1.463 -3.538T12 1q2.075 0 3.538 1.463T17 6v2h1q0.825 0 1.413 0.588T20 10v10q0 0.825 -0.588 1.413T18 22H6ZM12 17q0.825 0 1.413 -0.588T14 15q0 -0.825 -0.588 -1.413T12 13q-0.825 0 -1.413 0.588T10 15q0 0.825 0.588 1.413T12 17ZM9 8h6v-2q0 -1.25 -0.875 -2.125t-2.125 -0.875q-1.25 0 -2.125 0.875t-0.875 2.125v2Z"
#define PREV_ICON L"M5.5 17v-10q0 -0.425 0.288 -0.713T6.5 6q0.425 0 0.713 0.288T7.5 7v10q0 0.425 -0.288 0.713T6.5 18q-0.425 0 -0.713 -0.288T5.5 17ZM16.95 16.975L10.75 12.825q-0.225 -0.15 -0.338 -0.363T10.3 12q0 -0.25 0.113 -0.463T10.75 11.175l6.2 -4.15q0.125 -0.1 0.275 -0.125t0.275 -0.025q0.4 0 0.7 0.275t0.3 0.725v8.25q0 0.45 -0.3 0.725t-0.7 0.275q-0.125 0 -0.275 -0.025t-0.275 -0.125Z"
#define NEXT_ICON L"M16.5 17v-10q0 -0.425 0.288 -0.713T17.5 6q0.425 0 0.713 0.288T18.5 7v10q0 0.425 -0.288 0.713T17.5 18q-0.425 0 -0.713 -0.288T16.5 17ZM5.5 16.125v-8.25q0 -0.45 0.3 -0.725t0.7 -0.275q0.125 0 0.275 0.025t0.275 0.125l6.2 4.15q0.225 0.15 0.338 0.363T13.7 12q0 0.25 -0.113 0.463T13.25 12.825L7.05 16.975q-0.125 0.1 -0.275 0.125t-0.275 0.025q-0.4 0 -0.7 -0.275t-0.3 -0.725Z"
#define FONT(w) L"FontFamily='@" w L"'"
#define RING L"<Path.RenderTransform><TransformGroup><ScaleTransform ScaleX='1.1' ScaleY='1.1'/><TranslateTransform X='-5' Y='-5'/><RotateTransform Angle='-80' CenterX='50' CenterY='50'/></TransformGroup></Path.RenderTransform>"
#define ICON(size, attrs) L"<Viewbox Width='" size L"' Height='" size L"' IsHitTestVisible='False'><Canvas Width='24' Height='24'><Path " attrs L"/></Canvas></Viewbox>"

const wchar_t kMarkup[] =
L"<Grid xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml'><Grid.Resources>"
L"<SolidColorBrush x:Key='ink'/><SolidColorBrush x:Key='dim'/><SolidColorBrush x:Key='accent'/><SolidColorBrush x:Key='label'/><SolidColorBrush x:Key='onaccent'/><SolidColorBrush x:Key='card'/><SolidColorBrush x:Key='soft'/><SolidColorBrush x:Key='faint'/><SolidColorBrush x:Key='hill'/><SolidColorBrush x:Key='sheet'/><SolidColorBrush x:Key='alarm' Color='#F97A6F'/>"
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
L"<Image x:Name='wall' Stretch='UniformToFill' HorizontalAlignment='Center' VerticalAlignment='Center' IsHitTestVisible='False'/><Image x:Name='blur' Stretch='UniformToFill' HorizontalAlignment='Center' VerticalAlignment='Center' IsHitTestVisible='False'/>"
L"<Viewbox Stretch='Uniform'><Grid Width='2560' Height='1440'><Grid Height='1070' Width='1900' Margin='0,0,0,40' HorizontalAlignment='Center' VerticalAlignment='Center'>"
L"<Canvas x:Name='glass' IsHitTestVisible='False'/>"
L"<Grid x:Name='shut' IsHitTestVisible='False' HorizontalAlignment='Center' VerticalAlignment='Center'>" ICON(L"76", L"Data='" LOCK_ICON L"' Fill='{StaticResource accent}'") L"</Grid>"
L"<StackPanel x:Name='panel' Orientation='Horizontal' Spacing='24' Padding='24' HorizontalAlignment='Center'>"

L"<Grid x:Name='left' Width='590' RowSpacing='24'><Grid.RowDefinitions><RowDefinition Height='274'/><RowDefinition Height='Auto'/><RowDefinition Height='*'/></Grid.RowDefinitions>"
L"<Grid x:Name='weather' IsHitTestVisible='False' CornerRadius='38' Background='{StaticResource card}'>"
L"<StackPanel Orientation='Horizontal' Spacing='26' Margin='32,30,0,0' VerticalAlignment='Top'>" ICON(L"84", L"x:Name='skyIcon' Fill='{StaticResource accent}'")
L"<TextBlock x:Name='temp' " FONT(L"400") L" FontSize='76' LineHeight='84' LineStackingStrategy='BlockLineHeight' Foreground='{StaticResource ink}'/>"
L"<StackPanel VerticalAlignment='Center'><TextBlock x:Name='skyWord' " FONT(L"650") L" FontSize='30' MaxWidth='310' TextTrimming='CharacterEllipsis' Foreground='{StaticResource ink}'/><TextBlock x:Name='range' " FONT(L"500") L" FontSize='25' Foreground='{StaticResource dim}'/></StackPanel></StackPanel>"
L"<Canvas x:Name='curve' Width='590' Height='150' VerticalAlignment='Bottom'/></Grid>"
L"<Grid x:Name='week' IsHitTestVisible='False' CornerRadius='38' Background='{StaticResource card}' Grid.Row='1' Padding='24'>"
L"</Grid>"
L"<Grid x:Name='month' IsHitTestVisible='False' CornerRadius='38' Background='{StaticResource card}' Grid.Row='1' Grid.RowSpan='2' Padding='32' Visibility='Collapsed'>"
L"<Grid.RowDefinitions><RowDefinition Height='Auto'/><RowDefinition Height='*'/></Grid.RowDefinitions><TextBlock x:Name='monthName' " FONT(L"650") L" FontSize='30' Foreground='{StaticResource ink}'/><Grid x:Name='days' Grid.Row='1' Margin='0,16,0,0'/></Grid>"
L"<Grid x:Name='music' Grid.Row='2' CornerRadius='38' Background='{StaticResource card}'>"
L"<Image x:Name='cover' Stretch='UniformToFill' HorizontalAlignment='Center' VerticalAlignment='Center'/>"
L"<Rectangle><Rectangle.Fill><LinearGradientBrush StartPoint='0,0' EndPoint='0,1'><GradientStop x:Name='g0' Offset='.4'/><GradientStop x:Name='g1' Offset='.76'/></LinearGradientBrush></Rectangle.Fill></Rectangle>"
L"<StackPanel VerticalAlignment='Bottom' Padding='36'>"
L"<TextBlock x:Name='song' " FONT(L"650") L" FontSize='42' Foreground='{StaticResource ink}' TextTrimming='CharacterEllipsis' TextWrapping='NoWrap'/>"
L"<TextBlock x:Name='artist' " FONT(L"500") L" FontSize='30' Foreground='{StaticResource dim}' TextTrimming='CharacterEllipsis' TextWrapping='NoWrap'/>"
L"<StackPanel Orientation='Horizontal' Spacing='18' Margin='0,24,0,0'>"
L"<Button x:Name='previous' Style='{StaticResource key}' AutomationProperties.Name='Anterior'>" ICON(L"40", L"Data='" PREV_ICON L"' Fill='{StaticResource ink}'") L"</Button>"
L"<Button x:Name='play' Style='{StaticResource key}' Width='132' Background='{StaticResource accent}' AutomationProperties.Name='Pausar'><Grid>" ICON(L"40", L"x:Name='pauseIcon' Data='@pause' Fill='{StaticResource onaccent}'") ICON(L"40", L"x:Name='playIcon' Data='@play' Fill='{StaticResource onaccent}'") L"</Grid></Button>"
L"<Button x:Name='next' Style='{StaticResource key}' AutomationProperties.Name='Siguiente'>" ICON(L"40", L"Data='" NEXT_ICON L"' Fill='{StaticResource ink}'") L"</Button>"
L"</StackPanel></StackPanel></Grid></Grid>"

L"<StackPanel Width='624' VerticalAlignment='Center'>"
L"<TextBlock x:Name='clock' IsHitTestVisible='False' " FONT(L"400") L" FontSize='196' LineHeight='186' LineStackingStrategy='BlockLineHeight' CharacterSpacing='-20' Typography.NumeralAlignment='Tabular' HorizontalAlignment='Center' Foreground='{StaticResource label}'/>"
L"<TextBlock x:Name='date' IsHitTestVisible='False' " FONT(L"500") L" FontSize='34' Margin='0,16,0,0' HorizontalAlignment='Center' Foreground='{StaticResource ink}'/>"
L"<Viewbox IsHitTestVisible='False' Width='410' Height='410' Margin='0,32,0,26'><Canvas Width='116' Height='116'><Canvas Canvas.Left='8' Canvas.Top='8'>"
L"<Path Data='" COOKIE L"' Stroke='{StaticResource soft}' StrokeThickness='2.2'>" RING L"</Path>"
L"<Path x:Name='done' Data='" COOKIE L"' Stroke='{StaticResource accent}' StrokeThickness='2.2' StrokeDashCap='Round' StrokeStartLineCap='Round' Opacity='0'>" RING L"</Path>"
L"<Path x:Name='face' Data='" COOKIE L"'/></Canvas></Canvas></Viewbox>"
L"<TextBlock IsHitTestVisible='False' " FONT(L"500") L" FontSize='36' HorizontalAlignment='Center' Foreground='{StaticResource ink}'><Run x:Name='hello'/><Run x:Name='name' " FONT(L"650") L" Foreground='{StaticResource label}'/></TextBlock>"
L"<Border IsHitTestVisible='False' Margin='0,22,0,0' Height='72' Padding='36,0' CornerRadius='36' HorizontalAlignment='Center' Background='{StaticResource card}'><StackPanel Orientation='Horizontal' Spacing='16'>" ICON(L"32", L"Data='" LOCK_ICON L"' Fill='{StaticResource accent}'")
L"<TextBlock Text='Presiona una tecla para entrar' " FONT(L"500") L" FontSize='26' VerticalAlignment='Center' Foreground='{StaticResource ink}'/></StackPanel></Border>"
L"<StackPanel x:Name='power' Orientation='Horizontal' Spacing='12' Height='64' Margin='0,20,0,0' HorizontalAlignment='Center'>"
L"<StackPanel x:Name='battery' IsHitTestVisible='False' Orientation='Horizontal' Spacing='6' Margin='0,0,14,0'>" ICON(L"34", L"x:Name='cell'") L"<TextBlock x:Name='percent' " FONT(L"650") L" FontSize='25' VerticalAlignment='Center' Typography.NumeralAlignment='Tabular'/></StackPanel>"
L"<Button x:Name='suspend' Style='{StaticResource key}' Height='64' Width='64' CornerRadius='32' Background='{StaticResource card}' AutomationProperties.Name='Suspender'>" ICON(L"34", L"Data='@bedtime' Fill='{StaticResource ink}'") L"</Button>"
L"<Button x:Name='restart' Style='{StaticResource key}' Height='64' Width='64' CornerRadius='32' Background='{StaticResource card}' AutomationProperties.Name='Reiniciar'>" ICON(L"34", L"Data='@restart_alt' Fill='{StaticResource ink}'") L"</Button>"
L"<Button x:Name='shutdown' Style='{StaticResource key}' Height='64' Width='64' CornerRadius='32' Background='{StaticResource card}' AutomationProperties.Name='Apagar'>" ICON(L"34", L"Data='@power_settings_new' Fill='{StaticResource ink}'") L"</Button>"
L"</StackPanel></StackPanel>"

L"<Grid x:Name='right' Width='590'><Grid.RowDefinitions><RowDefinition Height='Auto'/><RowDefinition Height='*'/></Grid.RowDefinitions>"
L"<Grid x:Name='lyrics' IsHitTestVisible='False' CornerRadius='38' Background='{StaticResource card}' Height='430' Margin='0,0,0,24' Visibility='Collapsed'>"
L"<Canvas><StackPanel x:Name='lines' Canvas.Left='36' Canvas.Top='150' Width='518'/></Canvas></Grid>"
L"<Grid x:Name='notes' IsHitTestVisible='False' CornerRadius='38' Background='{StaticResource card}' Grid.Row='1' Padding='32'>"
L"<Grid.RowDefinitions><RowDefinition Height='Auto'/><RowDefinition Height='Auto'/><RowDefinition Height='*'/></Grid.RowDefinitions>"
L"<TextBlock Text='Notificaciones' " FONT(L"650") L" FontSize='30' Foreground='{StaticResource ink}'/><StackPanel x:Name='apps' Grid.Row='1' Spacing='14' Margin='0,24,0,0'/>"
L"<StackPanel x:Name='cat' Grid.Row='2' Spacing='18' VerticalAlignment='Center' HorizontalAlignment='Center'><Viewbox Width='290'><Canvas Width='24' Height='15'>"
L"<Canvas RenderTransformOrigin='.5,1' Width='24' Height='15'><Canvas.RenderTransform><ScaleTransform x:Name='breath'/></Canvas.RenderTransform><Path x:Name='fur' Fill='{StaticResource accent}'/><Path x:Name='stripes' Fill='{StaticResource accent}' Opacity='.6'/><Path x:Name='eyes' Fill='{StaticResource onaccent}'/></Canvas>"
L"<TextBlock x:Name='z1' Text='z' Canvas.Left='3' Opacity='0' " FONT(L"650") L" FontSize='4' Foreground='{StaticResource accent}'><TextBlock.RenderTransform><TranslateTransform x:Name='m1'/></TextBlock.RenderTransform></TextBlock>"
L"<TextBlock x:Name='z2' Text='z' Canvas.Left='5' Canvas.Top='-1' Opacity='0' " FONT(L"650") L" FontSize='4' Foreground='{StaticResource accent}'><TextBlock.RenderTransform><TranslateTransform x:Name='m2'/></TextBlock.RenderTransform></TextBlock>"
L"</Canvas></Viewbox><TextBlock x:Name='calm' Text='Todo al día' " FONT(L"650") L" FontSize='30' HorizontalAlignment='Center' Foreground='{StaticResource ink}'/></StackPanel></Grid></Grid>"
L"</StackPanel></Grid>"

L"<Grid x:Name='ask' Width='6000' Height='4000' Margin='-1720,-1280' Background='#99000000' Visibility='Collapsed'><StackPanel x:Name='sheet' Width='760' Padding='52' CornerRadius='54' Background='{StaticResource sheet}' BorderThickness='2' BorderBrush='#3CFFFFFF' HorizontalAlignment='Center' VerticalAlignment='Center'>"
ICON(L"84", L"x:Name='askIcon' Fill='{StaticResource accent}'")
L"<TextBlock x:Name='askTitle' " FONT(L"650") L" FontSize='46' Margin='0,18,0,12' TextAlignment='Center' TextWrapping='Wrap' Foreground='{StaticResource ink}'/><TextBlock x:Name='askText' " FONT(L"500") L" FontSize='29' LineHeight='40' TextAlignment='Center' TextWrapping='Wrap' Foreground='{StaticResource dim}'/>"
L"<Grid x:Name='answers' ColumnSpacing='18' Margin='0,40,0,0'><Grid.ColumnDefinitions><ColumnDefinition/><ColumnDefinition/></Grid.ColumnDefinitions>"
L"<Button x:Name='no' Style='{StaticResource key}' Width='319' Height='88' CornerRadius='44'><TextBlock Text='Cancelar' " FONT(L"650") L" FontSize='31' Foreground='{StaticResource ink}'/></Button>"
L"<Button x:Name='yes' Grid.Column='1' Style='{StaticResource key}' Width='319' Height='88' CornerRadius='44' Background='{StaticResource accent}'><TextBlock x:Name='yesText' " FONT(L"650") L" FontSize='31' Foreground='{StaticResource onaccent}'/></Button></Grid></StackPanel></Grid>"
L"</Grid></Viewbox></Grid>";

struct Drawn {
    Grid all{nullptr};
    FrameworkElement glassHost{nullptr}, shut{nullptr}, panel{nullptr}, left{nullptr}, right{nullptr}, music{nullptr}, playIcon{nullptr}, pauseIcon{nullptr}, blur{nullptr}, week{nullptr}, month{nullptr}, lyrics{nullptr}, power{nullptr}, battery{nullptr}, cat{nullptr}, calm{nullptr}, ask{nullptr}, answers{nullptr};
    Grid days{nullptr};
    Canvas curve{nullptr};
    StackPanel lines{nullptr}, apps{nullptr};
    Shapes::Path skyIcon{nullptr}, cell{nullptr}, askIcon{nullptr};
    TextBlock temp{nullptr}, skyWord{nullptr}, range{nullptr}, monthName{nullptr}, percent{nullptr}, askTitle{nullptr}, askText{nullptr}, yesText{nullptr};
    Animation::Storyboard asleep{nullptr};
    event_token outside;
    Image cover{nullptr};
    TextBlock song{nullptr}, artist{nullptr}, clock{nullptr}, date{nullptr};
    Documents::Run hello{nullptr};
    GradientStop g0{nullptr}, g1{nullptr};
    Shapes::Path done{nullptr};
    std::vector<std::pair<Button, event_token>> buttons;
    wc::CompositionRoundedRectangleGeometry shape{nullptr};
    wc::CompositionColorBrush tint{nullptr};
    wc::CompositionEasingFunction ease{nullptr};
    int turn = -1, skyTurn = -1, linesTurn = -1, appsTurn = -1, today = 0, line = -2, cells = -1, asked = 0;
    size_t shownApps = 99;
    bool quiet = true, first = true;
    ULONGLONG opened = 0, sent = 0, wall = 0;
    std::vector<Line> words;
    std::vector<double> tops;
    std::wstring painted;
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
void Glass(float2 size, float radius, int delay) {
    auto c = ui.shape.Compositor();
    auto move = [&](const wchar_t* what, float2 to) { auto a = c.CreateVector2KeyFrameAnimation(); a.InsertKeyFrame(1, to, ui.ease); a.Duration(Ms(600)); a.DelayTime(Ms(delay)); ui.shape.StartAnimation(what, a); };
    move(L"Size", size); move(L"Offset", {(1900 - size.x) / 2, (kTall - size.y) / 2}); move(L"CornerRadius", {radius, radius});
}
constexpr int kRest = 700, kLock = 350; // the wallpaper alone, then blurred, then the padlock opens
void Close();
void Open() { // everything from the start, on the compositor's own clock
    ui.opened = GetTickCount64();
    Close();
    ui.shape.Size({kShut, kShut}); ui.shape.Offset({(1900 - kShut) / 2, (kTall - kShut) / 2}); ui.shape.CornerRadius({54, 54});
    VisualOf(ui.blur).Opacity(0); VisualOf(ui.shut).Opacity(1); VisualOf(ui.panel).Opacity(0); VisualOf(ui.panel).Scale({.94f, .94f, 1});
    Fade(ui.blur, 1, 700, kRest);
    Glass({kWide, kTall}, 60, kRest + kLock);
    Fade(ui.shut, 0, 200, kRest + kLock);
    Fade(ui.panel, 1, 350, kRest + kLock + 380);
    auto v = VisualOf(ui.panel);
    auto a = v.Compositor().CreateVector3KeyFrameAnimation();
    a.InsertKeyFrame(1, {1, 1, 1}, ui.ease); a.Duration(Ms(600)); a.DelayTime(Ms(kRest + kLock));
    v.StartAnimation(L"Scale", a);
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
        if (ui.first) { if (auto b = o.try_as<SolidColorBrush>()) b.Color(c); else o.as<GradientStop>().Color(c); return; }
        Animation::ColorAnimation a; a.To(c); a.Duration(DurationHelper::FromTimeSpan(Ms(500))); a.EnableDependentAnimation(true);
        Animation::Storyboard::SetTarget(a, o); Animation::Storyboard::SetTargetProperty(a, L"Color");
        all.Children().Append(a);
    };
    auto brush = [&](const wchar_t* key, Color c) { to(res.Lookup(box_value(key)).as<DependencyObject>(), c); };
    auto ink = [&](double alpha) { Color c = own ? *own : Tone(seed, .9, .03); c.A = (uint8_t)std::lround(alpha * 255); return c; };
    brush(L"ink", ink(1)); brush(L"dim", ink(.78)); brush(L"soft", ink(.16)); brush(L"faint", ink(.08)); brush(L"label", own ? *own : Tone(seed, .765, .16));
    brush(L"accent", Tone(seed, .765, .16)); brush(L"onaccent", Tone(seed, .29, .06)); brush(L"card", Tone(seed, .3, .045, .62));
    brush(L"hill", Tone(seed, .5, .09, .4)); brush(L"sheet", Tone(seed, .24, .04, .95));
    to(ui.g0, Tone(seed, .17, .04, 0)); to(ui.g1, Tone(seed, .17, .04, .93));
    if (!ui.first) all.Begin();
    auto a = ui.tint.Compositor().CreateColorKeyFrameAnimation();
    a.InsertKeyFrame(1, Tone(seed, .2, .03, .42)); a.Duration(Ms(500));
    ui.tint.StartAnimation(L"Color", a);
}

Imaging::BitmapImage Picture(st::IRandomAccessStream const& s) { Imaging::BitmapImage b; b.SetSourceAsync(s); return b; }

// ---- the cards
Brush Ink(const wchar_t* key) { return ui.all.Resources().Lookup(box_value(key)).as<Brush>(); }
Geometry Shape(std::wstring const& d) { return Markup::XamlBindingHelper::ConvertValue(xaml_typename<Geometry>(), box_value(d)).as<Geometry>(); }
void Show(UIElement const& e, bool on) { e.Visibility(on ? Visibility::Visible : Visibility::Collapsed); }
TextBlock Text(std::wstring const& text, double size, const wchar_t* weight, const wchar_t* ink) {
    TextBlock t; t.Text(text); t.FontSize(size); t.Foreground(Ink(ink));
    t.FontFamily(FontFamily(g_fonts + weight + L".ttf#Vitral Lock " + weight + L", Segoe UI Variable Display"));
    return t;
}
template <class T> void Set(T const& t, std::wstring const& s) { if (t.Text() != s) t.Text(s); }
std::wstring Degrees(double v) { return std::to_wstring(std::lround(v)) + L"°"; }

void DrawSky(Weather const& w, int hour) {
    int c = w.code;
    const wchar_t* icon = !w.known ? L"cloud" : c == 0 ? (w.day ? L"clear_day" : L"clear_night") : c <= 3 ? (w.day ? L"partly_cloudy_day" : L"partly_cloudy_night") : c <= 48 ? L"foggy" : c <= 67 ? L"rainy" : c <= 77 ? L"weather_snowy" : c <= 82 ? L"rainy" : c <= 86 ? L"weather_snowy" : L"thunderstorm";
    const wchar_t* word = L"Tormenta";
    for (auto [upTo, name] : {std::pair{0, L"Despejado"}, {1, L"Casi despejado"}, {2, L"Algo nublado"}, {3, L"Nublado"}, {48, L"Niebla"}, {57, L"Llovizna"}, {67, L"Lluvia"}, {77, L"Nieve"}, {82, L"Chubascos"}, {86, L"Nevadas"}}) if (c <= upTo) { word = name; break; }
    ui.skyIcon.Data(Shape(kIcons.at(icon)));
    Set(ui.temp, w.known ? Degrees(w.temp) : L"–");
    Set(ui.skyWord, w.known ? word : w.failed ? L"Clima no disponible" : L"Buscando el clima");
    Set(ui.range, w.known ? L"Máx. " + Degrees(w.max) + L" Mín. " + Degrees(w.min) : L"");
    Show(ui.range, w.known);
    ui.curve.Children().Clear();
    if (!w.known) return;
    // the next hours: one smooth line with its temperatures
    double low = *std::min_element(w.hours.begin(), w.hours.end()), span = std::max(5., *std::max_element(w.hours.begin(), w.hours.end()) - low);
    auto Y = [&](double v) { return 92 - (v - low) / span * 40; };
    std::vector<std::pair<double, double>> pts{{-20, Y(w.hours[0])}};
    for (int i = 0; i < 6; i++) pts.push_back({49 + i * 98.4, Y(w.hours[i])});
    pts.push_back({610, pts.back().second});
    std::wstring d; wchar_t b[160];
    for (size_t i = 1; i < pts.size(); i++) { auto [x0, y0] = pts[i - 1]; auto [x, y] = pts[i]; double m = (x0 + x) / 2; swprintf_s(b, L"C%.1f %.1f %.1f %.1f %.1f %.1f", m, y0, m, y, x, y); d += b; }
    swprintf_s(b, L"M-20 %.1f", pts[0].second); d = b + d;
    Shapes::Path hill, line;
    hill.Data(Shape(d + L"V150H-20Z")); hill.Fill(Ink(L"hill"));
    line.Data(Shape(d)); line.Stroke(Ink(L"accent")); line.StrokeThickness(4);
    RectangleGeometry clip; clip.Rect({0, 0, 590, 150}); ui.curve.Clip(clip);
    ui.curve.Children().Append(hill); ui.curve.Children().Append(line);
    for (int i = 0; i < 6; i++) for (bool hr : {false, true}) {
        int h = (hour + i) % 12;
        auto t = Text(hr ? i ? std::to_wstring(h ? h : 12) : L"Ahora" : Degrees(w.hours[i]), hr ? 21 : 23, L"500", hr ? L"dim" : L"ink");
        t.Width(98); t.TextAlignment(TextAlignment::Center);
        Canvas::SetLeft(t, i * 98.4); Canvas::SetTop(t, hr ? 114 : Y(w.hours[i]) - 42);
        ui.curve.Children().Append(t);
    }
}
int DaysIn(int y, int m) { return m == 2 ? 28 + (y % 4 == 0 && (y % 100 || y % 400 == 0)) : 30 + (m + (m > 7)) % 2; }
Border Day(int n, double size, bool now) {
    Border b; b.Width(size); b.Height(size); b.CornerRadius({size / 2, size / 2, size / 2, size / 2});
    auto t = Text(std::to_wstring(n), size > 60 ? 27 : 25, L"650", now ? L"onaccent" : L"ink");
    t.HorizontalAlignment(HorizontalAlignment::Center); t.VerticalAlignment(VerticalAlignment::Center);
    if (now) b.Background(Ink(L"accent"));
    b.Child(t);
    return b;
}
void DrawDays(SYSTEMTIME const& t) {
    auto week = ui.week.as<Grid>();
    for (auto const& g : {week, ui.days}) { g.Children().Clear(); g.ColumnDefinitions().Clear(); g.RowDefinitions().Clear(); for (int i = 0; i < 7; i++) g.ColumnDefinitions().Append(ColumnDefinition()); }
    int today = (t.wDayOfWeek + 6) % 7, first = ((today - t.wDay + 1) % 7 + 7) % 7, count = DaysIn(t.wYear, t.wMonth), before = DaysIn(t.wYear, t.wMonth == 1 ? 12 : t.wMonth - 1);
    for (int i = 0; i < 7; i++) {
        std::wstring letter(1, L"LMMJVSD"[i]);
        StackPanel s; s.Spacing(10);
        auto l = Text(letter, 25, L"500", L"dim"); l.HorizontalAlignment(HorizontalAlignment::Center);
        int n = t.wDay - today + i;
        s.Children().Append(l); s.Children().Append(Day(n < 1 ? n + before : n > count ? n - count : n, 58, i == today));
        Grid::SetColumn(s, i); week.Children().Append(s);
        auto m = Text(letter, 27, L"500", L"dim"); m.HorizontalAlignment(HorizontalAlignment::Center); m.VerticalAlignment(VerticalAlignment::Center);
        Grid::SetColumn(m, i); ui.days.Children().Append(m);
    }
    for (int i = 0; i <= (first + count - 1) / 7 + 1; i++) ui.days.RowDefinitions().Append(RowDefinition());
    for (int n = 1; n <= count; n++) {
        auto b = Day(n, 66, n == t.wDay);
        if (n < t.wDay) b.Opacity(.45);
        Grid::SetColumn(b, (first + n - 1) % 7); Grid::SetRow(b, (first + n - 1) / 7 + 1);
        ui.days.Children().Append(b);
    }
    wchar_t name[40]; GetDateFormatEx(L"es-ES", 0, &t, L"MMMM 'de' yyyy", name, 40, nullptr);
    CharUpperBuffW(name, 1); Set(ui.monthName, name);
}
void DrawLines() {
    ui.lines.Children().Clear(); ui.tops.clear(); ui.line = -2;
    TranslateTransform still; ui.lines.RenderTransform(still);
    double y = 0;
    for (auto& l : ui.words) {
        auto t = Text(l.words.empty() ? L"♪" : l.words, 42, L"650", L"ink");
        t.TextWrapping(TextWrapping::Wrap); t.LineHeight(51); t.LineStackingStrategy(LineStackingStrategy::BlockLineHeight); t.Padding({0, 12, 0, 12}); t.Opacity(0);
        t.Measure({518, 9999});
        double h = t.DesiredSize().Height;
        ScaleTransform small; small.ScaleX(.9); small.ScaleY(.9); small.CenterY(h / 2); t.RenderTransform(small);
        ui.tops.push_back(y); y += h;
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
    if (at == ui.line || !n) return;
    int was = ui.line; ui.line = at;
    Animation::Storyboard all;
    Move(all, ui.lines.RenderTransform(), L"Y", -ui.tops[std::max(at, 0)], 550);
    for (int i = 0; i < n; i++) {
        if (std::min(std::abs(i - at), std::abs(i - was)) > 6 && was != -2) continue; // far from both: not seen
        auto t = ui.lines.Children().GetAt(i).as<TextBlock>();
        int off = i - at;
        t.Foreground(Ink(off ? L"ink" : L"label"));
        double top = 150 + ui.tops[i] - ui.tops[std::max(at, 0)];
        bool cut = top < 0 || top + ui.tops[i + 1] - ui.tops[i] > 430; // half a line at the edge
        Move(all, t, L"Opacity", cut ? 0 : off == 0 ? 1 : off == -1 ? .3 : off == -2 ? .12 : off == 1 ? .5 : off == 2 ? .3 : off == 3 ? .12 : 0, 400);
        Move(all, t.RenderTransform(), L"ScaleX", off ? .9 : 1, 550); Move(all, t.RenderTransform(), L"ScaleY", off ? .9 : 1, 550);
    }
    all.Begin();
}
void DrawApps(std::vector<App> const& all, size_t most, bool known) {
    ui.apps.Children().Clear();
    for (size_t i = 0; i < std::min(all.size(), most); i++) {
        auto& a = all[i];
        Grid row; row.CornerRadius({26, 26, 26, 26}); row.Padding({20, 16, 20, 16}); row.ColumnSpacing(20); row.Background(Ink(L"faint"));
        for (auto w : {GridLength{68, GridUnitType::Pixel}, GridLength{1, GridUnitType::Star}, GridLength{0, GridUnitType::Auto}}) { ColumnDefinition c; c.Width(w); row.ColumnDefinitions().Append(c); }
        Image pic; pic.Width(68); pic.Height(68);
        if (a.icon.empty() || !Try(L"icon", [&] { pic.Source(Picture(OpenFile(g_dir + a.icon))); })) { // its letter
            Border b; b.Width(68); b.Height(68); b.CornerRadius({20, 20, 20, 20}); b.Background(Ink(L"soft"));
            auto t = Text(a.name.substr(0, 1), 32, L"650", L"ink"); t.HorizontalAlignment(HorizontalAlignment::Center); t.VerticalAlignment(VerticalAlignment::Center); b.Child(t); row.Children().Append(b);
        } else row.Children().Append(pic);
        StackPanel s; s.VerticalAlignment(VerticalAlignment::Center); Grid::SetColumn(s, 1);
        auto name = Text(a.name, 30, L"650", L"ink"); name.TextTrimming(TextTrimming::CharacterEllipsis);
        s.Children().Append(name); s.Children().Append(Text(a.count == L"1" ? L"Notificación nueva" : L"Notificaciones nuevas", 25, L"500", L"dim"));
        Border n; n.MinWidth(46); n.Height(46); n.Padding({12, 0, 12, 0}); n.CornerRadius({23, 23, 23, 23}); n.Background(Ink(L"accent")); n.VerticalAlignment(VerticalAlignment::Center); Grid::SetColumn(n, 2);
        auto t = Text(a.count, 25, L"650", L"onaccent"); t.HorizontalAlignment(HorizontalAlignment::Center); t.VerticalAlignment(VerticalAlignment::Center); n.Child(t);
        row.Children().Append(s); row.Children().Append(n);
        ui.apps.Children().Append(row);
    }
    Show(ui.calm, all.empty() && known);
}
void DrawCat() { // asleep, one letter per pixel: # fur, o stripe, - closed eye
    const wchar_t* rows[] = {L"..#....#", L"..##..##....####", L"..########oo######", L".#########oo##oo###", L".#--##--##oo##oo####", L".####o############o##", L"..#######o##########o#", L"...######oo#########o#", L".oooooooooooooooooooo#", L".####################"};
    for (auto [name, kind] : {std::pair{L"fur", L'#'}, {L"stripes", L'o'}, {L"eyes", L'-'}}) {
        std::wstring d = L"F1 "; wchar_t b[64];
        for (int y = 0; y < 10; y++) for (int x = 0; rows[y][x]; x++) if (rows[y][x] == kind) { swprintf_s(b, L"M%d %dh1.02v1.02h-1.02Z", x + 1, y + 5); d += b; }
        ui.all.FindName(name).as<Shapes::Path>().Data(Shape(d));
    }
    Animation::Storyboard all; all.RepeatBehavior(Animation::RepeatBehaviorHelper::Forever());
    auto keys = [&](const wchar_t* name, const wchar_t* prop, std::initializer_list<std::pair<int, double>> k, int from) {
        Animation::DoubleAnimationUsingKeyFrames a;
        for (auto [ms, v] : k) { Animation::EasingDoubleKeyFrame f; f.KeyTime(Animation::KeyTimeHelper::FromTimeSpan(Ms(ms))); f.Value(v); a.KeyFrames().Append(f); }
        a.BeginTime(TimeSpan(Ms(from))); a.RepeatBehavior(Animation::RepeatBehaviorHelper::Forever());
        Animation::Storyboard::SetTarget(a, ui.all.FindName(name).as<DependencyObject>()); Animation::Storyboard::SetTargetProperty(a, prop); all.Children().Append(a);
    };
    keys(L"breath", L"ScaleY", {{0, 1}, {1800, 1.05}, {3600, 1}}, 0);
    for (auto [z, m, from] : {std::tuple{L"z1", L"m1", 0}, {L"z2", L"m2", 1800}}) { keys(z, L"Opacity", {{0, 0}, {720, .9}, {3600, 0}}, from); keys(m, L"X", {{0, 0}, {3600, 4}}, from); keys(m, L"Y", {{0, 0}, {3600, -7}}, from); }
    ui.asleep = all;
    all.Begin();
}

// ---- sleep, restart and shut down: nothing happens until the second, clearly named button
struct Power { const wchar_t *button, *name, *verb, *doing, *icon, *text; const char* order; };
const Power kPower[] = {
    {L"suspend", L"Suspender", L"suspender", L"Suspendiendo…", L"bedtime", L"Tus programas quedan abiertos.", "suspend"},
    {L"restart", L"Reiniciar", L"reiniciar", L"Reiniciando…", L"restart_alt", L"Se cierran tus programas y se pierde lo que no hayas guardado.", "restart"},
    {L"shutdown", L"Apagar", L"apagar", L"Apagando…", L"power_settings_new", L"Se cierran tus programas y se pierde lo que no hayas guardado.", "shutdown"}};
bool Asking() { return ui.asked != 0; }
void Close() { ui.asked = 0; ui.sent = 0; Show(ui.ask, false); }
void Ask(int i) {
    auto& p = kPower[i];
    ui.asked = i + 1; ui.sent = 0;
    ui.askIcon.Data(Shape(kIcons.at(p.icon)));
    ui.askTitle.Text(std::wstring(L"¿Seguro que quieres ") + p.verb + L"?"); ui.askText.Text(p.text); ui.yesText.Text(std::wstring(L"Sí, ") + p.verb);
    Show(ui.askText, true); Show(ui.answers, true); Show(ui.ask, true);
    VisualOf(ui.ask).Opacity(0); Fade(ui.ask, 1, 200);
}
void Confirm() {
    if (!ui.asked || ui.sent) return; // a second click does not send it again
    auto& p = kPower[ui.asked - 1];
    bool ok = WriteText(L"ask\\do", p.order);
    Log(ok ? L"asked for " + std::wstring(p.verb) : L"FAILED to ask for " + std::wstring(p.verb));
    ui.sent = GetTickCount64();
    ui.askTitle.Text(ok ? p.doing : L"No se pudo"); Show(ui.askText, false); Show(ui.answers, false);
}

void Remove() {
    if (!ui.all) return;
    Try(L"remove", [] {
        for (auto& [b, t] : ui.buttons) b.Click(t);
        ui.ask.Tapped(ui.outside);
        if (ui.asleep) ui.asleep.Stop();
        Hosting::ElementCompositionPreview::SetElementChildVisual(ui.glassHost, nullptr);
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
    auto get = [](const wchar_t* n) { auto o = ui.all.FindName(n); if (!o) throw hresult_error(E_FAIL, hstring(L"no element ") + n); return o; };
    ui.glassHost = get(L"glass").as<FrameworkElement>(); ui.shut = get(L"shut").as<FrameworkElement>(); ui.panel = get(L"panel").as<FrameworkElement>(); ui.music = get(L"music").as<FrameworkElement>();
    ui.left = get(L"left").as<FrameworkElement>(); ui.right = get(L"right").as<FrameworkElement>();
    ui.playIcon = get(L"playIcon").as<FrameworkElement>(); ui.pauseIcon = get(L"pauseIcon").as<FrameworkElement>(); ui.blur = get(L"blur").as<FrameworkElement>();
    ui.cover = get(L"cover").as<Image>(); ui.song = get(L"song").as<TextBlock>(); ui.artist = get(L"artist").as<TextBlock>(); ui.clock = get(L"clock").as<TextBlock>(); ui.date = get(L"date").as<TextBlock>();
    ui.hello = get(L"hello").as<Documents::Run>(); ui.g0 = get(L"g0").as<GradientStop>(); ui.g1 = get(L"g1").as<GradientStop>(); ui.done = get(L"done").as<Shapes::Path>();
    ui.week = get(L"week").as<FrameworkElement>(); ui.month = get(L"month").as<FrameworkElement>(); ui.lyrics = get(L"lyrics").as<FrameworkElement>(); ui.power = get(L"power").as<FrameworkElement>(); ui.battery = get(L"battery").as<FrameworkElement>(); ui.cat = get(L"cat").as<FrameworkElement>(); ui.calm = get(L"calm").as<FrameworkElement>(); ui.ask = get(L"ask").as<FrameworkElement>(); ui.answers = get(L"answers").as<FrameworkElement>();
    ui.days = get(L"days").as<Grid>(); ui.curve = get(L"curve").as<Canvas>(); ui.lines = get(L"lines").as<StackPanel>(); ui.apps = get(L"apps").as<StackPanel>(); ui.skyIcon = get(L"skyIcon").as<Shapes::Path>(); ui.cell = get(L"cell").as<Shapes::Path>(); ui.askIcon = get(L"askIcon").as<Shapes::Path>();
    ui.temp = get(L"temp").as<TextBlock>(); ui.skyWord = get(L"skyWord").as<TextBlock>(); ui.range = get(L"range").as<TextBlock>(); ui.monthName = get(L"monthName").as<TextBlock>(); ui.percent = get(L"percent").as<TextBlock>(); ui.askTitle = get(L"askTitle").as<TextBlock>(); ui.askText = get(L"askText").as<TextBlock>(); ui.yesText = get(L"yesText").as<TextBlock>();
    Try(L"photo", [&] { ImageBrush b; b.ImageSource(Picture(OpenFile(g_dir + L"vitral-face.jpg"))); b.Stretch(Stretch::UniformToFill); get(L"face").as<Shapes::Path>().Fill(b); });
    get(L"name").as<Documents::Run>().Text(ReadText(L"vitral-name.txt"));
    { TextBlock a, b; a.FontFamily(ui.song.FontFamily()); b.FontFamily(FontFamily(L"Segoe UI Variable Display")); for (auto t : {a, b}) { t.FontSize(100); t.Text(L"Clarity"); t.Measure({9999, 9999}); } if (a.DesiredSize().Width == b.DesiredSize().Width) Log(L"FAILED font: Windows' own is used"); }
    for (auto [n, k] : {std::pair{L"previous", kPrevious}, {L"play", kToggle}, {L"next", kNext}}) {
        auto b = get(n).as<Button>();
        ui.buttons.push_back({b, b.Click([k](auto&&, auto&&) {
            if (k == kToggle) {
                { std::lock_guard lock(g_songLock); g_song.at = g_song.Second(); g_song.when = GetTickCount64(); g_song.playing = !g_song.playing; g_hold = g_song.when + 2000; }
                Try(L"toggle", Refresh);
            }
            g_key = k; SetEvent(g_wake);
        })});
    }

    for (int i = 0; i < 3; i++) { auto b = get(kPower[i].button).as<Button>(); ui.buttons.push_back({b, b.Click([i](auto&&, auto&&) { Try(L"ask", [&] { Ask(i); }); })}); }
    { auto b = get(L"no").as<Button>(); ui.buttons.push_back({b, b.Click([](auto&&, auto&&) { Close(); })}); }
    { auto b = get(L"yes").as<Button>(); ui.buttons.push_back({b, b.Click([](auto&&, auto&&) { Try(L"confirm", Confirm); })}); }
    ui.outside = ui.ask.Tapped([](auto&&, in::TappedRoutedEventArgs const& e) { if (e.OriginalSource() == ui.ask && !ui.sent) Close(); });
    DrawCat();

    auto c = VisualOf(ui.glassHost).Compositor();
    ui.ease = c.CreateCubicBezierEasingFunction({.3f, 0}, {.1f, 1});
    ui.shape = c.CreateRoundedRectangleGeometry();
    ui.tint = c.CreateColorBrush(Tone(g_wallSeed, .2, .03, .42));
    auto edge = c.CreateLinearGradientBrush();
    edge.StartPoint({0, 0}); edge.EndPoint({0, 1});
    for (auto [at, alpha] : {std::pair{0.f, 95}, {.12f, 26}, {.85f, 16}, {1.f, 46}}) edge.ColorStops().Append(c.CreateColorGradientStop(at, {(uint8_t)alpha, 255, 255, 255}));
    auto sprite = c.CreateSpriteShape(ui.shape);
    sprite.FillBrush(ui.tint); sprite.StrokeBrush(edge); sprite.StrokeThickness(2);
    auto v = c.CreateShapeVisual();
    v.Size({1900, kTall}); v.Shapes().Append(sprite);
    Hosting::ElementCompositionPreview::SetElementChildVisual(ui.glassHost, v);
    auto mid = c.CreateExpressionAnimation(L"Vector3(this.Target.Size.X / 2, this.Target.Size.Y / 2, 0)");
    VisualOf(ui.panel).StartAnimation(L"CenterPoint", mid);

    // over every row and column of the lock screen's grid
    Grid::SetRowSpan(ui.all, 99); Grid::SetColumnSpan(ui.all, 99); Canvas::SetZIndex(ui.all, 1000);
    root.Children().Append(ui.all);
}

ULONGLONG WallTime() { // when Vitral Glass last put the desktop's wallpaper here
    WIN32_FILE_ATTRIBUTE_DATA d{};
    GetFileAttributesExW((g_dir + L"vitral-wall.jpg").c_str(), GetFileExInfoStandard, &d);
    return (ULONGLONG)d.ftLastWriteTime.dwHighDateTime << 32 | d.ftLastWriteTime.dwLowDateTime;
}
void Refresh() {
    if (auto at = WallTime(); at && at != ui.wall) {
        ui.wall = at;
        Try(L"wallpaper", [&] { ui.all.FindName(L"wall").as<Image>().Source(Picture(OpenFile(g_dir + L"vitral-wall.jpg"))); ui.blur.as<Image>().Source(Picture(OpenFile(g_dir + L"vitral-blur.jpg"))); });
    }
    SYSTEMTIME t; GetLocalTime(&t);
    wchar_t time[16], date[80];
    swprintf_s(time, L"%d:%02d", t.wHour % 12 ? t.wHour % 12 : 12, t.wMinute);
    GetDateFormatEx(L"es-ES", 0, &t, L"dddd, d 'de' MMMM", date, 80, nullptr);
    CharUpperBuffW(date, 1);
    Set(ui.clock, time); Set(ui.date, date);
    Set(ui.hello, t.wHour < 6 || t.wHour >= 20 ? L"Buenas noches, " : t.wHour < 12 ? L"Buenos días, " : L"Buenas tardes, ");

    Song s; { std::lock_guard lock(g_songLock); s = g_song; }
    News news; { std::lock_guard lock(g_newsLock); news = g_news; }
    bool quiet = s.title.empty(), change = quiet != ui.quiet;
    int today = t.wYear * 10000 + t.wMonth * 100 + t.wDay;
    if (today != ui.today) { ui.today = today; DrawDays(t); }
    if (int turn = news.skyTurn * 24 + t.wHour; turn != ui.skyTurn) { ui.skyTurn = turn; DrawSky(news.sky, t.wHour); }
    if (news.linesTurn != ui.linesTurn) { change = true; ui.linesTurn = news.linesTurn; ui.words = news.lines; DrawLines(); }
    bool words = !quiet && !ui.words.empty();
    if (change || ui.first) { // no music: the month takes the place of the week and the cover. No lyrics: the notifications take theirs
        bool had = ui.lyrics.Visibility() == Visibility::Visible;
        Show(ui.music, !quiet); Show(ui.week, !quiet); Show(ui.month, quiet); Show(ui.lyrics, words);
        if (!ui.first && GetTickCount64() - ui.opened > kRest + kLock) {
            if (quiet != ui.quiet) { VisualOf(ui.left).Opacity(0); Fade(ui.left, 1, 500); }
            if (words != had) { VisualOf(ui.right).Opacity(0); Fade(ui.right, 1, 500); }
        }
        ui.quiet = quiet;
    }
    size_t most = words ? 3 : 7;
    if (int turn = news.appsTurn * 2 + news.helper; turn != ui.appsTurn || most != ui.shownApps) { ui.appsTurn = turn; ui.shownApps = most; DrawApps(news.apps, most, news.helper); Show(ui.cat, news.apps.size() < (words ? 2 : 5)); }
    if (words) Sing(s.Second() + .3); // it looks four times a second
    if (s.turn != ui.turn || ui.first) {
        ui.turn = s.turn;
        if (!quiet) { if (s.cover) ui.cover.Source(Picture(s.cover.CloneStream())); else ui.cover.Source(nullptr); }
    }
    Color seed = quiet ? g_wallSeed : s.seed, text; // only until Vitral Glass has told the desktop's
    if (std::wstring key = news.look.empty() ? std::to_wstring(seed.R << 16 | seed.G << 8 | seed.B) : news.look; key != ui.painted) {
        ui.painted = key;
        Hex(news.look, 0, seed);
        Paint(seed, news.look.size() > 1 && Hex(news.look, 1, text) ? &text : nullptr);
    }
    if (!quiet) {
        Set(ui.song, s.title); Set(ui.artist, s.artist);
        ui.playIcon.Opacity(s.playing ? 0 : 1); ui.pauseIcon.Opacity(s.playing ? 1 : 0);
        Automation::AutomationProperties::SetName(ui.buttons[1].first, s.playing ? L"Pausar" : L"Reproducir");
    }
    SYSTEM_POWER_STATUS p{};
    bool has = GetSystemPowerStatus(&p) && p.BatteryLifePercent <= 100 && !(p.BatteryFlag & 128), charging = p.ACLineStatus == 1, low = has && p.BatteryLifePercent <= 20 && !charging;
    if (int cells = has ? p.BatteryLifePercent * 2 + charging : -1; cells != ui.cells || ui.first) {
        ui.cells = cells;
        Show(ui.battery, has);
        if (has) {
            int n = (int)std::lround(p.BatteryLifePercent / 100. * 7);
            ui.cell.Data(Shape(kIcons.at(charging ? L"battery_charging_full" : n == 7 ? L"battery_full" : L"battery_" + std::to_wstring(n) + L"_bar")));
            ui.cell.Fill(Ink(low ? L"alarm" : L"accent")); ui.percent.Foreground(Ink(low ? L"alarm" : L"ink"));
            ui.percent.Text(std::to_wstring(p.BatteryLifePercent) + L"%");
        }
    }
    for (int i = 3; i < 6; i++) Show(ui.buttons[i].first, news.helper);
    if (ui.sent && GetTickCount64() - ui.sent > 10000) Close();
    double done = !quiet ? s.Now() : has ? p.BatteryLifePercent / 100. : 0; // with no song the ring is the battery
    ui.done.Stroke(Ink(quiet && low ? L"alarm" : L"accent"));
    DoubleCollection dash;
    dash.Append(done * kRing / kRingWidth); dash.Append(1000);
    ui.done.StrokeDashArray(dash);
    ui.done.Opacity(done > 0 ? 1 : 0);
    if (ui.first) { ui.first = false; Open(); }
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
        MSG* m = (MSG*)l;
        if (Asking() && m->message >= WM_KEYFIRST && m->message <= WM_KEYLAST) { // Escape and Enter cancel, the rest do nothing: none opens the PIN
            if (w == PM_REMOVE && m->message == WM_KEYDOWN && (m->wParam == VK_ESCAPE || m->wParam == VK_RETURN) && !ui.sent) Try(L"close", Close);
            m->message = WM_NULL;
        } else Try(L"tick", Tick);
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
