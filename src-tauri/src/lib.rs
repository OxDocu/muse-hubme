//! Muse Hub Sendiri — pengelola multi akun Muse versi sendiri.
//!
//! Ditulis dari nol di atas Tauri 2. Setiap profil dibuka sebagai jendela
//! webview tersendiri dengan `data_directory` terpisah, sehingga cookie dan
//! sesi login antar-akun tidak tercampur (di Windows ini folder data
//! WebView2 per profil). Proxy per profil memakai `proxy_url` bawaan Tauri.
//!
//! Catatan platform (sesuai dokumentasi Tauri):
//! - `data_directory`: jalan di Windows & Linux; di macOS/iOS tidak didukung
//!   (penggantinya `data_store_identifier`, belum dipakai di sini).
//! - `proxy_url`: menerima URL `http://` atau `socks5://`.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder,
};

const URL_BAWAAN: &str = "https://muse.ai";
const LABEL_UTAMA: &str = "main";

/// Satu profil akun. `id` dibuat aplikasi dan tidak berubah saat nama diganti,
/// karena folder data login menempel pada `id` ini.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Profil {
    id: String,
    nama: String,
    url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    proxy: Option<String>,
    #[serde(default)]
    dibuat_pada_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BerkasProfil {
    versi: u32,
    profil: Vec<Profil>,
}

impl Default for BerkasProfil {
    fn default() -> Self {
        Self {
            versi: 1,
            profil: Vec::new(),
        }
    }
}

/// Kunci sederhana agar baca-tulis berkas profil tidak balapan antar-perintah.
struct Keadaan {
    kunci: Mutex<()>,
}

fn sekarang_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn folder_data(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Folder data aplikasi tidak ketemu: {e}"))?;
    fs::create_dir_all(&dir).map_err(|e| format!("Gagal membuat folder data: {e}"))?;
    Ok(dir)
}

fn berkas_profil(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(folder_data(app)?.join("profiles.json"))
}

/// Folder data webview satu profil: <app_data>/profiles-data/<id>/
fn folder_data_profil(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
    if !id_aman(id) {
        return Err("ID profil tidak valid.".into());
    }
    Ok(folder_data(app)?.join("profiles-data").join(id))
}

/// ID hanya boleh huruf/angka/strip/underscore supaya aman jadi nama folder
/// dan label jendela.
fn id_aman(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn label_jendela(id: &str) -> String {
    format!("profil-{id}")
}

fn baca_semua(app: &AppHandle) -> Result<BerkasProfil, String> {
    let berkas = berkas_profil(app)?;
    if !berkas.exists() {
        return Ok(BerkasProfil::default());
    }
    let isi = fs::read_to_string(&berkas)
        .map_err(|e| format!("Gagal membaca daftar profil: {e}"))?;
    if isi.trim().is_empty() {
        return Ok(BerkasProfil::default());
    }
    serde_json::from_str(&isi).map_err(|e| format!("Berkas profil rusak ({e})."))
}

fn simpan_semua(app: &AppHandle, data: &BerkasProfil) -> Result<(), String> {
    let berkas = berkas_profil(app)?;
    let isi = serde_json::to_string_pretty(data)
        .map_err(|e| format!("Gagal menyusun JSON profil: {e}"))?;
    // Tulis ke berkas sementara dulu, lalu ganti — biar tidak setengah tertulis
    // kalau aplikasi mati di tengah jalan.
    let sementara = berkas.with_extension("json.tmp");
    fs::write(&sementara, isi).map_err(|e| format!("Gagal menulis profil: {e}"))?;
    fs::rename(&sementara, &berkas).map_err(|e| format!("Gagal menyimpan profil: {e}"))
}

fn bersihkan_nama(nama: &str) -> Result<String, String> {
    let nama = nama.trim();
    if nama.is_empty() {
        return Err("Nama profil tidak boleh kosong.".into());
    }
    if nama.chars().count() > 60 {
        return Err("Nama profil kepanjangan (maksimal 60 karakter).".into());
    }
    Ok(nama.to_string())
}

fn bersihkan_url(url: &str) -> Result<String, String> {
    let url = url.trim();
    let url = if url.is_empty() { URL_BAWAAN } else { url };
    let terurai = url::Url::parse(url)
        .map_err(|_| format!("URL tidak valid: {url}. Contoh: {URL_BAWAAN}"))?;
    if !matches!(terurai.scheme(), "http" | "https") {
        return Err("URL harus diawali http:// atau https://".into());
    }
    Ok(terurai.to_string())
}

fn bersihkan_proxy(proxy: Option<String>) -> Result<Option<String>, String> {
    let Some(proxy) = proxy else { return Ok(None) };
    let proxy = proxy.trim();
    if proxy.is_empty() {
        return Ok(None);
    }
    let terurai = url::Url::parse(proxy).map_err(|_| {
        "Proxy tidak valid. Contoh: http://127.0.0.1:8080 atau socks5://127.0.0.1:1080"
            .to_string()
    })?;
    if !matches!(terurai.scheme(), "http" | "socks5") {
        return Err("Proxy harus diawali http:// atau socks5://".into());
    }
    if terurai.host_str().is_none() {
        return Err("Proxy harus punya alamat host, misal http://127.0.0.1:8080".into());
    }
    Ok(Some(terurai.to_string()))
}

fn id_baru(daftar: &[Profil]) -> String {
    // Milidetik + nomor urut kecil; cukup unik untuk pemakaian satu orang,
    // dan dijamin tidak bentrok dengan yang sudah ada.
    let dasar = sekarang_ms();
    for tambahan in 0..10_000u64 {
        let calon = format!("p{:x}{:x}", dasar, tambahan);
        if !daftar.iter().any(|p| p.id == calon) {
            return calon;
        }
    }
    format!("p{:x}", dasar)
}

// ---------------------------------------------------------------------------
// Perintah yang dipanggil frontend (window.__TAURI__.core.invoke)
// ---------------------------------------------------------------------------

#[tauri::command]
fn daftar_profil(app: AppHandle, keadaan: State<Keadaan>) -> Result<Vec<Profil>, String> {
    let _jaga = keadaan.kunci.lock().map_err(|_| "Kunci data rusak.")?;
    Ok(baca_semua(&app)?.profil)
}

#[tauri::command]
fn tambah_profil(
    app: AppHandle,
    keadaan: State<Keadaan>,
    nama: String,
    url: String,
    proxy: Option<String>,
) -> Result<Profil, String> {
    let _jaga = keadaan.kunci.lock().map_err(|_| "Kunci data rusak.")?;
    let mut data = baca_semua(&app)?;
    let profil = Profil {
        id: id_baru(&data.profil),
        nama: bersihkan_nama(&nama)?,
        url: bersihkan_url(&url)?,
        proxy: bersihkan_proxy(proxy)?,
        dibuat_pada_ms: sekarang_ms(),
    };
    data.profil.push(profil.clone());
    simpan_semua(&app, &data)?;
    Ok(profil)
}

/// Ganti nama profil saja (folder data login tidak ikut berubah).
#[tauri::command]
fn ganti_nama_profil(
    app: AppHandle,
    keadaan: State<Keadaan>,
    id: String,
    nama: String,
) -> Result<Profil, String> {
    ubah_profil(&app, &keadaan, &id, Some(nama), None, None)
}

/// Ubah nama / URL / proxy sekaligus dari formulir edit.
#[tauri::command]
fn ubah_profil_lengkap(
    app: AppHandle,
    keadaan: State<Keadaan>,
    id: String,
    nama: String,
    url: String,
    proxy: Option<String>,
) -> Result<Profil, String> {
    // proxy: Some("") artinya dikosongkan, jadi bungkus sekali lagi.
    ubah_profil(&app, &keadaan, &id, Some(nama), Some(url), Some(proxy))
}

fn ubah_profil(
    app: &AppHandle,
    keadaan: &State<Keadaan>,
    id: &str,
    nama: Option<String>,
    url: Option<String>,
    proxy: Option<Option<String>>,
) -> Result<Profil, String> {
    let _jaga = keadaan.kunci.lock().map_err(|_| "Kunci data rusak.")?;
    let mut data = baca_semua(app)?;
    let profil = data
        .profil
        .iter_mut()
        .find(|p| p.id == id)
        .ok_or("Profil tidak ditemukan (mungkin sudah dihapus).")?;
    if let Some(nama) = nama {
        profil.nama = bersihkan_nama(&nama)?;
    }
    if let Some(url) = url {
        profil.url = bersihkan_url(&url)?;
    }
    if let Some(proxy) = proxy {
        profil.proxy = bersihkan_proxy(proxy)?;
    }
    let hasil = profil.clone();
    simpan_semua(app, &data)?;
    // Kalau jendelanya sedang terbuka, judulnya ikut diperbarui. Perubahan
    // URL/proxy baru berlaku setelah jendela profil ditutup lalu dibuka lagi.
    if let Some(jendela) = app.get_webview_window(&label_jendela(id)) {
        let _ = jendela.set_title(&format!("{} — Muse", hasil.nama));
    }
    Ok(hasil)
}

#[tauri::command]
fn hapus_profil(
    app: AppHandle,
    keadaan: State<Keadaan>,
    id: String,
    hapus_data_login: bool,
) -> Result<(), String> {
    let _jaga = keadaan.kunci.lock().map_err(|_| "Kunci data rusak.")?;
    let mut data = baca_semua(&app)?;
    let sebelum = data.profil.len();
    data.profil.retain(|p| p.id != id);
    if data.profil.len() == sebelum {
        return Err("Profil tidak ditemukan (mungkin sudah dihapus).".into());
    }
    simpan_semua(&app, &data)?;

    if let Some(jendela) = app.get_webview_window(&label_jendela(&id)) {
        let _ = jendela.close();
    }
    if hapus_data_login {
        let folder = folder_data_profil(&app, &id)?;
        // Pengaman: hanya hapus kalau jalurnya benar-benar di dalam
        // <app_data>/profiles-data/
        let induk = folder_data(&app)?.join("profiles-data");
        if folder.starts_with(&induk) && folder.exists() {
            // Di Windows WebView2 melepas file-nya tidak selalu instan
            // setelah jendela ditutup, jadi coba beberapa kali dulu.
            let mut hasil = fs::remove_dir_all(&folder);
            for _ in 0..10 {
                if hasil.is_ok() || !folder.exists() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(300));
                hasil = fs::remove_dir_all(&folder);
            }
            hasil.map_err(|e| {
                format!(
                    "Profil terhapus, tapi data login gagal dihapus ({e}). \
                     Tutup aplikasi lalu hapus manual folder: {}",
                    folder.display()
                )
            })?;
        }
    }
    Ok(())
}

/// Buka (atau fokuskan) jendela webview satu profil.
///
/// Sengaja `async`: membuat webview dari perintah sinkron bisa macet di
/// Windows menurut dokumentasi Tauri.
#[tauri::command]
async fn buka_profil(app: AppHandle, keadaan: State<'_, Keadaan>, id: String) -> Result<String, String> {
    let profil = {
        let _jaga = keadaan.kunci.lock().map_err(|_| "Kunci data rusak.")?;
        baca_semua(&app)?
            .profil
            .into_iter()
            .find(|p| p.id == id)
            .ok_or("Profil tidak ditemukan (mungkin sudah dihapus).")?
    };

    let label = label_jendela(&profil.id);
    if let Some(jendela) = app.get_webview_window(&label) {
        let _ = jendela.unminimize();
        let _ = jendela.show();
        let _ = jendela.set_focus();
        return Ok(format!(
            "Profil \"{}\" sudah terbuka, jendelanya dibawa ke depan. \
             Kalau URL/proxy baru saja diubah, tutup jendela profil itu dulu lalu buka lagi.",
            profil.nama
        ));
    }

    let alamat = url::Url::parse(&profil.url)
        .map_err(|_| format!("URL profil tidak valid: {}", profil.url))?;
    let folder = folder_data_profil(&app, &profil.id)?;
    fs::create_dir_all(&folder)
        .map_err(|e| format!("Gagal membuat folder data profil: {e}"))?;

    let mut pembangun = WebviewWindowBuilder::new(&app, label.clone(), WebviewUrl::External(alamat))
        .title(format!("{} — Muse", profil.nama))
        .inner_size(1200.0, 820.0)
        .min_inner_size(820.0, 560.0)
        .center()
        // Inti pemisahan akun: cookie/sesi/localStorage per folder ini.
        .data_directory(folder);

    if let Some(proxy) = &profil.proxy {
        let alamat_proxy = url::Url::parse(proxy)
            .map_err(|_| format!("Proxy profil tidak valid: {proxy}"))?;
        pembangun = pembangun.proxy_url(alamat_proxy);
    }

    pembangun
        .build()
        .map_err(|e| format!("Gagal membuka jendela profil: {e}"))?;
    Ok(format!("Profil \"{}\" dibuka di jendela baru.", profil.nama))
}

#[tauri::command]
fn profil_yang_terbuka(app: AppHandle) -> Vec<String> {
    app.webview_windows()
        .keys()
        .filter_map(|label| label.strip_prefix("profil-").map(str::to_string))
        .collect()
}

/// Backup = JSON daftar profil (nama, URL, proxy). Cookie/sesi login TIDAK
/// ikut — itu tersimpan di folder data WebView2 dan memang tidak diekspor.
#[tauri::command]
fn ekspor_profil(app: AppHandle, keadaan: State<Keadaan>) -> Result<String, String> {
    let _jaga = keadaan.kunci.lock().map_err(|_| "Kunci data rusak.")?;
    let data = baca_semua(&app)?;
    serde_json::to_string_pretty(&data).map_err(|e| format!("Gagal menyusun backup: {e}"))
}

/// Tulis backup ke <app_data>/backups/ dan kembalikan jalurnya.
/// (Unduhan Blob dari webview tidak bisa diandalkan di Tauri, jadi file
/// ditulis langsung oleh Rust.)
#[tauri::command]
fn simpan_backup(app: AppHandle, keadaan: State<Keadaan>) -> Result<String, String> {
    let isi = ekspor_profil(app.clone(), keadaan)?;
    let folder = folder_data(&app)?.join("backups");
    fs::create_dir_all(&folder).map_err(|e| format!("Gagal membuat folder backup: {e}"))?;
    let berkas = folder.join(format!("muse-hub-backup-{}.json", sekarang_ms()));
    fs::write(&berkas, isi).map_err(|e| format!("Gagal menulis backup: {e}"))?;
    Ok(berkas.display().to_string())
}

/// Impor dari teks JSON backup. `mode`: "gabung" (tambah yang belum ada,
/// id bentrok dibuatkan id baru) atau "ganti" (daftar lama dibuang).
/// Folder data login tidak disentuh: profil hasil impor mulai dari keadaan
/// belum login, kecuali id-nya sama persis dengan profil lama di mode gabung
/// yang memang dilewati.
#[tauri::command]
fn impor_profil(
    app: AppHandle,
    keadaan: State<Keadaan>,
    isi_json: String,
    mode: String,
) -> Result<String, String> {
    let _jaga = keadaan.kunci.lock().map_err(|_| "Kunci data rusak.")?;
    let masuk: BerkasProfil = serde_json::from_str(&isi_json)
        .map_err(|e| format!("JSON backup tidak terbaca: {e}"))?;

    // Bersihkan semua entri dulu; satu saja rusak, impor dibatalkan utuh.
    let mut bersih: Vec<Profil> = Vec::new();
    for p in masuk.profil {
        bersih.push(Profil {
            id: if id_aman(&p.id) { p.id } else { String::new() },
            nama: bersihkan_nama(&p.nama)?,
            url: bersihkan_url(&p.url)?,
            proxy: bersihkan_proxy(p.proxy)?,
            dibuat_pada_ms: if p.dibuat_pada_ms == 0 {
                sekarang_ms()
            } else {
                p.dibuat_pada_ms
            },
        });
    }

    let mut data = baca_semua(&app)?;
    let (mut ditambah, mut dilewati) = (0usize, 0usize);
    match mode.as_str() {
        "ganti" => {
            data.profil.clear();
            for mut p in bersih {
                if p.id.is_empty() || data.profil.iter().any(|x| x.id == p.id) {
                    p.id = id_baru(&data.profil);
                }
                data.profil.push(p);
                ditambah += 1;
            }
        }
        "gabung" => {
            for mut p in bersih {
                if !p.id.is_empty() && data.profil.iter().any(|x| x.id == p.id) {
                    dilewati += 1;
                    continue;
                }
                if p.id.is_empty() {
                    p.id = id_baru(&data.profil);
                }
                data.profil.push(p);
                ditambah += 1;
            }
        }
        _ => return Err("Mode impor harus \"gabung\" atau \"ganti\".".into()),
    }
    simpan_semua(&app, &data)?;
    Ok(format!(
        "Impor selesai: {ditambah} profil ditambahkan, {dilewati} dilewati (sudah ada). \
         Profil hasil impor perlu login lagi karena cookie tidak ikut di-backup."
    ))
}

#[tauri::command]
fn info_aplikasi(app: AppHandle) -> Result<serde_json::Value, String> {
    Ok(serde_json::json!({
        "folder_data": folder_data(&app)?.display().to_string(),
        "berkas_profil": berkas_profil(&app)?.display().to_string(),
        "url_bawaan": URL_BAWAAN,
    }))
}

// ---------------------------------------------------------------------------
// Tray & jendela utama
// ---------------------------------------------------------------------------

fn tampilkan_utama(app: &AppHandle) {
    if let Some(jendela) = app.get_webview_window(LABEL_UTAMA) {
        let _ = jendela.unminimize();
        let _ = jendela.show();
        let _ = jendela.set_focus();
    }
}

fn pasang_tray(app: &tauri::App) -> tauri::Result<()> {
    let buka = MenuItem::with_id(app, "buka", "Buka Muse Hub Sendiri", true, None::<&str>)?;
    let keluar = MenuItem::with_id(app, "keluar", "Keluar", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&buka, &keluar])?;

    let mut pembangun = TrayIconBuilder::with_id("tray-utama")
        .tooltip("Muse Hub Sendiri")
        .menu(&menu)
        // Klik kiri langsung membuka jendela utama; menu lewat klik kanan.
        .show_menu_on_left_click(false)
        .on_menu_event(|app, kejadian| match kejadian.id().as_ref() {
            "buka" => tampilkan_utama(app),
            "keluar" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, kejadian| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = kejadian
            {
                tampilkan_utama(tray.app_handle());
            }
        });

    if let Some(ikon) = app.default_window_icon() {
        pembangun = pembangun.icon(ikon.clone());
    }
    pembangun.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(Keadaan {
            kunci: Mutex::new(()),
        })
        .setup(|app| {
            pasang_tray(app)?;
            Ok(())
        })
        .on_window_event(|jendela, kejadian| {
            // Tutup jendela utama = sembunyi ke tray, bukan keluar.
            // Keluar beneran lewat menu tray "Keluar".
            if jendela.label() == LABEL_UTAMA {
                if let tauri::WindowEvent::CloseRequested { api, .. } = kejadian {
                    api.prevent_close();
                    let _ = jendela.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            daftar_profil,
            tambah_profil,
            ganti_nama_profil,
            ubah_profil_lengkap,
            hapus_profil,
            buka_profil,
            profil_yang_terbuka,
            ekspor_profil,
            simpan_backup,
            impor_profil,
            info_aplikasi
        ])
        .run(tauri::generate_context!())
        .expect("gagal menjalankan Muse Hub Sendiri");
}

