// Harness uji klik Rinci: headless Chrome + mock Tauri invoke.
// Jalankan: node tests/ui-harness.mjs
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const html = readFileSync(join(root, "ui/index.html"), "utf8");

const mock = `
window.__calls = [];
const MB = 1024*1024;
const mk = (id,name,version,source,package_,size,cache,data,ts) => ({
  id,name,version,source,package:package_,publisher:"",category:"Internet",desc:"",
  installed_ts:ts,size_app:size*MB,size_cache:cache*MB,size_data:data*MB,icon:"",
  deps:["gtk3","libxt"],required_by:["paket-lain"],
  local_files: cache?[{kind:"Cache",path:"/home/user/.cache/"+package_,size:cache*MB}]:[],
  cache_paths: cache?["/home/user/.cache/"+package_]:[],
  exec_path:"/usr/bin/"+package_,desktop_path:"/usr/share/applications/"+package_+".desktop"});
const APPS = [
  mk("pacman:firefox:firefox","Firefox","146.0-1","Pacman","firefox",286,742,256,1765000000),
  mk("pacman:steam:steam","Steam","1.0.0.85-1","Pacman","steam",700,200,122,1762000000),
  mk("flatpak:com.spotify.Client","Spotify","1.2.74","Flatpak","com.spotify.Client",600,180,102,1764000000),
  mk("pacman:chromium:chromium","Chromium","143.0-1","Pacman","chromium",500,180,87,1764500000),
  mk("appimage:/home/user/Applications/Obsidian.AppImage","Obsidian","1.10.6","AppImage","Obsidian.AppImage",400,100,95,1763500000),
  mk("pacman:vlc:vlc","VLC media player","3.0.21-31","Pacman","vlc",300,90,79,1763000000),
  mk("pacman:vesktop:vesktop","Vesktop","1.5.8-1","AUR","vesktop",250,100,72,1761500000),
  mk("flatpak:me.proton.VPN","Proton VPN","4.13.0","Flatpak","me.proton.VPN",200,80,81,1761000000),
  mk("pacman:kitty:kitty","kitty","0.44.0-1","Pacman","kitty",60,10,5,1765500000),
  mk("pacman:brave-bin:brave","Brave","1.85-1","AUR","brave-bin",350,300,150,1764800000),
  mk("lokal:grove","Grove","1.6.2","Lokal","grove",11,2,1,1765600000),
  mk("pacman:discord:discord","Discord","0.0.90-1","Pacman","discord",180,60,40,1760500000),
];
const SCAN = { apps:APPS,
  orphans:[{name:"qt5-tools",version:"5.15-1",desc:"Alat pengembangan Qt",size:72*MB},
           {name:"meson",version:"1.9-1",desc:"Sistem build",size:14*MB}],
  leftovers:[{id:"/home/user/.cache/aplikasi-lama",name:"aplikasi-lama",kind:"Cache",
              path:"/home/user/.cache/aplikasi-lama",size:120*MB,note:"Cache aplikasi yang tidak terpasang"},
             {id:"/home/user/.config/aplikasi-lama",name:"aplikasi-lama",kind:"Konfigurasi",
              path:"/home/user/.config/aplikasi-lama",size:5*MB,note:"Konfigurasi aplikasi yang tidak terpasang"}],
  os_name:"CachyOS", session:"Niri · Wayland", total_bytes:6490*MB };
let CFG = { light:false, show_orphans:true, protect_config:false };
let HIST = [{ts:1765000000,name:"Aplikasi Lama",source:"Pacman/AUR",freed:100*MB,status:"selesai"}];
window.__TAURI__ = { core: { invoke: async (cmd, args) => {
  window.__calls.push({ cmd, args });
  switch (cmd) {
    case "scan": return JSON.parse(JSON.stringify(SCAN));
    case "get_config": return {...CFG};
    case "set_config": CFG = {...args.config}; return null;
    case "get_history": return JSON.parse(JSON.stringify(HIST));
    case "clear_history": HIST = []; return null;
    case "remove_apps": {
      const pac = args.items.filter(i=>i.source==="Pacman"||i.source==="AUR");
      const done = args.items.filter(i=>i.source!=="Pacman"&&i.source!=="AUR")
        .map(i=>({ts:1766000000,name:i.name,source:i.source,freed:i.size_app,status:"selesai"}));
      return { done,
        pending_packages: pac.map(i=>i.package),
        pending_names: pac.map(i=>i.name),
        pending_freed: pac.reduce((s,i)=>s+i.size_app,0),
        pending_cache_paths: [],
        command: pac.length ? "sudo pacman -R -- "+pac.map(i=>i.package).join(" ") : "",
        errors: [] };
    }
    case "remove_orphans": return { done:[], pending_packages:args.names, pending_names:args.names,
      pending_freed:0, pending_cache_paths:[], command:"sudo pacman -R -- "+args.names.join(" "), errors:[] };
    case "check_removal": return [];
    case "finalize_removal":
      HIST.unshift({ts:1766000000,name:args.names.join(", "),source:args.source,freed:args.freed,
        status:args.success?"selesai":"tidak selesai"});
      return [];
    case "remove_leftover": return null;
    case "open_path": return null;
    default: return null;
  }
} }, window: { getCurrentWindow: () => ({ minimize(){}, toggleMaximize(){}, close(){} }) } };
`;

const tests = `
(async () => {
  const out = [];
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  const ok = (name, cond) => out.push((cond ? "PASS " : "FAIL ") + name);
  const click = el => el && el.dispatchEvent(new MouseEvent("click", { bubbles:true, cancelable:true }));
  const calls = cmd => window.__calls.filter(c => c.cmd === cmd);
  const rows = () => document.querySelectorAll("tbody tr[data-app]");
  await sleep(600);

  ok("init-8-baris", rows().length === 8);
  ok("judul-semua", document.querySelector("#center h1").textContent === "Semua aplikasi");
  ok("detail-firefox", document.querySelector(".detail-name").textContent === "Firefox");
  ok("sidebar-total", document.getElementById("sideTotal").textContent.includes("GB"));
  ok("hitungan-sumber", document.body.textContent.includes("Pacman"));

  // paginasi halaman 2
  click(document.querySelector('[data-page="2"]')); await sleep(80);
  ok("halaman-2", rows().length === 4);
  click(document.querySelector('[data-page="1"]')); await sleep(80);

  // dropdown urutkan: buka, pilih Nama A-Z
  click(document.getElementById("sortBtn")); await sleep(60);
  ok("dropdown-terbuka", document.getElementById("sortMenu").classList.contains("show"));
  click(document.querySelector('[data-sort="name-asc"]')); await sleep(80);
  ok("urut-nama-az", rows()[0].textContent.includes("Brave"));
  // klik luar menutup dropdown
  click(document.getElementById("sortBtn")); await sleep(60);
  document.body.dispatchEvent(new MouseEvent("mousedown", { bubbles:true }));
  await sleep(60);
  ok("dropdown-klik-luar-tutup", !document.getElementById("sortMenu").classList.contains("show"));
  // kembali ukuran terbesar
  click(document.getElementById("sortBtn")); await sleep(40);
  click(document.querySelector('[data-sort="size-desc"]')); await sleep(80);
  ok("urut-ukuran", rows()[0].textContent.includes("Firefox"));

  // filter sumber AUR
  click(document.querySelector('[data-source="AUR"]')); await sleep(80);
  ok("filter-aur", rows().length === 2 && document.querySelector("#center h1").textContent === "AUR");
  click(document.querySelector('[data-nav="apps"]')); await sleep(80);

  // pencarian topbar + kosong
  const si = document.getElementById("searchInput");
  si.value = "fire"; si.dispatchEvent(new Event("input", { bubbles:true })); await sleep(80);
  ok("cari-fire", rows().length === 1);
  si.value = "tidakada123"; si.dispatchEvent(new Event("input", { bubbles:true })); await sleep(80);
  ok("cari-kosong", document.body.textContent.includes("Tidak ada aplikasi"));
  si.value = ""; si.dispatchEvent(new Event("input", { bubbles:true })); await sleep(80);

  // kisi
  click(document.getElementById("layoutGrid")); await sleep(80);
  ok("kisi-12", document.querySelectorAll(".card").length === 12);
  click(document.getElementById("layoutList")); await sleep(80);
  ok("daftar-lagi", rows().length === 8);

  // palet Ctrl+K
  document.dispatchEvent(new KeyboardEvent("keydown", { key:"k", ctrlKey:true, bubbles:true }));
  await sleep(80);
  ok("palet-terbuka", document.getElementById("paletteOverlay").classList.contains("show"));
  const pi = document.getElementById("paletteInput");
  pi.value = "spot"; pi.dispatchEvent(new Event("input", { bubbles:true })); await sleep(60);
  ok("palet-hasil", document.querySelectorAll(".palette-item").length === 1);
  click(document.querySelector(".palette-item")); await sleep(80);
  ok("palet-pilih-detail", document.querySelector(".detail-name").textContent === "Spotify"
     && !document.getElementById("paletteOverlay").classList.contains("show"));

  // dependensi & berkas lokal (Firefox dulu)
  click(rows()[0]); await sleep(60);
  click(document.getElementById("depsBtn")); await sleep(60);
  ok("modal-dependensi", document.getElementById("modal").textContent.includes("gtk3")
     && document.getElementById("modal").textContent.includes("Dibutuhkan oleh"));
  document.dispatchEvent(new KeyboardEvent("keydown", { key:"Escape", bubbles:true })); await sleep(60);
  ok("esc-tutup-modal", !document.getElementById("overlay").classList.contains("show"));
  click(document.getElementById("filesBtn")); await sleep(60);
  ok("modal-berkas-lokal", document.getElementById("modal").textContent.includes("/home/user/.cache/firefox"));
  click(document.querySelector("[data-open]")); await sleep(60);
  ok("buka-folder-invoke", calls("open_path").length === 1);
  click(document.querySelector("[data-close]")); await sleep(60);

  // pilihan massal: centang 2 -> bar -> tinjau -> cache -> konfirmasi -> terminal -> selesai
  const checks = document.querySelectorAll("[data-check]");
  click(checks[0]); await sleep(60);
  click(document.querySelectorAll("[data-check]")[1]); await sleep(60);
  ok("bar-massal", document.getElementById("bulkBar").classList.contains("show")
     && document.getElementById("bulkBar").textContent.includes("2 aplikasi dipilih"));
  click(document.getElementById("bulkRemove")); await sleep(60);
  ok("tinjau-massal", document.getElementById("modal").textContent.includes("Tinjau penghapusan massal"));
  click(document.getElementById("cacheCheck")); await sleep(60);
  ok("tinjau-cache", document.getElementById("cacheCheck").classList.contains("on"));
  click(document.getElementById("reviewNext")); await sleep(60);
  const modalText = document.getElementById("modal").textContent;
  ok("konfirmasi-perintah", modalText.includes("sudo pacman -R -- firefox steam"));
  click(document.getElementById("confirmGo")); await sleep(120);
  ok("remove-invoke", calls("remove_apps").length === 1 && calls("remove_apps")[0].args.deleteCache === true);
  ok("modal-menunggu", document.getElementById("modal").textContent.includes("Menunggu penghapusan di terminal"));
  click(document.getElementById("waitCheck")); await sleep(200);
  ok("modal-selesai", document.getElementById("modal").textContent.includes("Penghapusan selesai"));
  ok("finalize-invoke", calls("finalize_removal").some(c => c.args.success === true));
  click(document.getElementById("doneHistory")); await sleep(80);
  ok("halaman-riwayat", document.querySelector("#center h1").textContent === "Riwayat"
     && document.body.textContent.includes("Firefox"));

  // paket yatim
  click(document.querySelector('[data-nav="orphans"]')); await sleep(80);
  ok("halaman-yatim", document.body.textContent.includes("qt5-tools"));
  click(document.querySelector("[data-orphan]")); await sleep(60);
  ok("tinjau-yatim", document.getElementById("modal").textContent.includes("Tinjau paket yatim"));
  click(document.getElementById("orphanNext")); await sleep(60);
  ok("konfirmasi-yatim", document.getElementById("modal").textContent.includes("sudo pacman -R -- qt5-tools"));
  click(document.querySelector("[data-close]")); await sleep(60);

  // sisa berkas
  click(document.querySelector('[data-nav="leftovers"]')); await sleep(80);
  ok("halaman-sisa", document.body.textContent.includes("aplikasi-lama"));
  click(document.querySelector("[data-leftover]")); await sleep(60);
  ok("tinjau-sisa", document.getElementById("modal").textContent.includes("Pindah ke Trash"));
  click(document.getElementById("leftoverGo")); await sleep(150);
  ok("sisa-dihapus", calls("remove_leftover").length === 1
     && document.getElementById("modal").textContent.includes("Penghapusan selesai"));
  click(document.querySelector("[data-close]")); await sleep(60);

  // pengaturan: tema terang + lindungi konfigurasi + sembunyi yatim
  click(document.querySelector('[data-nav="settings"]')); await sleep(80);
  ok("halaman-pengaturan", document.body.textContent.includes("Rinci untuk CachyOS")
     && document.body.textContent.includes("Pindai ulang sekarang"));
  click(document.querySelector('[data-setting="light"]')); await sleep(80);
  ok("tema-terang", document.documentElement.dataset.theme === "light"
     && calls("set_config").some(c => c.args.config.light === true));
  click(document.querySelector('[data-setting="protect_config"]')); await sleep(80);
  click(document.querySelector('[data-nav="leftovers"]')); await sleep(80);
  click(document.querySelectorAll("[data-leftover]")[1]); await sleep(60);
  ok("lindungi-konfigurasi-blokir", document.getElementById("leftoverGo").disabled
     && document.getElementById("modal").textContent.includes("Lindungi konfigurasi sedang aktif"));
  click(document.querySelector("[data-close]")); await sleep(60);
  click(document.querySelector('[data-nav="settings"]')); await sleep(60);
  click(document.querySelector('[data-setting="show_orphans"]')); await sleep(80);
  ok("yatim-disembunyikan", !document.querySelector('[data-nav="orphans"]'));
  click(document.getElementById("themeBtn")); await sleep(80);
  ok("tema-gelap-lagi", document.documentElement.dataset.theme === "dark");

  // pindai ulang
  const before = calls("scan").length;
  click(document.getElementById("rescanBtn")); await sleep(200);
  ok("pindai-ulang", calls("scan").length > before);

  const pre = document.createElement("pre"); pre.id = "harness-results";
  pre.textContent = out.join("\\n") + "\\nTOTAL " + out.filter(x => x.startsWith("PASS")).length + "/" + out.length;
  document.body.appendChild(pre);
  document.title = "HARNESS-DONE";
})();
`;

const page = html
  .replace("<script>\nconst invoke", `<script>${mock}</script><script>\nconst invoke`)
  .replace("</body>", `<script>${tests}</script></body>`);
const tmp = join(tmpdir(), "rinci-ui-harness.html");
writeFileSync(tmp, page);

const candidates = [process.env.CHROME,
  join(homedir(), "workspace/tools/chrome-for-testing/chrome-linux64/chrome"),
  "google-chrome", "chromium", "chromium-browser"].filter(Boolean);
const chrome = candidates.find(c => c.includes("/") ? existsSync(c) : true);
const dom = execFileSync(chrome, ["--headless=new", "--disable-gpu", "--no-sandbox",
  "--window-size=1280,760", "--virtual-time-budget=20000", "--dump-dom", "file://" + tmp],
  { encoding: "utf8", timeout: 60000 });
const m = dom.match(/<pre id="harness-results">([\s\S]*?)<\/pre>/);
if (!m) { console.error("Harness tidak menghasilkan hasil. DOM tail:\n", dom.slice(-2000)); process.exit(2); }
console.log(m[1]);
process.exit(m[1].includes("FAIL") ? 1 : 0);
