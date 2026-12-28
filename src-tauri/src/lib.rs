// Rinci 1.0.0 — kelola & hapus aplikasi di CachyOS.
// Data nyata: database lokal pacman, flatpak, AppImage, desktop entry.
// Penghapusan paket sistem lewat terminal + sudo (tanpa agen polkit,
// kata sandi tidak pernah diminta/disimpan aplikasi ini).
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

// ---------------- helpers umum ----------------
fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_default())
}
fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".config"))
        .join("rinci")
}
fn data_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".local/share"))
        .join("rinci")
}
fn now_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
fn b64(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for c in data.chunks(3) {
        let n = ((c[0] as u32) << 16)
            | ((*c.get(1).unwrap_or(&0) as u32) << 8)
            | (*c.get(2).unwrap_or(&0) as u32);
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}
/// Normalisasi nama untuk pencocokan folder: huruf kecil, hanya alfanumerik.
pub fn norm(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}
/// Nama paket pacman yang aman: ^[a-z0-9@._+-]+$
pub fn valid_pkg(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "@._+-".contains(c))
        && !s.starts_with('-')
}
/// Id flatpak yang aman (reverse-DNS).
pub fn valid_flatpak_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 255
        && s.contains('.')
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
        && !s.starts_with('-')
}
/// Path harus di bawah $HOME dan bukan $HOME itu sendiri (tanpa symlink final).
pub fn valid_home_path(p: &Path, home: &Path) -> bool {
    if home.as_os_str().is_empty() || p == home {
        return false;
    }
    // tolak komponen .. secara leksikal
    if p.components().any(|c| c.as_os_str() == "..") {
        return false;
    }
    p.starts_with(home) && p != home
}
/// Ukuran rekursif dengan batas jumlah entri agar UI tidak macet.
fn dir_size(path: &Path, budget: &mut u64) -> u64 {
    let md = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(_) => return 0,
    };
    if md.file_type().is_symlink() {
        return 0;
    }
    if md.is_file() {
        return md.len();
    }
    if !md.is_dir() {
        return 0;
    }
    let mut total = 0u64;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let rd = match fs::read_dir(&dir) {
            Ok(r) => r,
            Err(_) => continue,
        };
        for e in rd.flatten() {
            if *budget == 0 {
                return total;
            }
            *budget -= 1;
            let ft = match e.file_type() {
                Ok(f) => f,
                Err(_) => continue,
            };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                stack.push(e.path());
            } else if ft.is_file() {
                if let Ok(m) = e.metadata() {
                    total += m.len();
                }
            }
        }
    }
    total
}
fn path_size(path: &Path) -> u64 {
    let mut budget = 30_000u64;
    dir_size(path, &mut budget)
}
fn mtime_ts(path: &Path) -> i64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
/// Parse ukuran manusia dari flatpak, mis. "882.4 MB", "1.2 GB", "512 kB".
pub fn parse_human_size(s: &str) -> u64 {
    let s = s.trim().replace(',', ".");
    let mut num = String::new();
    let mut unit = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() || c == '.' {
            if unit.is_empty() {
                num.push(c);
            }
        } else if c.is_ascii_alphabetic() {
            unit.push(c);
        }
    }
    let v: f64 = num.parse().unwrap_or(0.0);
    let mult: f64 = match unit.to_lowercase().as_str() {
        "b" => 1.0,
        "kb" | "kib" => 1024.0,
        "mb" | "mib" => 1024.0 * 1024.0,
        "gb" | "gib" => 1024.0 * 1024.0 * 1024.0,
        "tb" | "tib" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => 1.0,
    };
    (v * mult) as u64
}

// ---------------- model ----------------
#[derive(Serialize, Clone, Default)]
pub struct LocalFile {
    kind: String, // Cache | Konfigurasi | Data
    path: String,
    size: u64,
}
#[derive(Serialize, Clone, Default)]
pub struct App {
    id: String,
    name: String,
    version: String,
    source: String, // Pacman | AUR | Flatpak | AppImage | Lokal
    package: String,
    publisher: String,
    category: String,
    desc: String,
    installed_ts: i64,
    size_app: u64,
    size_cache: u64,
    size_data: u64,
    icon: String, // data URI atau kosong (monogram)
    deps: Vec<String>,
    required_by: Vec<String>,
    local_files: Vec<LocalFile>,
    cache_paths: Vec<String>,
    exec_path: String,
    desktop_path: String,
}
#[derive(Serialize, Clone, Default)]
pub struct Orphan {
    name: String,
    version: String,
    desc: String,
    size: u64,
}
#[derive(Serialize, Clone, Default)]
pub struct Leftover {
    id: String,
    name: String,
    kind: String, // Cache | Konfigurasi
    path: String,
    size: u64,
    note: String,
}
#[derive(Serialize, Default)]
pub struct ScanResult {
    apps: Vec<App>,
    orphans: Vec<Orphan>,
    leftovers: Vec<Leftover>,
    os_name: String,
    session: String,
    total_bytes: u64,
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Config {
    light: bool,
    show_orphans: bool,
    protect_config: bool,
}
impl Default for Config {
    fn default() -> Self {
        Config { light: false, show_orphans: true, protect_config: false }
    }
}
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct HistoryEntry {
    ts: i64,
    name: String,
    source: String,
    freed: u64,
    status: String, // selesai | tidak selesai
}

// ---------------- pacman ----------------
#[derive(Default, Clone)]
struct Pkg {
    name: String,
    version: String,
    desc: String,
    url: String,
    size: u64,
    install_ts: i64,
    depends: Vec<String>,
    provides: Vec<String>,
}
/// Parse isi berkas desc database lokal pacman.
pub(crate) fn parse_desc(text: &str) -> Pkg {
    let mut p = Pkg::default();
    let mut key = String::new();
    for line in text.lines() {
        let line = line.trim_end();
        if line.starts_with('%') && line.ends_with('%') && line.len() > 2 {
            key = line[1..line.len() - 1].to_string();
            continue;
        }
        if line.is_empty() {
            continue;
        }
        match key.as_str() {
            "NAME" => p.name = line.to_string(),
            "VERSION" => p.version = line.to_string(),
            "DESC" => p.desc = line.to_string(),
            "URL" => p.url = line.to_string(),
            "SIZE" => p.size = line.parse().unwrap_or(0),
            "INSTALLDATE" => p.install_ts = line.parse().unwrap_or(0),
            "DEPENDS" => p.depends.push(strip_dep(line)),
            "PROVIDES" => p.provides.push(strip_dep(line)),
            _ => {}
        }
    }
    p
}
fn strip_dep(s: &str) -> String {
    s.split(['<', '>', '=']).next().unwrap_or(s).trim().to_string()
}
fn pacman_db() -> (HashMap<String, Pkg>, HashMap<String, String>) {
    // (paket per nama, path berkas -> nama paket untuk applications & bin)
    let mut pkgs = HashMap::new();
    let mut file_owner: HashMap<String, String> = HashMap::new();
    let base = Path::new("/var/lib/pacman/local");
    let rd = match fs::read_dir(base) {
        Ok(r) => r,
        Err(_) => return (pkgs, file_owner),
    };
    for e in rd.flatten() {
        let dir = e.path();
        if !dir.is_dir() {
            continue;
        }
        let desc = match fs::read_to_string(dir.join("desc")) {
            Ok(d) => d,
            Err(_) => continue,
        };
        let pkg = parse_desc(&desc);
        if pkg.name.is_empty() {
            continue;
        }
        if let Ok(files) = fs::read_to_string(dir.join("files")) {
            let mut in_files = false;
            for line in files.lines() {
                if line == "%FILES%" {
                    in_files = true;
                    continue;
                }
                if line.starts_with('%') {
                    in_files = false;
                    continue;
                }
                if in_files
                    && (line.starts_with("usr/share/applications/")
                        || line.starts_with("usr/bin/")
                        || line.starts_with("usr/local/bin/"))
                    && !line.ends_with('/')
                {
                    file_owner.insert(line.to_string(), pkg.name.clone());
                }
            }
        }
        pkgs.insert(pkg.name.clone(), pkg);
    }
    (pkgs, file_owner)
}
fn pacman_query(args: &[&str]) -> Vec<String> {
    Command::new("pacman")
        .args(args)
        .output()
        .ok()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

// ---------------- desktop entry ----------------
#[derive(Default, Clone)]
struct Desktop {
    path: PathBuf,
    name: String,
    exec: String,
    icon: String,
    categories: String,
    comment: String,
}
pub(crate) fn parse_desktop(text: &str) -> Option<Desktop> {
    let mut d = Desktop::default();
    let mut in_entry = false;
    let mut name_id = String::new();
    let mut no_display = false;
    let mut hidden = false;
    let mut is_app = true;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        let (k, v) = match line.split_once('=') {
            Some((k, v)) => (k.trim(), v.trim()),
            None => continue,
        };
        match k {
            "Name" => d.name = v.to_string(),
            "Name[id]" => name_id = v.to_string(),
            "Exec" => d.exec = v.to_string(),
            "Icon" => d.icon = v.to_string(),
            "Categories" => d.categories = v.to_string(),
            "Comment" => d.comment = v.to_string(),
            "NoDisplay" => no_display = v.eq_ignore_ascii_case("true"),
            "Hidden" => hidden = v.eq_ignore_ascii_case("true"),
            "Type" => is_app = v == "Application",
            _ => {}
        }
    }
    if !name_id.is_empty() {
        d.name = name_id;
    }
    if d.name.is_empty() || d.exec.is_empty() || no_display || hidden || !is_app {
        return None;
    }
    Some(d)
}
fn exec_binary(exec: &str) -> String {
    // token pertama, buang env VAR=val dan kutip
    for tok in exec.split_whitespace() {
        let t = tok.trim_matches('"');
        if t.contains('=') && !t.starts_with('/') && !t.starts_with('~') {
            continue; // env assignment
        }
        if t == "env" {
            continue;
        }
        return t.to_string();
    }
    String::new()
}
fn category_id(cats: &str) -> String {
    let has = |s: &str| cats.split(';').any(|c| c == s);
    if has("WebBrowser") || has("Network") {
        "Internet".into()
    } else if has("Office") {
        "Perkantoran".into()
    } else if has("Graphics") {
        "Grafis".into()
    } else if has("AudioVideo") || has("Audio") || has("Video") {
        "Multimedia".into()
    } else if has("Development") {
        "Pengembangan".into()
    } else if has("Game") {
        "Permainan".into()
    } else if has("Education") {
        "Pendidikan".into()
    } else if has("Settings") {
        "Pengaturan".into()
    } else if has("FileManager") {
        "Berkas".into()
    } else if has("System") {
        "Sistem".into()
    } else if has("Utility") {
        "Utilitas".into()
    } else {
        "Aplikasi".into()
    }
}
fn publisher_from_url(url: &str) -> String {
    let host = url
        .split("://")
        .nth(1)
        .unwrap_or("")
        .split('/')
        .next()
        .unwrap_or("")
        .trim_start_matches("www.");
    if host.is_empty() {
        return String::new();
    }
    let parts: Vec<&str> = host.split('.').collect();
    let label = if parts.len() >= 2 { parts[parts.len() - 2] } else { parts[0] };
    let mut c = label.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

// ---------------- ikon ----------------
fn icon_index() -> HashMap<String, (u8, PathBuf)> {
    // nama ikon (tanpa ekstensi) -> (prioritas, path); png besar lebih diutamakan
    let mut idx: HashMap<String, (u8, PathBuf)> = HashMap::new();
    let h = home();
    let roots: Vec<PathBuf> = vec![
        h.join(".local/share/icons"),
        h.join(".icons"),
        h.join(".local/share/flatpak/exports/share/icons"),
        PathBuf::from("/var/lib/flatpak/exports/share/icons"),
        PathBuf::from("/usr/share/icons"),
        PathBuf::from("/usr/share/pixmaps"),
    ];
    for root in roots {
        let mut stack: Vec<(PathBuf, u8)> = vec![(root.clone(), 0)];
        while let Some((dir, depth)) = stack.pop() {
            if depth > 5 {
                continue;
            }
            let rd = match fs::read_dir(&dir) {
                Ok(r) => r,
                Err(_) => continue,
            };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    // hanya hicolor/<ukuran>/apps + pixmaps, demi kecepatan
                    let name = e.file_name().to_string_lossy().to_lowercase();
                    if depth == 0 && name != "hicolor" && !root.ends_with("pixmaps") {
                        continue;
                    }
                    if depth == 1
                        && !["48x48", "64x64", "96x96", "128x128", "256x256", "512x512", "scalable"]
                            .contains(&name.as_str())
                    {
                        continue;
                    }
                    if depth == 2 && name != "apps" {
                        continue;
                    }
                    if depth > 2 {
                        continue;
                    }
                    stack.push((p, depth + 1));
                } else if p.is_file() {
                    let fname = e.file_name().to_string_lossy().to_string();
                    let (stem, ext) = match fname.rsplit_once('.') {
                        Some((s, x)) => (s.to_string(), x.to_lowercase()),
                        None => continue,
                    };
                    if ext != "png" && ext != "svg" {
                        continue;
                    }
                    let path_str = p.to_string_lossy().to_string();
                    let prio: u8 = if path_str.contains("/128x128/") {
                        90
                    } else if path_str.contains("/256x256/") {
                        85
                    } else if path_str.contains("/64x64/") {
                        80
                    } else if path_str.contains("/512x512/") {
                        70
                    } else if path_str.contains("/48x48/") {
                        60
                    } else if ext == "svg" {
                        50
                    } else {
                        40
                    };
                    let ent = idx.entry(stem).or_insert((0, PathBuf::new()));
                    if prio > ent.0 {
                        *ent = (prio, p);
                    }
                }
            }
        }
    }
    idx
}
fn icon_data_uri(icon: &str, idx: &HashMap<String, (u8, PathBuf)>) -> String {
    if icon.is_empty() {
        return String::new();
    }
    let path: Option<PathBuf> = if icon.starts_with('/') {
        Some(PathBuf::from(icon))
    } else {
        let stem = icon.rsplit('/').next().unwrap_or(icon);
        let stem = stem
            .strip_suffix(".png")
            .or_else(|| stem.strip_suffix(".svg"))
            .unwrap_or(stem);
        idx.get(stem).map(|(_, p)| p.clone())
    };
    let path = match path {
        Some(p) if p.exists() => p,
        _ => return String::new(),
    };
    let data = match fs::read(&path) {
        Ok(d) if d.len() <= 600_000 => d,
        _ => return String::new(),
    };
    let mime = if path.extension().map(|e| e == "svg").unwrap_or(false) {
        "image/svg+xml"
    } else {
        "image/png"
    };
    format!("data:{};base64,{}", mime, b64(&data))
}

// ---------------- berkas lokal (cache/config/data) ----------------
/// Alias folder yang dikenal untuk paket/nama tertentu (norm -> daftar nama folder norm).
fn known_aliases(key_norm: &str) -> &'static [&'static str] {
    match key_norm {
        "brave" | "bravebin" | "bravebrowser" => &["bravesoftware", "brave"],
        "firefox" | "firefoxbin" => &["mozilla", "firefox"],
        "chromium" => &["chromium"],
        "googlechrome" | "googlechromestable" => &["googlechrome", "google"],
        "steam" => &["steam"],
        "spotify" => &["spotify"],
        "discord" => &["discord"],
        "vesktop" => &["vesktop"],
        "obsidian" => &["obsidian"],
        "vlc" => &["vlc"],
        "code" | "visualstudiocode" | "visualstudiocodebin" => &["code"],
        "telegramdesktop" | "telegram" => &["telegramdesktop", "telegram"],
        "signaldesktop" | "signal" => &["signal", "signaldesktop"],
        "libreoffice" | "libreofficefresh" | "libreofficefreshen" => &["libreoffice"],
        "thunderbird" => &["thunderbird", "mozillathunderbird"],
        "kitty" => &["kitty"],
        "obs" | "obsstudio" => &["obsstudio", "obs"],
        "gimp" => &["gimp"],
        "blender" => &["blender"],
        "zed" => &["zed"],
        "antigravity" => &["antigravity"],
        "protonvpn" | "protonvpngtkapp" => &["protonvpn", "proton"],
        _ => &[],
    }
}
struct DirEntryInfo {
    name: String,
    path: PathBuf,
    size: u64,
}
fn list_dir_sizes(dir: &Path) -> Vec<DirEntryInfo> {
    let mut entries: Vec<(String, PathBuf)> = Vec::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let ft = match e.file_type() {
                Ok(f) => f,
                Err(_) => continue,
            };
            if ft.is_symlink() {
                continue;
            }
            entries.push((e.file_name().to_string_lossy().to_string(), e.path()));
        }
    }
    // ukur paralel: folder cache bisa ribuan berkas
    let chunks: Vec<Vec<(String, PathBuf)>> = {
        let mut c: Vec<Vec<(String, PathBuf)>> = vec![Vec::new(); 4];
        for (i, e) in entries.into_iter().enumerate() {
            c[i % 4].push(e);
        }
        c
    };
    let mut out = Vec::new();
    std::thread::scope(|scope| {
        let handles: Vec<_> = chunks
            .into_iter()
            .map(|chunk| {
                scope.spawn(move || {
                    chunk
                        .into_iter()
                        .map(|(name, path)| DirEntryInfo {
                            size: path_size(&path),
                            name,
                            path,
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        for h in handles {
            if let Ok(v) = h.join() {
                out.extend(v);
            }
        }
    });
    out
}
fn list_dir_sizes_filtered(dir: &Path, keys: &HashSet<String>) -> Vec<DirEntryInfo> {
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let ft = match e.file_type() {
                Ok(f) => f,
                Err(_) => continue,
            };
            if ft.is_symlink() || !ft.is_dir() {
                continue;
            }
            let name = e.file_name().to_string_lossy().to_string();
            if !entry_matches(&norm(&name), keys) {
                continue;
            }
            out.push(DirEntryInfo {
                size: path_size(&e.path()),
                name,
                path: e.path(),
            });
        }
    }
    out
}
fn entry_matches(entry_norm: &str, keys: &HashSet<String>) -> bool {
    if keys.contains(entry_norm) {
        return true;
    }
    for k in keys {
        if k.len() >= 4 && entry_norm.starts_with(k.as_str()) && entry_norm.len() - k.len() <= 8 {
            return true;
        }
    }
    false
}
fn app_keys(app: &App) -> HashSet<String> {
    let mut keys = HashSet::new();
    for s in [&app.package, &app.name] {
        let n = norm(s);
        if n.len() >= 3 {
            keys.insert(n.clone());
            for a in known_aliases(&n) {
                keys.insert(a.to_string());
            }
            // buang akhiran -bin/-git/-appimage
            for suf in ["bin", "git", "appimage"] {
                if let Some(stripped) = n.strip_suffix(suf) {
                    if stripped.len() >= 3 {
                        keys.insert(stripped.to_string());
                        for a in known_aliases(stripped) {
                            keys.insert(a.to_string());
                        }
                    }
                }
            }
        }
    }
    let bin = Path::new(&app.exec_path)
        .file_name()
        .map(|f| norm(&f.to_string_lossy()))
        .unwrap_or_default();
    const LAUNCHER_KEYS: &[&str] = &[
        "waydroid", "steam", "wine", "wine64", "flatpak", "lutris", "heroic",
        "bottles", "java", "sh", "bash", "env", "xdgopen", "gio", "gtklaunch",
        "python", "python3",
    ];
    if bin.len() >= 3 && !LAUNCHER_KEYS.contains(&bin.as_str()) {
        keys.insert(bin.clone());
        for a in known_aliases(&bin) {
            keys.insert(a.to_string());
        }
    }
    keys
}

// ---------------- sisa berkas ----------------
const LEFTOVER_EXCLUDE_PREFIX: &[&str] = &[
    "fontconfig", "mesa", "gtk-", "kde", "dconf", "pulse", "systemd", "autostart",
    "gstreamer", "pipewire", "wireplumber", "xdg-", "enchant", "procps", "niri",
    "font", "icon", "mime", "recently", "user-dirs", "dolphin", "plasma", "kwin",
    "balo", "akonadi", "kactivity", "kscreen", "kded", "kwallet", "gnome", "glib",
    "gvfs", "ibus", "fcitx", "mozilla", "thunderbird", "chromium", "google-chrome",
    "BraveSoftware", "microsoft", "Code", "zed", "antigravity", "spotify", "discord",
    "vesktop", "obsidian", "Steam", "steam", "vlc", "kitty", "rinci", "grove",
    "sona", "pulse-app", "markrust", "hicolor", "applications", "flatpak", "Trash",
    "keyrings", "evolution", "nautilus", "tumbler", "thumbnails", "samba", "cups",
    "libreoffice", "gimp", "blender", "obs-studio", "telegram", "signal", "proton",
    "yay", "paru", "pacman", "cargo", "rustup", "npm", "node", "pip", "uv", "go",
    "JetBrains", "android", "gradle", "m2", "nuget", "wine", "bottles", "lutris",
    "heroic", "itch", "epic", "gog", "origin", "ea", "ubisoft", "rockstar",
    "pnpm", "yarn", "tracker", "huggingface", "typescript", "selenium", "sddm",
    "radv", "spicetify", "hyperframes", "playwright", "ms-playwright", "puppeteer",
    "electron", "deno", "bun", "node-gyp", "go-build", "zig", "ccache", "sccache",
    "at-spi", "zeitgeist", "krunner", "discover", "packagekit", "appstream",
    "fwupd", "colord", "mozc", "anthy", "speech-dispatcher", "snap", "keyring",
    "zenoffice", "genoffice", "misterdownloadmanager", "mendeley",
];
pub fn leftover_excluded(name: &str) -> bool {
    let lower = name.to_lowercase();
    if lower.starts_with('.') {
        return true;
    }
    LEFTOVER_EXCLUDE_PREFIX
        .iter()
        .any(|p| lower.starts_with(&p.to_lowercase()))
}
fn compute_leftovers(
    cache_entries: &[DirEntryInfo],
    config_entries: &[DirEntryInfo],
    installed_keys: &HashSet<String>,
) -> Vec<Leftover> {
    let mut out = Vec::new();
    for (entries, kind, note) in [
        (cache_entries, "Cache", "Cache aplikasi yang tidak terpasang"),
        (config_entries, "Konfigurasi", "Konfigurasi aplikasi yang tidak terpasang"),
    ] {
        for e in entries {
            if !e.path.is_dir() || e.size < 512 * 1024 {
                continue;
            }
            if leftover_excluded(&e.name) {
                continue;
            }
            let en = norm(&e.name);
            if en.len() < 3 || entry_matches(&en, installed_keys) {
                continue;
            }
            out.push(Leftover {
                id: e.path.to_string_lossy().to_string(),
                name: e.name.clone(),
                kind: kind.to_string(),
                path: e.path.to_string_lossy().to_string(),
                size: e.size,
                note: note.to_string(),
            });
        }
    }
    out.sort_by(|a, b| b.size.cmp(&a.size));
    out.truncate(30);
    out
}

// ---------------- pemindaian ----------------
fn os_and_session() -> (String, String) {
    let mut os = "Linux".to_string();
    if let Ok(text) = fs::read_to_string("/etc/os-release") {
        for line in text.lines() {
            if let Some(v) = line.strip_prefix("NAME=") {
                os = v.trim_matches('"').trim_end_matches(" Linux").to_string();
            }
        }
    }
    let de = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let de = de.split(':').next().unwrap_or("").trim().to_string();
    let de_cap = if de.is_empty() {
        String::new()
    } else {
        let mut c = de.chars();
        c.next().unwrap().to_uppercase().collect::<String>() + c.as_str()
    };
    let st = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
    let st_cap = if st.is_empty() {
        String::new()
    } else {
        let mut c = st.chars();
        c.next().unwrap().to_uppercase().collect::<String>() + c.as_str()
    };
    let session = [de_cap, st_cap]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    (os, if session.is_empty() { "Wayland".into() } else { session })
}

fn scan_all() -> ScanResult {
    let h = home();
    // pekerjaan berat jalan paralel: db pacman, indeks ikon, ukuran cache/config
    let ((pkgs, file_owner), icons, cache_entries, config_entries) =
        std::thread::scope(|scope| {
            let a = scope.spawn(pacman_db);
            let b = scope.spawn(icon_index);
            let h2 = h.clone();
            let c = scope.spawn(move || {
                (
                    list_dir_sizes(&h2.join(".cache")),
                    list_dir_sizes(&h2.join(".config")),
                )
            });
            let (cache, config) = c.join().unwrap_or_default();
            (
                a.join().unwrap_or_default(),
                b.join().unwrap_or_default(),
                cache,
                config,
            )
        });
    let foreign: HashSet<String> = pacman_query(&["-Qm"])
        .iter()
        .filter_map(|l| l.split_whitespace().next().map(|s| s.to_string()))
        .collect();
    // reverse deps
    let mut provides_map: HashMap<String, String> = HashMap::new();
    for p in pkgs.values() {
        for prov in &p.provides {
            provides_map.insert(prov.clone(), p.name.clone());
        }
    }
    let mut required_by: HashMap<String, Vec<String>> = HashMap::new();
    for p in pkgs.values() {
        for d in &p.depends {
            let target = provides_map.get(d).cloned().unwrap_or_else(|| d.clone());
            if target != p.name {
                required_by.entry(target).or_default().push(p.name.clone());
            }
        }
    }
    // flatpak
    #[derive(Clone)]
    struct Flat {
        id: String,
        name: String,
        version: String,
        size: u64,
        user: bool,
    }
    let mut flats: Vec<Flat> = Vec::new();
    if let Ok(o) = Command::new("flatpak")
        .args(["list", "--app", "--columns=application,name,version,installation,size"])
        .output()
    {
        for line in String::from_utf8_lossy(&o.stdout).lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() >= 4 && valid_flatpak_id(cols[0].trim()) {
                flats.push(Flat {
                    id: cols[0].trim().to_string(),
                    name: cols[1].trim().to_string(),
                    version: cols[2].trim().to_string(),
                    user: cols[3].trim() == "user",
                    size: if cols.len() >= 5 { parse_human_size(cols[4]) } else { 0 },
                });
            }
        }
    }
    let flat_by_id: HashMap<String, Flat> =
        flats.iter().map(|f| (f.id.clone(), f.clone())).collect();

    // desktop entries: lokal menimpa sistem (basename sama)
    let app_dirs: Vec<PathBuf> = vec![
        h.join(".local/share/applications"),
        h.join(".local/share/flatpak/exports/share/applications"),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        PathBuf::from("/usr/share/applications"),
    ];
    let mut seen_base: HashSet<String> = HashSet::new();
    let mut desktops: Vec<Desktop> = Vec::new();
    for dir in &app_dirs {
        if let Ok(rd) = fs::read_dir(dir) {
            let mut paths: Vec<PathBuf> = rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().map(|e| e == "desktop").unwrap_or(false))
                .collect();
            paths.sort();
            for p in paths {
                let base = p.file_name().unwrap_or_default().to_string_lossy().to_string();
                if !seen_base.insert(base) {
                    continue;
                }
                if let Ok(text) = fs::read_to_string(&p) {
                    if let Some(mut d) = parse_desktop(&text) {
                        d.path = p;
                        desktops.push(d);
                    }
                }
            }
        }
    }

    let mut apps: Vec<App> = Vec::new();
    let mut claimed_appimages: HashSet<String> = HashSet::new();

    for d in &desktops {
        let base = d
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .trim_end_matches(".desktop")
            .to_string();
        let bin = exec_binary(&d.exec);
        let mut app = App {
            name: d.name.clone(),
            category: category_id(&d.categories),
            desc: d.comment.clone(),
            desktop_path: d.path.to_string_lossy().to_string(),
            exec_path: bin.clone(),
            ..Default::default()
        };
        // Flatpak?
        let flat_id = if flat_by_id.contains_key(&base) {
            Some(base.clone())
        } else if bin.contains("flatpak") {
            d.exec
                .split_whitespace()
                .find(|t| flat_by_id.contains_key(*t))
                .map(|s| s.to_string())
        } else {
            None
        };
        if let Some(fid) = flat_id {
            let f = &flat_by_id[&fid];
            app.source = "Flatpak".into();
            app.package = fid.clone();
            app.version = f.version.clone();
            app.size_app = f.size;
            if app.name.is_empty() {
                app.name = f.name.clone();
            }
            let parts: Vec<&str> = fid.split('.').collect();
            if parts.len() >= 2 {
                let label = parts[1];
                let mut c = label.chars();
                app.publisher = c.next().map(|x| x.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
            }
            let base_dir = if f.user {
                h.join(".local/share/flatpak/app").join(&fid)
            } else {
                PathBuf::from("/var/lib/flatpak/app").join(&fid)
            };
            app.installed_ts = mtime_ts(&base_dir);
            app.id = format!("flatpak:{}", fid);
        } else if bin.to_lowercase().ends_with(".appimage")
            || d.exec.to_lowercase().contains(".appimage")
        {
            // AppImage
            let img_path = if bin.to_lowercase().ends_with(".appimage") {
                bin.clone()
            } else {
                d.exec
                    .split_whitespace()
                    .find(|t| t.to_lowercase().contains(".appimage"))
                    .unwrap_or("")
                    .trim_matches('"')
                    .to_string()
            };
            let img_path = img_path.replace("~", &h.to_string_lossy());
            claimed_appimages.insert(img_path.clone());
            app.source = "AppImage".into();
            app.package = Path::new(&img_path)
                .file_name()
                .map(|f| f.to_string_lossy().to_string())
                .unwrap_or_default();
            app.exec_path = img_path.clone();
            app.size_app = path_size(Path::new(&img_path));
            app.installed_ts = mtime_ts(Path::new(&img_path));
            app.id = format!("appimage:{}", img_path);
        } else {
            // Pacman / AUR lewat kepemilikan berkas
            let rel_desktop = d
                .path
                .strip_prefix("/")
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            let mut owner = file_owner.get(&rel_desktop).cloned();
            if owner.is_none() && pkgs.contains_key(&base) {
                owner = Some(base.clone());
            }
            if owner.is_none() {
                // Lewat binary, tapi launcher (waydroid/steam/wine/dll.) bukan
                // pemilik entri pintasannya — menghapus pintasan tidak boleh
                // menghapus paket launcher-nya.
                let bin_base = Path::new(&bin)
                    .file_name()
                    .map(|f| f.to_string_lossy().to_string())
                    .unwrap_or_default();
                const LAUNCHERS: &[&str] = &[
                    "waydroid", "steam", "wine", "wine64", "flatpak", "lutris",
                    "heroic", "bottles", "java", "sh", "bash", "env", "xdg-open",
                    "gio", "gtk-launch", "python", "python3",
                ];
                if !LAUNCHERS.contains(&bin_base.as_str()) {
                    let bin_rel = if bin.starts_with('/') {
                        bin.trim_start_matches('/').to_string()
                    } else {
                        format!("usr/bin/{}", bin)
                    };
                    let cand = file_owner.get(&bin_rel).cloned();
                    // Entri lokal hanya dipetakan bila nama binary = nama paket
                    // (pintasan khusus ke aplikasi sistem tetap dikenali).
                    if !d.path.starts_with(&h)
                        || cand.as_deref() == Some(bin_base.as_str())
                    {
                        owner = cand;
                    }
                }
            }
            if let Some(pkg_name) = owner {
                if let Some(p) = pkgs.get(&pkg_name) {
                    app.source = if foreign.contains(&pkg_name) { "AUR".into() } else { "Pacman".into() };
                    app.package = pkg_name.clone();
                    app.version = p.version.clone();
                    app.size_app = p.size;
                    app.installed_ts = p.install_ts;
                    if app.desc.is_empty() {
                        app.desc = p.desc.clone();
                    }
                    app.publisher = publisher_from_url(&p.url);
                    app.deps = p.depends.clone();
                    let mut rb = required_by.get(&pkg_name).cloned().unwrap_or_default();
                    rb.sort();
                    rb.dedup();
                    app.required_by = rb;
                    app.id = format!("pacman:{}:{}", pkg_name, base);
                }
            }
            if app.source.is_empty() {
                // Aplikasi lokal (binary di HOME / tanpa paket)
                app.source = "Lokal".into();
                app.package = base.clone();
                let bin_path = if bin.starts_with('/') || bin.starts_with('~') {
                    PathBuf::from(bin.replace('~', &h.to_string_lossy()))
                } else {
                    h.join(".local/bin").join(&bin)
                };
                if bin_path.exists() {
                    app.exec_path = bin_path.to_string_lossy().to_string();
                    app.size_app = path_size(&bin_path);
                    app.installed_ts = mtime_ts(&bin_path);
                } else {
                    app.installed_ts = mtime_ts(&d.path);
                }
                app.id = format!("lokal:{}", base);
            }
        }
        app.icon = icon_data_uri(&d.icon, &icons);
        apps.push(app);
    }

    // Flatpak tanpa desktop entry
    for f in &flats {
        if !apps.iter().any(|a| a.source == "Flatpak" && a.package == f.id) {
            let mut app = App {
                id: format!("flatpak:{}", f.id),
                name: if f.name.is_empty() { f.id.clone() } else { f.name.clone() },
                version: f.version.clone(),
                source: "Flatpak".into(),
                package: f.id.clone(),
                category: "Aplikasi".into(),
                size_app: f.size,
                ..Default::default()
            };
            app.icon = icon_data_uri(&f.id, &icons);
            apps.push(app);
        }
    }
    // AppImage tanpa desktop entry
    for dir in [h.join("Applications"), h.join(".local/bin"), h.clone()] {
        if let Ok(rd) = fs::read_dir(&dir) {
            for e in rd.flatten() {
                let p = e.path();
                let fname = e.file_name().to_string_lossy().to_string();
                if !fname.to_lowercase().ends_with(".appimage") || !p.is_file() {
                    continue;
                }
                let ps = p.to_string_lossy().to_string();
                if claimed_appimages.contains(&ps) {
                    continue;
                }
                let stem = fname.trim_end_matches(".AppImage").trim_end_matches(".appimage");
                let name = stem
                    .split(['-', '_'])
                    .next()
                    .unwrap_or(stem)
                    .to_string();
                apps.push(App {
                    id: format!("appimage:{}", ps),
                    name,
                    source: "AppImage".into(),
                    package: fname.clone(),
                    category: "Aplikasi".into(),
                    size_app: path_size(&p),
                    installed_ts: mtime_ts(&p),
                    exec_path: ps,
                    ..Default::default()
                });
            }
        }
    }

    // ukuran cache/config/data per aplikasi
    // share & dotdir HOME: hanya ukur yang namanya cocok aplikasi terpasang
    let all_keys: HashSet<String> = apps.iter().flat_map(|a| app_keys(a)).collect();
    let share_entries: Vec<DirEntryInfo> = list_dir_sizes_filtered(
        &h.join(".local/share"),
        &all_keys,
    );
    let mut home_dot: Vec<DirEntryInfo> = Vec::new();
    if let Ok(rd) = fs::read_dir(&h) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') && name.len() > 2 && e.path().is_dir() {
                if [".cache", ".config", ".local"].contains(&name.as_str()) {
                    continue;
                }
                let bare = name.trim_start_matches('.').to_string();
                if !entry_matches(&norm(&bare), &all_keys) {
                    continue;
                }
                home_dot.push(DirEntryInfo {
                    size: path_size(&e.path()),
                    name: bare,
                    path: e.path(),
                });
            }
        }
    }
    for app in apps.iter_mut() {
        if app.source == "Flatpak" {
            let var = h.join(".var/app").join(&app.package);
            for (sub, kind) in [("cache", "Cache"), ("config", "Konfigurasi"), ("data", "Data")] {
                let p = var.join(sub);
                if p.exists() {
                    let size = path_size(&p);
                    if kind == "Cache" {
                        app.size_cache += size;
                        app.cache_paths.push(p.to_string_lossy().to_string());
                    } else {
                        app.size_data += size;
                    }
                    app.local_files.push(LocalFile {
                        kind: kind.into(),
                        path: p.to_string_lossy().to_string(),
                        size,
                    });
                }
            }
            continue;
        }
        let keys = app_keys(app);
        for e in &cache_entries {
            if e.path.is_dir() && entry_matches(&norm(&e.name), &keys) {
                app.size_cache += e.size;
                app.cache_paths.push(e.path.to_string_lossy().to_string());
                app.local_files.push(LocalFile {
                    kind: "Cache".into(),
                    path: e.path.to_string_lossy().to_string(),
                    size: e.size,
                });
            }
        }
        for (entries, kind) in [(&config_entries, "Konfigurasi"), (&share_entries, "Data"), (&home_dot, "Data")] {
            for e in entries {
                if e.path.is_dir() && entry_matches(&norm(&e.name), &keys) {
                    app.size_data += e.size;
                    app.local_files.push(LocalFile {
                        kind: kind.into(),
                        path: e.path.to_string_lossy().to_string(),
                        size: e.size,
                    });
                }
            }
        }
        app.local_files.sort_by(|a, b| b.size.cmp(&a.size));
    }

    // paket yatim
    let orphans: Vec<Orphan> = pacman_query(&["-Qdtq"])
        .iter()
        .filter(|n| valid_pkg(n))
        .map(|n| {
            let p = pkgs.get(n);
            Orphan {
                name: n.clone(),
                version: p.map(|x| x.version.clone()).unwrap_or_default(),
                desc: p.map(|x| x.desc.clone()).unwrap_or_default(),
                size: p.map(|x| x.size).unwrap_or(0),
            }
        })
        .collect();

    // kunci semua yang terpasang untuk sisa berkas
    let mut installed_keys: HashSet<String> = HashSet::new();
    for name in pkgs.keys() {
        let n = norm(name);
        installed_keys.insert(n.clone());
        for a in known_aliases(&n) {
            installed_keys.insert(a.to_string());
        }
        for suf in ["bin", "git"] {
            if let Some(s) = n.strip_suffix(suf) {
                if s.len() >= 3 {
                    installed_keys.insert(s.to_string());
                    for a in known_aliases(s) {
                        installed_keys.insert(a.to_string());
                    }
                }
            }
        }
    }
    for app in &apps {
        for k in app_keys(app) {
            installed_keys.insert(k);
        }
        if app.source == "Flatpak" {
            if let Some(last) = app.package.rsplit('.').next() {
                installed_keys.insert(norm(last));
            }
        }
    }
    let leftovers = compute_leftovers(&cache_entries, &config_entries, &installed_keys);

    // total: ukuran paket unik + cache/data unik per path
    let mut seen_pkg: HashSet<String> = HashSet::new();
    let mut total: u64 = 0;
    let mut seen_local: HashSet<String> = HashSet::new();
    for app in &apps {
        let key = format!("{}:{}", app.source, app.package);
        if seen_pkg.insert(key) {
            total += app.size_app;
        }
        for lf in &app.local_files {
            if seen_local.insert(lf.path.clone()) {
                total += lf.size;
            }
        }
    }
    apps.sort_by(|a, b| {
        (b.size_app + b.size_cache + b.size_data)
            .cmp(&(a.size_app + a.size_cache + a.size_data))
    });
    let (os_name, session) = os_and_session();
    ScanResult { apps, orphans, leftovers, os_name, session, total_bytes: total }
}

// ---------------- Trash freedesktop ----------------
fn trash_info_encode(path: &Path) -> String {
    let mut out = String::new();
    for b in path.to_string_lossy().bytes() {
        let c = b as char;
        if c.is_ascii_alphanumeric() || "/._-~".contains(c) {
            out.push(c);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}
/// Pindah path ke Trash sistem (bisa dipulihkan). Hanya di bawah $HOME.
pub fn trash_path(path: &Path) -> Result<(), String> {
    let h = home();
    if !valid_home_path(path, &h) {
        return Err(format!("Path di luar folder rumah ditolak: {}", path.display()));
    }
    if fs::symlink_metadata(path).is_err() {
        return Err(format!("Berkas tidak ditemukan: {}", path.display()));
    }
    let trash = h.join(".local/share/Trash");
    let files = trash.join("files");
    let info = trash.join("info");
    fs::create_dir_all(&files).map_err(|e| e.to_string())?;
    fs::create_dir_all(&info).map_err(|e| e.to_string())?;
    let base = path
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_else(|| "berkas".into());
    let mut dest_name = base.clone();
    let mut n = 1;
    while files.join(&dest_name).exists() || info.join(format!("{}.trashinfo", dest_name)).exists() {
        n += 1;
        dest_name = format!("{}.{}", base, n);
    }
    // tanggal lokal sederhana dari epoch (UTC) — cukup untuk info trash
    let ts = now_ts();
    let (y, mo, d, hh, mm, ss) = epoch_to_ymd_hms(ts);
    let info_text = format!(
        "[Trash Info]\nPath={}\nDeletionDate={:04}-{:02}-{:02}T{:02}:{:02}:{:02}\n",
        trash_info_encode(path),
        y, mo, d, hh, mm, ss
    );
    fs::write(info.join(format!("{}.trashinfo", dest_name)), info_text)
        .map_err(|e| e.to_string())?;
    match fs::rename(path, files.join(&dest_name)) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = fs::remove_file(info.join(format!("{}.trashinfo", dest_name)));
            Err(format!("Gagal memindah ke Trash: {}", e))
        }
    }
}
fn epoch_to_ymd_hms(ts: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = ts.div_euclid(86400);
    let secs = ts.rem_euclid(86400);
    let (hh, mm, ss) = ((secs / 3600) as u32, ((secs % 3600) / 60) as u32, (secs % 60) as u32);
    // algoritma civil-from-days (Howard Hinnant)
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d, hh, mm, ss)
}

// ---------------- config & riwayat ----------------
fn load_config() -> Config {
    fs::read_to_string(config_dir().join("config.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}
fn save_config(c: &Config) -> Result<(), String> {
    fs::create_dir_all(config_dir()).map_err(|e| e.to_string())?;
    fs::write(
        config_dir().join("config.json"),
        serde_json::to_string_pretty(c).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}
fn load_history() -> Vec<HistoryEntry> {
    fs::read_to_string(data_dir().join("history.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}
fn record_history(entries: Vec<HistoryEntry>) {
    let mut hist = load_history();
    hist.extend(entries);
    if hist.len() > 500 {
        let cut = hist.len() - 500;
        hist.drain(..cut);
    }
    let _ = fs::create_dir_all(data_dir());
    if let Ok(text) = serde_json::to_string_pretty(&hist) {
        let _ = fs::write(data_dir().join("history.json"), text);
    }
}

// ---------------- penghapusan ----------------
#[derive(Deserialize, Clone)]
pub struct RemoveItem {
    name: String,
    source: String,
    package: String,
    size_app: u64,
    size_cache: u64,
    cache_paths: Vec<String>,
    exec_path: String,
    desktop_path: String,
}
#[derive(Serialize, Default)]
pub struct RemoveResult {
    done: Vec<HistoryEntry>,
    pending_packages: Vec<String>,
    pending_names: Vec<String>,
    pending_freed: u64,
    pending_cache_paths: Vec<String>,
    command: String,
    errors: Vec<String>,
}
fn spawn_terminal_pacman(packages: &[String]) -> Result<String, String> {
    for p in packages {
        if !valid_pkg(p) {
            return Err(format!("Nama paket tidak valid: {}", p));
        }
    }
    let cmd = format!("sudo pacman -R -- {}", packages.join(" "));
    let script = format!(
        "{}; s=$?; echo; if [ $s -eq 0 ]; then echo 'Penghapusan selesai. Rinci akan mencatatnya di riwayat.'; else echo \"Penghapusan gagal atau dibatalkan (kode $s).\"; fi; read -r -p 'Tekan Enter untuk menutup terminal...' _",
        cmd
    );
    let terminals: Vec<(String, Vec<String>)> = {
        let mut v: Vec<(String, Vec<String>)> = Vec::new();
        v.push(("kitty".into(), vec!["--title".into(), "Rinci — Hapus paket".into(), "-e".into(), "bash".into(), "-c".into(), script.clone()]));
        if let Ok(t) = std::env::var("TERMINAL") {
            if !t.is_empty() {
                v.push((t, vec!["-e".into(), "bash".into(), "-c".into(), script.clone()]));
            }
        }
        v.push(("xterm".into(), vec!["-e".into(), "bash".into(), "-c".into(), script]));
        v
    };
    for (bin, args) in terminals {
        match Command::new(&bin)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(_) => return Ok(cmd),
            Err(_) => continue,
        }
    }
    Err("Tidak menemukan terminal (kitty/xterm) untuk menjalankan sudo pacman.".into())
}

fn do_remove(items: Vec<RemoveItem>, delete_cache: bool) -> RemoveResult {
    let mut res = RemoveResult::default();
    let mut pacman_pkgs: Vec<String> = Vec::new();
    for item in &items {
        match item.source.as_str() {
            "Pacman" | "AUR" => {
                if valid_pkg(&item.package) {
                    if !pacman_pkgs.contains(&item.package) {
                        pacman_pkgs.push(item.package.clone());
                    }
                    res.pending_names.push(item.name.clone());
                    res.pending_freed += item.size_app;
                    if delete_cache {
                        res.pending_freed += item.size_cache;
                        res.pending_cache_paths.extend(item.cache_paths.clone());
                    }
                } else {
                    res.errors.push(format!("Nama paket tidak valid: {}", item.package));
                }
            }
            "Flatpak" => {
                if !valid_flatpak_id(&item.package) {
                    res.errors.push(format!("Id Flatpak tidak valid: {}", item.package));
                    continue;
                }
                let out = Command::new("flatpak")
                    .args(["uninstall", "-y", "--", &item.package])
                    .output();
                match out {
                    Ok(o) if o.status.success() => {
                        let mut freed = item.size_app;
                        if delete_cache {
                            for p in &item.cache_paths {
                                if trash_path(Path::new(p)).is_ok() {
                                    freed += item.size_cache;
                                    break;
                                }
                            }
                        }
                        res.done.push(HistoryEntry {
                            ts: now_ts(),
                            name: item.name.clone(),
                            source: item.source.clone(),
                            freed,
                            status: "selesai".into(),
                        });
                    }
                    Ok(o) => res.errors.push(format!(
                        "flatpak uninstall {} gagal: {}",
                        item.package,
                        String::from_utf8_lossy(&o.stderr).trim()
                    )),
                    Err(e) => res.errors.push(format!("flatpak tidak bisa dijalankan: {}", e)),
                }
            }
            "AppImage" | "Lokal" => {
                let mut freed = 0u64;
                let mut ok_any = false;
                // berkas utama (AppImage / binary lokal) ke Trash
                if !item.exec_path.is_empty() {
                    let p = Path::new(&item.exec_path);
                    if valid_home_path(p, &home()) && p.exists() {
                        match trash_path(p) {
                            Ok(()) => {
                                freed += item.size_app;
                                ok_any = true;
                            }
                            Err(e) => res.errors.push(e),
                        }
                    }
                }
                // desktop entry lokal
                if !item.desktop_path.is_empty() {
                    let p = Path::new(&item.desktop_path);
                    if valid_home_path(p, &home()) && p.exists() {
                        if trash_path(p).is_ok() {
                            ok_any = true;
                        }
                    }
                }
                if delete_cache {
                    let mut cache_freed = false;
                    for p in &item.cache_paths {
                        if trash_path(Path::new(p)).is_ok() {
                            cache_freed = true;
                        }
                    }
                    if cache_freed {
                        freed += item.size_cache;
                    }
                }
                if ok_any {
                    res.done.push(HistoryEntry {
                        ts: now_ts(),
                        name: item.name.clone(),
                        source: item.source.clone(),
                        freed,
                        status: "selesai".into(),
                    });
                } else if res.errors.is_empty() {
                    res.errors.push(format!("Tidak ada berkas {} yang bisa dipindah ke Trash.", item.name));
                }
            }
            other => res.errors.push(format!("Sumber tidak dikenal: {}", other)),
        }
    }
    if !pacman_pkgs.is_empty() {
        match spawn_terminal_pacman(&pacman_pkgs) {
            Ok(cmd) => {
                res.command = cmd;
                res.pending_packages = pacman_pkgs;
            }
            Err(e) => {
                res.errors.push(e);
                res.pending_names.clear();
                res.pending_freed = 0;
                res.pending_cache_paths.clear();
            }
        }
    }
    if !res.done.is_empty() {
        record_history(res.done.clone());
    }
    res
}

// ---------------- perintah Tauri ----------------
#[tauri::command]
async fn scan() -> ScanResult {
    tauri::async_runtime::spawn_blocking(scan_all)
        .await
        .unwrap_or_default()
}
#[tauri::command]
fn get_config() -> Config {
    load_config()
}
#[tauri::command]
fn set_config(config: Config) -> Result<(), String> {
    save_config(&config)
}
#[tauri::command]
fn get_history() -> Vec<HistoryEntry> {
    let mut h = load_history();
    h.reverse();
    h
}
#[tauri::command]
fn clear_history() -> Result<(), String> {
    let _ = fs::create_dir_all(data_dir());
    fs::write(data_dir().join("history.json"), "[]").map_err(|e| e.to_string())
}
#[tauri::command]
async fn remove_apps(items: Vec<RemoveItem>, delete_cache: bool) -> RemoveResult {
    tauri::async_runtime::spawn_blocking(move || do_remove(items, delete_cache))
        .await
        .unwrap_or_default()
}
#[tauri::command]
fn remove_orphans(names: Vec<String>) -> Result<RemoveResult, String> {
    let names: Vec<String> = names.into_iter().filter(|n| valid_pkg(n)).collect();
    if names.is_empty() {
        return Err("Tidak ada paket yatim yang valid.".into());
    }
    let cmd = spawn_terminal_pacman(&names)?;
    Ok(RemoveResult {
        pending_packages: names.clone(),
        pending_names: names,
        command: cmd,
        ..Default::default()
    })
}
/// Paket mana dari daftar yang masih terpasang (untuk pemantauan terminal).
#[tauri::command]
fn check_removal(packages: Vec<String>) -> Vec<String> {
    packages
        .into_iter()
        .filter(|p| valid_pkg(p))
        .filter(|p| {
            Path::new("/var/lib/pacman/local")
                .read_dir()
                .map(|rd| {
                    rd.flatten().any(|e| {
                        let name = e.file_name().to_string_lossy().to_string();
                        // folder db: <nama>-<versi>; saring prefix dulu, baru baca desc
                        if !name.starts_with(&format!("{}-", p)) {
                            return false;
                        }
                        if let Ok(desc) = fs::read_to_string(e.path().join("desc")) {
                            parse_desc(&desc).name == *p
                        } else {
                            true
                        }
                    })
                })
                .unwrap_or(false)
        })
        .collect()
}
#[tauri::command]
fn finalize_removal(
    names: Vec<String>,
    source: String,
    freed: u64,
    success: bool,
    cache_paths: Vec<String>,
) -> Vec<String> {
    let mut errors = Vec::new();
    if success {
        for p in &cache_paths {
            if let Err(e) = trash_path(Path::new(p)) {
                errors.push(e);
            }
        }
    }
    let entries: Vec<HistoryEntry> = names
        .iter()
        .map(|n| HistoryEntry {
            ts: now_ts(),
            name: n.clone(),
            source: source.clone(),
            freed: if names.len() == 1 { freed } else { freed / names.len() as u64 },
            status: if success { "selesai".into() } else { "tidak selesai".into() },
        })
        .collect();
    if !entries.is_empty() {
        record_history(entries);
    }
    errors
}
#[tauri::command]
fn remove_leftover(path: String, name: String, kind: String, size: u64) -> Result<(), String> {
    let cfg = load_config();
    if kind == "Konfigurasi" && cfg.protect_config {
        return Err(
            "Lindungi konfigurasi sedang aktif, jadi sisa konfigurasi tidak bisa dihapus. Matikan dulu di Pengaturan bila memang yakin."
                .into(),
        );
    }
    let p = PathBuf::from(&path);
    // hanya boleh dari ~/.cache atau ~/.config langsung
    let h = home();
    let parent_ok = p.parent().map(|par| {
        par == h.join(".cache") || par == h.join(".config")
    }).unwrap_or(false);
    if !parent_ok {
        return Err("Path sisa berkas tidak valid.".into());
    }
    trash_path(&p)?;
    record_history(vec![HistoryEntry {
        ts: now_ts(),
        name,
        source: format!("Sisa berkas · {}", kind),
        freed: size,
        status: "selesai".into(),
    }]);
    Ok(())
}
#[tauri::command]
fn open_path(path: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    if !valid_home_path(&p, &home()) && !p.starts_with("/usr") && !p.starts_with("/var/lib/flatpak") {
        return Err("Path tidak valid.".into());
    }
    Command::new("xdg-open")
        .arg(&p)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Ringkasan pemindaian sebagai JSON (mode CLI `--scan-json`, untuk verifikasi).
pub fn scan_json() -> String {
    let r = scan_all();
    let mut by_source: HashMap<String, usize> = HashMap::new();
    for a in &r.apps {
        *by_source.entry(a.source.clone()).or_default() += 1;
    }
    serde_json::json!({
        "apps_total": r.apps.len(),
        "by_source": by_source,
        "orphans": r.orphans.len(),
        "leftovers": r.leftovers.iter().map(|l| serde_json::json!({
            "name": l.name, "kind": l.kind, "size": l.size, "path": l.path
        })).collect::<Vec<_>>(),
        "total_bytes": r.total_bytes,
        "top_apps": r.apps.iter().take(10).map(|a| serde_json::json!({
            "name": a.name, "source": a.source, "package": a.package,
            "version": a.version, "size_app": a.size_app,
            "size_cache": a.size_cache, "size_data": a.size_data,
            "icon": !a.icon.is_empty()
        })).collect::<Vec<_>>(),
        "apps": r.apps.iter().map(|a| format!("{} [{}]", a.name, a.source)).collect::<Vec<_>>(),
        "os_name": r.os_name,
        "session": r.session,
    })
    .to_string()
}

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            scan,
            get_config,
            set_config,
            get_history,
            clear_history,
            remove_apps,
            remove_orphans,
            check_removal,
            finalize_removal,
            remove_leftover,
            open_path
        ])
        .run(tauri::generate_context!())
        .expect("gagal menjalankan Rinci");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_desc_dasar() {
        let text = "%NAME%\nfirefox\n\n%VERSION%\n146.0-1\n\n%DESC%\nFast browser\n\n%URL%\nhttps://www.mozilla.org/firefox/\n\n%SIZE%\n300000000\n\n%INSTALLDATE%\n1765000000\n\n%DEPENDS%\ngtk3\nlibxt>=1.1\n\n%PROVIDES%\nfirefox=146.0\n";
        let p = parse_desc(text);
        assert_eq!(p.name, "firefox");
        assert_eq!(p.version, "146.0-1");
        assert_eq!(p.size, 300_000_000);
        assert_eq!(p.install_ts, 1765000000);
        assert_eq!(p.depends, vec!["gtk3", "libxt"]);
        assert_eq!(publisher_from_url(&p.url), "Mozilla");
    }
    #[test]
    fn validasi_nama_paket() {
        assert!(valid_pkg("firefox"));
        assert!(valid_pkg("lib32-glibc"));
        assert!(valid_pkg("python3.13"));
        assert!(!valid_pkg("Firefox"));
        assert!(!valid_pkg("-Rns"));
        assert!(!valid_pkg("a;rm -rf /"));
        assert!(!valid_pkg(""));
        assert!(!valid_pkg("paket name"));
    }
    #[test]
    fn validasi_flatpak() {
        assert!(valid_flatpak_id("com.spotify.Client"));
        assert!(!valid_flatpak_id("-y"));
        assert!(!valid_flatpak_id("spotify"));
        assert!(!valid_flatpak_id("a.b;rm"));
    }
    #[test]
    fn validasi_path_home() {
        let h = Path::new("/home/user");
        assert!(valid_home_path(Path::new("/home/user/.cache/foo"), h));
        assert!(!valid_home_path(Path::new("/home/user"), h));
        assert!(!valid_home_path(Path::new("/etc/passwd"), h));
        assert!(!valid_home_path(Path::new("/home/user/../etc"), h));
        assert!(!valid_home_path(Path::new("/home/user2/.cache"), h));
    }
    #[test]
    fn parse_ukuran_flatpak() {
        assert_eq!(parse_human_size("882.4 MB"), (882.4 * 1024.0 * 1024.0) as u64);
        assert_eq!(parse_human_size("1,2 GB"), (1.2 * 1024.0 * 1024.0 * 1024.0) as u64);
        assert_eq!(parse_human_size("512 kB"), 512 * 1024);
        assert_eq!(parse_human_size(""), 0);
    }
    #[test]
    fn desktop_entry() {
        let text = "[Desktop Entry]\nName=Firefox\nName[id]=Firefox ID\nExec=firefox %u\nIcon=firefox\nCategories=Network;WebBrowser;\nType=Application\n";
        let d = parse_desktop(text).unwrap();
        assert_eq!(d.name, "Firefox ID");
        assert_eq!(category_id(&d.categories), "Internet");
        assert_eq!(exec_binary("env FOO=1 /usr/bin/brave %U"), "/usr/bin/brave");
        let hidden = "[Desktop Entry]\nName=X\nExec=x\nNoDisplay=true\n";
        assert!(parse_desktop(hidden).is_none());
    }
    #[test]
    fn sisa_berkas_heuristik() {
        assert!(leftover_excluded("fontconfig"));
        assert!(leftover_excluded("mesa_shader_cache"));
        assert!(leftover_excluded("gtk-3.0"));
        assert!(leftover_excluded(".hidden"));
        assert!(!leftover_excluded("aplikasi-lama"));
        let mut keys = HashSet::new();
        keys.insert("firefox".to_string());
        assert!(entry_matches("firefox", &keys));
        assert!(entry_matches("firefoxdev", &keys));
        assert!(!entry_matches("aplikasilama", &keys));
    }
    #[test]
    fn norm_dan_alias() {
        assert_eq!(norm("Brave-Browser"), "bravebrowser");
        assert!(known_aliases("bravebin").contains(&"bravesoftware"));
    }
    #[test]
    fn trash_encode() {
        assert_eq!(
            trash_info_encode(Path::new("/home/user/.cache/a b")),
            "/home/user/.cache/a%20b"
        );
    }
    #[test]
    fn trash_dummy_dan_tolak_luar_home() {
        let base = std::env::temp_dir().join(format!("rinci-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let dummy = base.join(".cache/aplikasi-dummy");
        fs::create_dir_all(&dummy).unwrap();
        fs::write(dummy.join("data.bin"), vec![0u8; 1024]).unwrap();
        std::env::set_var("HOME", &base);
        assert!(trash_path(&dummy).is_ok());
        assert!(!dummy.exists());
        assert!(base.join(".local/share/Trash/files/aplikasi-dummy/data.bin").exists());
        assert!(base.join(".local/share/Trash/info/aplikasi-dummy.trashinfo").exists());
        assert!(trash_path(Path::new("/etc/hostname")).is_err());
        assert!(trash_path(&base).is_err());
        let _ = fs::remove_dir_all(&base);
    }
    #[test]
    fn epoch_konversi() {
        assert_eq!(epoch_to_ymd_hms(0), (1970, 1, 1, 0, 0, 0));
        assert_eq!(epoch_to_ymd_hms(1765000000).0, 2025);
    }
}
