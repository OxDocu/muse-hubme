"use strict";
/*
 * Muse Hub Sendiri — frontend polos, tanpa build step.
 * Di aplikasi desktop, semua kerja berat (simpan profil, buka jendela akun,
 * proxy, backup ke file) dilakukan Rust lewat window.__TAURI__.core.invoke
 * (withGlobalTauri: true di tauri.conf.json).
 * Kalau dibuka di browser biasa, dipakai penyimpanan localStorage sebagai
 * pratinjau saja — tombol Buka tidak membuka jendela akun beneran.
 */

const URL_BAWAAN = "https://muse.ai";
const invokeTauri =
  window.__TAURI__ && window.__TAURI__.core ? window.__TAURI__.core.invoke : null;
const diDesktop = typeof invokeTauri === "function";

// --- Lapisan data: desktop (Rust) atau pratinjau browser (localStorage) ----
const KUNCI_LOKAL = "muse-hub-sendiri.profil.v1";

function bacaLokal() {
  try {
    const isi = JSON.parse(localStorage.getItem(KUNCI_LOKAL) || "null");
    if (isi && Array.isArray(isi.profil)) return isi;
  } catch (_) { /* abaikan, mulai dari kosong */ }
  return { versi: 1, profil: [] };
}
function simpanLokal(data) {
  localStorage.setItem(KUNCI_LOKAL, JSON.stringify(data));
}
function periksaNama(nama) {
  nama = String(nama || "").trim();
  if (!nama) throw new Error("Nama profil tidak boleh kosong.");
  if (nama.length > 60) throw new Error("Nama profil kepanjangan (maksimal 60 karakter).");
  return nama;
}
function periksaUrl(url) {
  url = String(url || "").trim() || URL_BAWAAN;
  const u = new URL(url); // melempar kalau tidak valid
  if (u.protocol !== "http:" && u.protocol !== "https:") {
    throw new Error("URL harus diawali http:// atau https://");
  }
  return u.toString();
}
function periksaProxy(proxy) {
  proxy = String(proxy || "").trim();
  if (!proxy) return null;
  const u = new URL(proxy);
  if (u.protocol !== "http:" && u.protocol !== "socks5:") {
    throw new Error("Proxy harus diawali http:// atau socks5://");
  }
  return u.toString();
}

const apiLokal = {
  async daftar_profil() { return bacaLokal().profil; },
  async tambah_profil({ nama, url, proxy }) {
    const data = bacaLokal();
    const profil = {
      id: "p" + Date.now().toString(16) + data.profil.length.toString(16),
      nama: periksaNama(nama), url: periksaUrl(url), proxy: periksaProxy(proxy),
      dibuat_pada_ms: Date.now(),
    };
    data.profil.push(profil); simpanLokal(data); return profil;
  },
  async ubah_profil_lengkap({ id, nama, url, proxy }) {
    const data = bacaLokal();
    const p = data.profil.find((x) => x.id === id);
    if (!p) throw new Error("Profil tidak ditemukan (mungkin sudah dihapus).");
    p.nama = periksaNama(nama); p.url = periksaUrl(url); p.proxy = periksaProxy(proxy);
    simpanLokal(data); return p;
  },
  async hapus_profil({ id }) {
    const data = bacaLokal();
    data.profil = data.profil.filter((x) => x.id !== id);
    simpanLokal(data);
  },
  async buka_profil() {
    throw new Error("Mode pratinjau browser tidak bisa membuka jendela akun. Jalankan aplikasi desktopnya dulu (npm run tauri dev).");
  },
  async profil_yang_terbuka() { return []; },
  async ekspor_profil() { return JSON.stringify(bacaLokal(), null, 2); },
  async simpan_backup() {
    throw new Error("Mode pratinjau tidak menulis file backup. Salin JSON dari kotak backup, atau jalankan aplikasi desktopnya.");
  },
  async impor_profil({ isiJson, mode }) {
    const masuk = JSON.parse(isiJson);
    if (!masuk || !Array.isArray(masuk.profil)) throw new Error("JSON backup tidak terbaca.");
    const bersih = masuk.profil.map((p) => ({
      id: /^[A-Za-z0-9_-]{1,64}$/.test(p.id || "") ? p.id : "",
      nama: periksaNama(p.nama), url: periksaUrl(p.url), proxy: periksaProxy(p.proxy),
      dibuat_pada_ms: p.dibuat_pada_ms || Date.now(),
    }));
    const data = bacaLokal();
    let ditambah = 0, dilewati = 0;
    if (mode === "ganti") data.profil = [];
    for (const p of bersih) {
      if (p.id && data.profil.some((x) => x.id === p.id)) { dilewati++; continue; }
      if (!p.id) p.id = "p" + Date.now().toString(16) + ditambah.toString(16);
      data.profil.push(p); ditambah++;
    }
    simpanLokal(data);
    return `Impor selesai: ${ditambah} profil ditambahkan, ${dilewati} dilewati (sudah ada).`;
  },
  async info_aplikasi() {
    return { folder_data: "(pratinjau browser: localStorage)", berkas_profil: KUNCI_LOKAL, url_bawaan: URL_BAWAAN };
  },
};

function panggil(perintah, argumen) {
  if (diDesktop) return invokeTauri(perintah, argumen || {});
  return apiLokal[perintah](argumen || {});
}

// --- Keadaan tampilan -------------------------------------------------------
let semuaProfil = [];
let idTerbuka = new Set();
let idSedangEdit = null;
let idAkanDihapus = null;

const $ = (id) => document.getElementById(id);
const elDaftar = $("daftar-profil");
const elPesan = $("pesan");

function tampilPesan(teks, jenis) {
  elPesan.textContent = teks;
  elPesan.className = "pesan" + (jenis ? " " + jenis : "");
  elPesan.hidden = !teks;
}
function pesanGagal(err) {
  tampilPesan("Gagal: " + (err && err.message ? err.message : String(err)), "gagal");
}

function gambarDaftar() {
  const kata = $("cari").value.trim().toLowerCase();
  const tampil = semuaProfil.filter((p) => p.nama.toLowerCase().includes(kata));
  $("jumlah-profil").textContent = String(semuaProfil.length);
  $("daftar-kosong").hidden = semuaProfil.length !== 0;
  elDaftar.replaceChildren();

  for (const p of tampil) {
    const li = document.createElement("li");
    li.className = "profil" + (p.id === idSedangEdit ? " terpilih" : "");

    const kepala = document.createElement("div");
    kepala.className = "profil-nama";
    const titik = document.createElement("span");
    const terbuka = idTerbuka.has(p.id);
    titik.className = "titik" + (terbuka ? " terbuka" : "");
    const nama = document.createElement("span");
    nama.textContent = p.nama;
    const status = document.createElement("span");
    status.className = "status";
    status.textContent = terbuka ? "jendela terbuka" : "belum dibuka";
    kepala.append(titik, nama, status);

    const meta = document.createElement("div");
    meta.className = "profil-meta";
    meta.textContent = p.url + (p.proxy ? "  •  proxy: " + p.proxy : "  •  tanpa proxy");

    const aksi = document.createElement("div");
    aksi.className = "profil-aksi";
    const tombolBuka = document.createElement("button");
    tombolBuka.type = "button";
    tombolBuka.className = "utama";
    tombolBuka.textContent = terbuka ? "Ke jendela akun" : "Buka";
    tombolBuka.addEventListener("click", () => bukaProfil(p));
    const tombolEdit = document.createElement("button");
    tombolEdit.type = "button";
    tombolEdit.textContent = "Edit / ganti nama";
    tombolEdit.addEventListener("click", () => mulaiEdit(p));
    const tombolHapus = document.createElement("button");
    tombolHapus.type = "button";
    tombolHapus.className = "bahaya";
    tombolHapus.textContent = "Hapus";
    tombolHapus.addEventListener("click", () => mintaHapus(p));
    aksi.append(tombolBuka, tombolEdit, tombolHapus);

    li.append(kepala, meta, aksi);
    elDaftar.append(li);
  }
  if (semuaProfil.length && !tampil.length) {
    const li = document.createElement("li");
    li.className = "kosong";
    li.textContent = "Tidak ada profil yang cocok dengan pencarian.";
    elDaftar.append(li);
  }
}

async function muatUlang() {
  semuaProfil = await panggil("daftar_profil");
  try { idTerbuka = new Set(await panggil("profil_yang_terbuka")); }
  catch (_) { idTerbuka = new Set(); }
  gambarDaftar();
}

async function bukaProfil(p) {
  try {
    const hasil = await panggil("buka_profil", { id: p.id });
    tampilPesan(hasil, "sukses");
    await muatUlang();
  } catch (err) { pesanGagal(err); }
}

function mulaiEdit(p) {
  idSedangEdit = p.id;
  $("judul-formulir").textContent = "Edit profil: " + p.nama;
  $("isian-nama").value = p.nama;
  $("isian-url").value = p.url;
  $("isian-proxy").value = p.proxy || "";
  $("tombol-simpan").textContent = "Simpan perubahan";
  $("tombol-batal-edit").hidden = false;
  gambarDaftar();
  $("isian-nama").focus();
}
function batalEdit() {
  idSedangEdit = null;
  $("judul-formulir").textContent = "Tambah profil baru";
  $("formulir-profil").reset();
  $("isian-url").value = URL_BAWAAN;
  $("tombol-simpan").textContent = "Tambah profil";
  $("tombol-batal-edit").hidden = true;
  gambarDaftar();
}

function mintaHapus(p) {
  idAkanDihapus = p.id;
  $("teks-hapus").textContent =
    `Profil "${p.nama}" akan dihapus dari daftar. Jendela akunnya (kalau terbuka) ikut ditutup.`;
  $("centang-hapus-data").checked = false;
  $("dialog-hapus").showModal();
}

// --- Kejadian ---------------------------------------------------------------
$("formulir-profil").addEventListener("submit", async (e) => {
  e.preventDefault();
  const argumen = {
    nama: $("isian-nama").value,
    url: $("isian-url").value,
    proxy: $("isian-proxy").value.trim() || null,
  };
  try {
    if (idSedangEdit) {
      const p = await panggil("ubah_profil_lengkap", { id: idSedangEdit, ...argumen });
      tampilPesan(
        `Profil "${p.nama}" disimpan. Kalau jendelanya sedang terbuka, perubahan alamat/proxy berlaku setelah jendela itu ditutup lalu dibuka lagi.`,
        "sukses"
      );
      batalEdit();
    } else {
      const p = await panggil("tambah_profil", argumen);
      tampilPesan(`Profil "${p.nama}" ditambahkan. Klik Buka, lalu login di jendela akunnya.`, "sukses");
      batalEdit();
    }
    await muatUlang();
  } catch (err) { pesanGagal(err); }
});
$("tombol-batal-edit").addEventListener("click", batalEdit);
$("cari").addEventListener("input", gambarDaftar);

$("dialog-hapus").addEventListener("close", async () => {
  const dialog = $("dialog-hapus");
  if (dialog.returnValue !== "ya" || !idAkanDihapus) { idAkanDihapus = null; return; }
  try {
    await panggil("hapus_profil", {
      id: idAkanDihapus,
      hapusDataLogin: $("centang-hapus-data").checked,
    });
    if (idSedangEdit === idAkanDihapus) batalEdit();
    tampilPesan("Profil dihapus.", "sukses");
    await muatUlang();
  } catch (err) { pesanGagal(err); }
  idAkanDihapus = null;
});

$("tombol-backup").addEventListener("click", async () => {
  try {
    $("kotak-backup").value = await panggil("ekspor_profil");
    if (diDesktop) {
      const jalur = await panggil("simpan_backup");
      tampilPesan("Backup tersimpan di file: " + jalur + " (isi JSON-nya juga ada di kotak backup).", "sukses");
    } else {
      tampilPesan("JSON backup ada di kotak backup — salin dan simpan sebagai file .json.", "sukses");
    }
  } catch (err) { pesanGagal(err); }
});

$("tombol-salin").addEventListener("click", async () => {
  const kotak = $("kotak-backup");
  if (!kotak.value.trim()) { tampilPesan("Kotak backup masih kosong. Klik Backup profil (JSON) dulu.", "gagal"); return; }
  try {
    await navigator.clipboard.writeText(kotak.value);
    tampilPesan("JSON backup tersalin.", "sukses");
  } catch (_) {
    kotak.select();
    tampilPesan("Tidak bisa menyalin otomatis — teks sudah dipilih, tekan Ctrl+C.", "gagal");
  }
});

async function imporDariTeks(mode) {
  const isiJson = $("kotak-backup").value.trim();
  if (!isiJson) { tampilPesan("Tempel JSON backup di kotak backup dulu, atau pakai tombol Impor backup… untuk memilih file.", "gagal"); return; }
  if (mode === "ganti" && !gantiSudahDikonfirmasi()) return;
  try {
    tampilPesan(await panggil("impor_profil", { isiJson, mode }), "sukses");
    batalEdit();
    await muatUlang();
  } catch (err) { pesanGagal(err); }
}
$("tombol-impor-teks").addEventListener("click", () => imporDariTeks("gabung"));
// Konfirmasi dua klik (window.confirm tidak selalu jalan di webview):
// klik pertama mengubah tombol jadi peringatan, klik kedua dalam 5 detik
// yang benar-benar menjalankan impor ganti semua.
let batasKonfirmasiGanti = 0;
function gantiSudahDikonfirmasi() {
  const tombol = $("tombol-impor-ganti");
  if (Date.now() < batasKonfirmasiGanti) {
    batasKonfirmasiGanti = 0;
    tombol.textContent = "Impor & ganti semua";
    return true;
  }
  batasKonfirmasiGanti = Date.now() + 5000;
  tombol.textContent = "Yakin? Klik lagi — daftar sekarang dibuang";
  tampilPesan("Impor & ganti semua akan membuang daftar profil yang sekarang (data login di disk tidak ikut terhapus). Klik tombolnya sekali lagi dalam 5 detik untuk melanjutkan.", "gagal");
  setTimeout(() => { tombol.textContent = "Impor & ganti semua"; }, 5000);
  return false;
}
$("tombol-impor-ganti").addEventListener("click", () => imporDariTeks("ganti"));

$("berkas-impor").addEventListener("change", async (e) => {
  const berkas = e.target.files && e.target.files[0];
  e.target.value = "";
  if (!berkas) return;
  try {
    $("kotak-backup").value = await berkas.text();
    await imporDariTeks("gabung");
  } catch (err) { pesanGagal(err); }
});

// --- Mulai ------------------------------------------------------------------
(async () => {
  $("banner-pratinjau").hidden = diDesktop;
  try {
    await muatUlang();
    const info = await panggil("info_aplikasi");
    $("info-data").textContent =
      "Data aplikasi: " + info.folder_data + "  •  Daftar profil: " + info.berkas_profil +
      "  •  Data login tiap profil ada di subfolder profiles-data (jangan dibagikan).";
  } catch (err) { pesanGagal(err); }
  // Segarkan tanda "jendela terbuka" berkala (jendela akun bisa ditutup
  // langsung dari jendelanya sendiri).
  if (diDesktop) setInterval(() => { muatUlang().catch(() => {}); }, 4000);
})();
