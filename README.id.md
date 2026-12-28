# Rinci

[![CI](https://github.com/zulian026/rinci/actions/workflows/ci.yml/badge.svg)](https://github.com/zulian026/rinci/actions/workflows/ci.yml)
[![Lisensi: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

**Kelola dan hapus aplikasi di CachyOS / Arch Linux — data nyata, bukan simulasi.**

Rinci memindai aplikasi yang benar-benar terpasang di sistemmu (Pacman, AUR,
Flatpak, AppImage, dan aplikasi lokal), menunjukkan ukuran sebenarnya —
berkas aplikasi, cache, dan data pengguna — lalu menghapusnya dengan aman
lewat langkah tinjau sebelum apa pun disentuh.

Dibangun dengan Rust + [Tauri 2](https://tauri.app); UI vanilla HTML/CSS/JS
tanpa npm dan tanpa CDN. ([English README](README.md))

![Rinci tema gelap](docs/screenshots/rinci-dark.png)

![Rinci tema terang](docs/screenshots/rinci-light.png)

*Screenshot memakai data contoh dari harness uji UI.*

## Fitur

### Lihat semua yang terpasang
- Pindai desktop entry dan petakan ke paket aslinya: **Pacman**, **AUR**
  (paket foreign), **Flatpak**, **AppImage**, dan aplikasi **lokal** tanpa
  paket.
- Ikon asli, versi, tanggal pasang, dan ukuran per aplikasi, dirinci
  **aplikasi / cache / data pengguna** di panel detail.
- Dependensi dan "dibutuhkan oleh" untuk paket Pacman/AUR, plus berkas
  lokal (folder cache/konfigurasi/data) milik tiap aplikasi.
- Pencarian (topbar dan palet `Ctrl+K`), lima urutan, tampilan daftar/kisi,
  paginasi, dan filter per sumber.

### Hapus dengan aman
- Setiap penghapusan lewat **tinjau → konfirmasi**: kamu melihat persis apa
  yang dihapus, apakah cache ikut, dan estimasi ruang yang bebas. Data
  pengguna dan dependensi selalu disimpan.
- **Paket Pacman/AUR dan paket yatim**: Rinci membuka terminal menjalankan
  `sudo pacman -R -- <paket>`. Kata sandi hanya diketik di terminal itu —
  Rinci tidak pernah meminta atau menyimpannya. Hasilnya dipantau dan
  dicatat ke riwayat; penghapusan yang dibatalkan/gagal dicatat apa adanya.
- **Flatpak**: `flatpak uninstall`. **AppImage, aplikasi lokal, cache, dan
  sisa berkas**: dipindah ke Trash sistem (freedesktop) sehingga bisa
  dipulihkan. Path divalidasi berada di bawah folder home.
- Hapus massal, termasuk campuran sumber, dalam satu alur tinjau.
- **Paket yatim** (`pacman -Qdtq`) dan **sisa berkas** — folder cache dan
  konfigurasi aplikasi yang sudah tidak terpasang — masing-masing dengan
  langkah tinjaunya sendiri.
- **Riwayat penghapusan** persisten, tema terang/gelap, dan pengaturan
  tampilkan paket yatim serta lindungi konfigurasi.

## Batas jujur

- Atribusi cache/data dan deteksi sisa berkas adalah **heuristik** dari nama
  folder di `~/.cache`, `~/.config`, dan `~/.local/share`. Kadang bisa
  keliru — karena itu semua penghapusan ditinjau dulu dan sisa berkas masuk
  Trash, bukan dihapus permanen.
- Angka ruang bebas adalah estimasi (ukuran terpasang + cache). Folder yang
  sangat besar dipindai dengan anggaran entri, jadi ukurannya bisa sedikit
  di bawah angka sebenarnya.
- Penghapusan pacman butuh emulator terminal (kitty diutamakan) untuk prompt
  `sudo`; belum ada integrasi polkit.
- Dirancang untuk CachyOS/Arch dengan sesi Wayland; distro berbasis Arch
  lain seharusnya jalan, distro lain belum teruji.

## Unduh

Binary siap pakai ada di
[halaman releases](https://github.com/zulian026/rinci/releases) — saat ini
[v1.0.0](https://github.com/zulian026/rinci/releases/tag/v1.0.0):

```sh
# unduh rinci-v1.0.0-linux-x86_64.tar.gz dan berkas .sha256-nya, lalu:
sha256sum -c rinci-v1.0.0-linux-x86_64.tar.gz.sha256
tar -xzf rinci-v1.0.0-linux-x86_64.tar.gz
cd rinci-v1.0.0-linux-x86_64
./install.sh   # pasang user-local, tanpa sudo
```

Binary dibangun di CachyOS (glibc 2.44; simbol tertinggi yang dibutuhkan
GLIBC_2.39) dan link dinamis ke `webkit2gtk-4.1` dan `gtk3`. Di distro
yang lebih lama, pasang dari source saja.

## Pasang dari source

Prasyarat (Arch/CachyOS):

```sh
sudo pacman -S --needed base-devel rust webkit2gtk-4.1 gtk3 librsvg
# plus Tauri CLI:
cargo install tauri-cli --version "^2"
```

Lalu clone dan jalankan installer user-local (tanpa sudo untuk pemasangan):

```sh
git clone https://github.com/zulian026/rinci.git
cd rinci
./install.sh
```

`install.sh` membangun dengan `cargo tauri build --no-bundle` lalu memasang
binary ke `~/.local/bin/rinci`, desktop entry ke
`~/.local/share/applications/`, dan ikon ke tema hicolor.
Pakai `./install.sh --skip-build` untuk memasang binary yang sudah dibangun.

Build manual:

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cd src-tauri && cargo tauri build --no-bundle
# binary: src-tauri/target/release/rinci
```

## Pintasan keyboard

| Pintasan | Aksi |
|---|---|
| `Ctrl+K` | Buka palet pencarian |
| `Esc` | Tutup palet / dialog |

## Data

- Konfigurasi: `~/.config/rinci/config.json`
- Riwayat: `~/.local/share/rinci/history.json`

## Arsitektur

- `src-tauri/src/lib.rs` — backend Rust: pemindaian paket/desktop entry
  (membaca database pacman lokal langsung), penghitungan ukuran, deteksi
  paket yatim & sisa berkas, penghapusan (terminal `sudo pacman -R`,
  flatpak, Trash), penyimpanan konfigurasi/riwayat.
- `ui/index.html` — seluruh frontend vanilla dalam satu berkas.
- `tests/ui-harness.mjs` — harness klik headless Chrome dengan mock
  `invoke` Tauri.

## Tes

```sh
cd src-tauri && cargo test
node tests/ui-harness.mjs   # butuh Chrome/Chromium (atau $CHROME)
```

## Lisensi

[MIT](LICENSE) © 2026 Zulian Alhisyam
