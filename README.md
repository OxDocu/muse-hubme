# Muse Hub Sendiri

Pengelola multi akun Muse versi sendiri, dibuat dari nol dengan **Tauri 2**.
Tidak menyalin kode atau aset aplikasi pengelola akun mana pun; ikonnya pun
digambar sendiri (tiga lingkaran akun di `src-tauri/icons/`).

Frontend-nya HTML/CSS/JS polos di folder `src/` — tanpa React, tanpa bundler,
tanpa build step. JavaScript memanggil perintah Rust lewat
`window.__TAURI__.core.invoke` (`withGlobalTauri: true`).

## Fitur

- **Profil akun terpisah** — tambah, edit/ganti nama, hapus (dengan pilihan
  sekalian menghapus data loginnya), dan pencarian nama profil.
- **Satu jendela webview per profil** dengan `data_directory` terpisah
  (`profiles-data/<id-profil>/` di folder data aplikasi). Di Windows itu
  folder data WebView2 sendiri-sendiri, jadi cookie dan sesi login tiap akun
  tidak tercampur: profil A login akun satu, profil B login akun lain,
  dua-duanya bisa terbuka bersamaan.
- **Proxy per profil** (opsional) memakai `proxy_url` bawaan Tauri:
  `http://127.0.0.1:8080` atau `socks5://127.0.0.1:1080`. Kosongkan kalau
  tidak pakai. Perubahan alamat/proxy berlaku setelah jendela profil ditutup
  lalu dibuka lagi.
- **Backup & impor profil JSON** — tombol *Backup profil (JSON)* menulis file
  ke folder `backups/` di folder data aplikasi sekaligus menampilkan JSON-nya
  untuk disalin. Impor bisa dari file `.json` atau tempelan teks, mode
  *gabung* (yang sudah ada dilewati) atau *ganti semua*.
  **Cookie/login tidak ikut di-backup** — profil hasil impor perlu login lagi.
  Jangan bagikan file backup kalau proxy-nya mengandung kata sandi.
- **Tray icon** — klik kiri membuka jendela utama; klik kanan ada menu
  **Buka Muse Hub Sendiri** dan **Keluar**. Menutup jendela utama hanya
  menyembunyikannya ke tray, bukan keluar.

Alamat bawaan tiap profil adalah `https://muse.ai` dan bisa diubah per
profil. Sebelum login, periksa lagi alamatnya benar — jangan masukkan kata
sandi di situs mirip-miripan.

## Cara menjalankan di Windows

Syarat sekali pasang:

1. **Node.js** (LTS) — https://nodejs.org
2. **Rust** — https://rustup.rs (pilih toolchain stable, target MSVC)
3. **Microsoft C++ Build Tools** (workload "Desktop development with C++"
   dari Visual Studio Installer) — dibutuhkan Rust/Tauri di Windows.
4. **WebView2 Runtime** — biasanya sudah ada di Windows 10/11; kalau belum,
   unduh dari Microsoft.

Lalu di folder proyek ini (PowerShell):

```powershell
python scripts\buat-ikon.py
npm i
npm run tauri dev
```

`buat-ikon.py` cukup dijalankan sekali untuk membuat file ikon
(`src-tauri\icons\`) yang tidak ikut tersimpan di repo.

`npm i` hanya memasang Tauri CLI. `npm run tauri dev` mengompilasi Rust
(pertama kali agak lama) lalu membuka jendela aplikasi. Tidak ada server
frontend yang perlu dijalankan terpisah.

Membuat installer Windows:

```powershell
npm run tauri build
```

Hasilnya ada di `src-tauri\target\release\bundle\` (installer NSIS/MSI).

## Di mana datanya disimpan

Folder data aplikasi di Windows:
`%APPDATA%\com.musehubsendiri.app\`

- `profiles.json` — daftar profil (nama, alamat, proxy).
- `profiles-data\<id-profil>\` — data webview per profil, termasuk cookie
  login. **Jangan dibagikan ke siapa pun** — isinya setara sesi login.
- `backups\` — file backup JSON hasil tombol Backup.

Menghapus profil tanpa mencentang "sekalian hapus data login" membiarkan
folder `profiles-data\<id-profil>\` tetap di disk; hapus manual kalau memang
sudah tidak dipakai.

## Catatan keamanan & batasan

- Jendela profil (situs Muse) **tidak diberi capability Tauri apa pun**
  (`src-tauri/capabilities/default.json` hanya untuk jendela utama lokal),
  jadi halaman web tidak bisa memanggil perintah Rust aplikasi ini.
- `data_directory` didukung Tauri di Windows & Linux. Di macOS/iOS API itu
  tidak tersedia (penggantinya `data_store_identifier`); aplikasi ini
  memang ditujukan untuk Windows, jadi di Mac pemisahan cookie belum tentu
  bekerja.
- Proxy memakai dukungan bawaan webview (`http://` / `socks5://`). Proxy yang
  butuh login akan meminta kredensial lewat dialog webview bila didukung
  platform; belum diuji di sini.
- Aplikasi ini alat bantu pribadi, bukan produk resmi Meta. Pakai akun
  sendiri dan patuhi ketentuan layanan Muse.

## Struktur proyek

```
muse-hub-sendiri/
├─ package.json            # hanya @tauri-apps/cli, tanpa build frontend
├─ src/
│  ├─ index.html           # tampilan Bahasa Indonesia
│  ├─ styles.css
│  └─ main.js              # window.__TAURI__.core.invoke (+ pratinjau browser)
└─ src-tauri/
   ├─ Cargo.toml           # tauri 2 (fitur tray-icon), serde, url
   ├─ tauri.conf.json      # withGlobalTauri, frontendDist ../src
   ├─ capabilities/default.json
   ├─ icons/               # ikon gambar sendiri (png + ico)
   └─ src/
      ├─ main.rs
      └─ lib.rs            # profil, jendela per profil, proxy, backup, tray
```

Kalau `src/index.html` dibuka langsung di browser biasa, tampilannya jalan
sebagai pratinjau (daftar profil di `localStorage`), tapi tombol **Buka**
tidak membuka jendela akun — itu hanya bisa di aplikasi desktopnya.

## Tes cepat

```powershell
node --check src\main.js
```

Validasi JSON konfigurasi bisa pakai `node -e "JSON.parse(require('fs').readFileSync('src-tauri/tauri.conf.json','utf8'))"`.
Kompilasi Rust sesungguhnya terjadi saat `npm run tauri dev` / `tauri build`
di Windows (di Linux butuh pustaka sistem gdk/webkit2gtk).
