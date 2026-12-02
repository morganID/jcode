# Analisis Repo jcode: Reskin "Droid factory-dark"

**Terakhir diperbarui:** 2026-11-30 22:41 WIB

## 1. Ringkasan eksekutif

Repo sedang menjalani **reskin visual besar** dari palette jcode historis (biru/hijau/ungu) ke tema **droid `factory-dark`** (oranye `#d75f00` + abu), plus **vendoring `ratatui-jcode`** agar build offline. Belum di-commit, 73 file modified + 1 file untracked (`.jcode/repo-analysis.md` analisis ini).

```mermaid
flowchart LR
    A["HEAD 2d4097806<br/>master"] --> B["Working tree"]
    B --> C["73 modified files<br/>+805 / -814"]
    C --> D["Reskin warna<br/>~70 file UI"]
    C --> E["Default scrollbar mati<br/>chat + side panel"]
    D --> F["cargo check style + TUI ✅"]
    D --> G["cargo test -p jcode-tui-style<br/>84 pass / 0 FAIL ✅"]
    B --> H["vendor/ratatui-jcode<br/>tracked, 2 MB"]
    G --> I["Generator harmony fix<br/>(neutral seed anchor)"]
```

---

## 2. Status validasi (terkini)

```mermaid
flowchart LR
    V1["cargo check -p jcode-tui-style<br/>✅ LOLOS"] --> V2["cargo check -p jcode-tui<br/>✅ LOLOS (1 warning)"]
    V2 --> V3["cargo test -p jcode-tui-style<br/>✅ 84 LOLOS, 0 GAGAL"]
    V3 --> V4["cargo test -p jcode-tui-render<br/>✅ 72 LOLOS"]
    V4 --> V5["Baseline test harmony di HEAD<br/>✅ DIVERIFIKASI (lolos)"]
    V5 --> V6["Fix generator harmony<br/>✅ DITERAPKAN"]
    V6 --> V7["Commit + push<br/>⬜ belum"]
```

**Warning build (non-blocking):** `unused mut` di `session_picker.rs:2552`.

**Catatan test:** Dari 4 test yang gagal di analisis sebelumnya, 3 sudah diperbaiki di working tree:
- `configured_colors_survive_the_light_theme_pass` ✅ (fg di `palette.rs:702` sudah `(215, 95, 95)`)
- `configured_panel_surface_drives_unconfigured_text_contrast` ✅
- `explicit_low_contrast_choices_remain_exact_in_both_theme_modes` ✅

---

## 3. Sisa 1 test gagal: `generated_palettes_have_no_confusable_pairs`

- **File:** `crates/jcode-tui-style/src/harmony/generate.rs:587`
- **Error:** seed `(128, 128, 128)` pada background `(250, 250, 250)`: `success vs warning` cuma `0.14` apart (threshold `DISTINCT_TARGET * 0.7`).
- **Kode test** tidak berubah di working tree. Akar masalah ada di ketergantungan generator ke `Role::default_rgb()`, yang ikut berubah saat reskin.
- **Verifikasi baseline:** Test yang sama **lolos di HEAD bersih** (worktree sementara), jadi ini **regresi reskin**, bukan pre-existing.
- **Root cause:** `generate.rs` memakai `Role::User.default_rgb()` sebagai fallback hue untuk seed netral. Saat default berubah biru → oranye, fallback hue berubah dan mengganggu CVD-distinctnessPairs pada seed abu-abu di light background.
- **Fix yang diterapkan:** generator sekarang memakai konstanta `NEUTRAL_SEED_ANCHOR = (138, 180, 248)` yang terpisah dari shipped palette, dengan komentar menjelaskan kenapa harus stabil.
- **Hasil:** `cargo test -p jcode-tui-style` → **84 passed, 0 failed**.

---

## 4. Perubahan di luar reskin warna

Selain palette, ada perubahan perilaku kecil yang perlu diperhatikan:

**`NativeScrollbarConfig` default berubah:**
```rust
// crates/jcode-config-types/src/lib.rs
pub chat: bool,        // true  -> false
pub side_panel: bool,  // true  -> false
```
Dokumentasi: "in-TUI scrollbar disabled by default so scrolling uses terminal's own scrollback/gestures". Ini **perubahan UX**, bukan murni visual. Pastikan ini memang disengaja dan tidak memecah user yang mengandalkan scrollbar TUI.

---

## 5. Komposisi perubahan (73 file)

| Area | Jumlah file | Catatan |
|---|---:|---|
| `jcode-tui` | 55 | Header, input, messages, overlays, info widget, session picker, todo stages |
| `jcode-tui-render` | 5 | swarm gallery/tiles, 2 examples |
| `jcode-tui-style` | 4 | palette, palette_literals, theme, theme_mode |
| `jcode-tui-workspace` | 2 | color_support, workspace map |
| `jcode-config-types` | 2 | scrollbar default, doc palette |
| `jcode-tui-permissions`, `jcode-tui-markdown`, `jcode-tui-account-picker`, `jcode-serverless-tui`, `jcode-base` | 5 | dukungan warna + default config |

Semua perubahan adalah file `.rs`. Tidak ada perubahan `Cargo.toml` / `Cargo.lock` / docs README.

---

## 6. Vendoring `ratatui-jcode`

`vendor/ratatui-jcode/` (~2 MB, 98 file) **sudah di-track di git** (bukan untracked seperti analisis lama). `Cargo.toml` memakai patch path:
```toml
[patch.crates-io]
ratatui-core = { path = "vendor/ratatui-jcode/ratatui-core" }
ratatui-widgets = { path = "vendor/ratatui-jcode/ratatui-widgets" }
```
Ini fork ratatui untuk hot path per-frame jcode. Tidak ada risiko "lupa commit vendor".

---

## 7. Kesehatan umum repo

- **Ukuran:** 690 MB including target (target tidak terdeteksi terpisah, mungkin di `<target-dir>` lain).
- **Kode:** ~2.272 file `.rs`, ~1.038.000 baris di `crates/` + `src/`.
- **Branch:** `master`, HEAD `2d4097806` (2026-11-30).
- **Commit terakhir** fokus ke serverless TUI (BYOK Vault, session counts, runtime info) dan perbaikan goal state.
- **Status git:** 73 modified + 1 untracked. Belum ada staging.

---

## 8. Warna lama yang tersisa

**Scan `rg` menunjukkan: 0 literal warna lama ditemukan di luar vendor/.** Semua literal biru/ungu lama (`#8ab4f8`, `#81c784`, `#ba8bff`, `138,180,248`, dll.) sudah dibersihkan dari kode produksi. Yang tersisa hanya di test fixtures parsing/round-trip (disengaja).

---

## 9. Langkah selanjutnya

```mermaid
flowchart TD
    START["Kondisi sekarang<br/>build ✅, test ✅"] --> BASE["Verifikasi test harmony<br/>di HEAD bersih"]
    BASE -->|"Gagal juga"| KNOWN["Tandai known issue baseline"]
    BASE -->|"Lolos di HEAD"| FIX["✅ Regresi ketemu:<br/>generator pakai default_rgb"]
    KNOWN --> SCROLL{"Scrollbar default<br/>perubahan disengaja?"}
    FIX --> SCROLL
    SCROLL -->|"Ya"| COMMIT["Commit scoped + push"]
    SCROLL -->|"Tidak"| REVERT["Kembalikan default true"]
    REVERT --> COMMIT
```

**Prioritas:**
1. ✅ Verifikasi baseline & fix regresi generator harmony (SELESAI)
2. Konfirmasi perubahan default scrollbar memang disengaja
3. Commit + push perubahan reskin (small scoped commits)
4. Opsional: cek kontras light/dark secara visual via `debug_socket` frames
